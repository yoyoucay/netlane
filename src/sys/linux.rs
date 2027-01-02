use std::{
    collections::{BTreeMap, HashSet},
    ffi::CStr,
    fs, io,
    mem::{size_of, zeroed},
    net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU16, Ordering},
    time::{Duration, Instant},
};

use super::{Process, ProcessUse, Program, Reply, TrayEvent, in_game_folder};
use crate::{
    apps::Memory,
    error::{Error, Result},
    frames::Picture,
    glance::Glance,
    gpu::{Adapter, Reading},
    overlay::Content,
    profile::NetMode,
    ready::{Driver, Space, Traffic},
    vpn::Connection,
};

const ICMP_ECHO_REPLY: u8 = 0;
const ICMP_ECHO_REQUEST: u8 = 8;
const ICMP_TIME_EXCEEDED: u8 = 11;
static SEQUENCE: AtomicU16 = AtomicU16::new(1);

pub fn echo(dst: Ipv4Addr, ttl: u8, timeout: Duration) -> Result<Reply> {
    let (socket, raw) = open_icmp().map_err(Error::IcmpUnavailable)?;
    let fail = |e| Error::Os("ICMP probe", e);
    set_option(&socket, libc::IP_TTL, i32::from(ttl)).map_err(fail)?;
    set_option(&socket, libc::IP_RECVERR, 1).map_err(fail)?;

    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    // Address translation, as Docker sets it up, refuses two pings with the same id at once.
    let id = (std::process::id() as u16).wrapping_add(sequence);
    let packet = echo_request(id, sequence);
    let address = libc::sockaddr_in {
        sin_family: libc::AF_INET as u16,
        sin_port: 0,
        sin_addr: libc::in_addr {
            s_addr: u32::from(dst).to_be(),
        },
        sin_zero: [0; 8],
    };
    let sent = Instant::now();
    // SAFETY: both pointers reference live locals and the lengths match them.
    let written = unsafe {
        libc::sendto(
            socket.as_raw_fd(),
            packet.as_ptr().cast(),
            packet.len(),
            0,
            (&raw const address).cast(),
            size_of::<libc::sockaddr_in>() as u32,
        )
    };
    if written < 0 {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            // EPERM means that a firewall on this PC blocks pings.
            Some(
                libc::ENETUNREACH
                | libc::EHOSTUNREACH
                | libc::ENETDOWN
                | libc::ENOBUFS
                | libc::EPERM,
            ) => Ok(Reply::Timeout),
            _ => Err(fail(error)),
        };
    }

    loop {
        let Some(left) = timeout.checked_sub(sent.elapsed()) else {
            return Ok(Reply::Timeout);
        };
        let mut poll = libc::pollfd {
            fd: socket.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `poll` is one valid pollfd.
        if unsafe { libc::poll(&raw mut poll, 1, left.as_millis() as i32 + 1) } <= 0 {
            continue;
        }
        let ms = sent.elapsed().as_secs_f64() * 1e3;
        if poll.revents & libc::POLLERR != 0
            && let Some(from) = read_error_queue(&socket, sequence)
        {
            return Ok(Reply::Hop { from, ms });
        }
        if poll.revents & libc::POLLIN != 0 && read_reply(&socket, raw, dst, sequence) {
            return Ok(Reply::Echo { ms });
        }
    }
}

/// Unprivileged ping sockets depend on `net.ipv4.ping_group_range`; raw sockets need root.
fn open_icmp() -> io::Result<(OwnedFd, bool)> {
    let open = |kind| {
        // SAFETY: plain syscall; a non-negative result is a descriptor we own.
        unsafe {
            let fd = libc::socket(
                libc::AF_INET,
                kind | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                libc::IPPROTO_ICMP,
            );
            if fd < 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(OwnedFd::from_raw_fd(fd))
            }
        }
    };
    open(libc::SOCK_DGRAM)
        .map(|fd| (fd, false))
        .or_else(|_| open(libc::SOCK_RAW).map(|fd| (fd, true)))
}

fn set_option(socket: &OwnedFd, option: i32, value: i32) -> io::Result<()> {
    // SAFETY: `value` outlives the call and its size is passed.
    let status = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::IPPROTO_IP,
            option,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        )
    };
    if status < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn echo_request(id: u16, sequence: u16) -> [u8; 32] {
    let mut packet = [0u8; 32];
    packet[0] = ICMP_ECHO_REQUEST;
    packet[4..6].copy_from_slice(&id.to_be_bytes());
    packet[6..8].copy_from_slice(&sequence.to_be_bytes());
    let mut sum: u32 = packet
        .chunks(2)
        .map(|pair| u32::from(u16::from_be_bytes([pair[0], pair[1]])))
        .sum();
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    packet[2..4].copy_from_slice(&(!(sum as u16)).to_be_bytes());
    packet
}

/// Raw sockets see every ICMP packet on the machine, so replies are matched by source and sequence.
fn read_reply(socket: &OwnedFd, raw: bool, dst: Ipv4Addr, sequence: u16) -> bool {
    let mut buffer = [0u8; 1500];
    // SAFETY: the buffer is writable for its full length.
    let read = unsafe {
        libc::recv(
            socket.as_raw_fd(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            0,
        )
    };
    let Ok(read) = usize::try_from(read) else {
        return false;
    };
    let mut packet = &buffer[..read];
    if raw {
        let header = packet.first().map_or(0, |b| usize::from(b & 0x0f) * 4);
        if header < 20 || packet.len() < header || packet[12..16] != dst.octets() {
            return false;
        }
        packet = &packet[header..];
    }
    packet.len() >= 8 && packet[0] == ICMP_ECHO_REPLY && packet[6..8] == sequence.to_be_bytes()
}

fn read_error_queue(socket: &OwnedFd, sequence: u16) -> Option<Ipv4Addr> {
    let mut data = [0u8; 64];
    let mut control = [0u64; 64];
    let mut iov = libc::iovec {
        iov_base: data.as_mut_ptr().cast(),
        iov_len: data.len(),
    };
    // SAFETY: the message points at live, correctly sized buffers. The control buffer is
    // 8-byte aligned, and an extended error is followed by the offender's sockaddr_in.
    unsafe {
        let mut message: libc::msghdr = zeroed();
        message.msg_iov = &raw mut iov;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = size_of::<[u64; 64]>();
        let read = libc::recvmsg(socket.as_raw_fd(), &raw mut message, libc::MSG_ERRQUEUE);
        if read < 8 || data[6..8] != sequence.to_be_bytes() {
            return None;
        }
        let mut header = libc::CMSG_FIRSTHDR(&raw const message);
        while !header.is_null() {
            if (*header).cmsg_level == libc::IPPROTO_IP && (*header).cmsg_type == libc::IP_RECVERR {
                let error = libc::CMSG_DATA(header).cast::<libc::sock_extended_err>();
                if (*error).ee_origin == libc::SO_EE_ORIGIN_ICMP
                    && (*error).ee_type == ICMP_TIME_EXCEEDED
                {
                    let offender = error.add(1).cast::<libc::sockaddr_in>();
                    return Some(Ipv4Addr::from(u32::from_be((*offender).sin_addr.s_addr)));
                }
            }
            header = libc::CMSG_NXTHDR(&raw const message, header);
        }
    }
    None
}

pub fn find_processes(names: &[String]) -> Result<Vec<Process>> {
    let entries = fs::read_dir("/proc").map_err(Error::file("read", "/proc"))?;
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let root = entry.path();
            let file_name = program_name(&root)?;
            let name = names.iter().find(|n| n.eq_ignore_ascii_case(&file_name))?;
            let exe_dir = fs::read_link(root.join("exe"))
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf));
            Some(Process {
                pid,
                name: name.clone(),
                dirs: fs::read_link(root.join("cwd"))
                    .ok()
                    .into_iter()
                    .chain(exe_dir)
                    .collect(),
            })
        })
        .collect())
}

pub fn tcp_endpoints(pids: &[u32]) -> Result<Vec<SocketAddrV4>> {
    let inodes: HashSet<u64> = pids
        .iter()
        .filter_map(|pid| fs::read_dir(format!("/proc/{pid}/fd")).ok())
        .flat_map(|dir| dir.flatten())
        .filter_map(|fd| {
            let link = fs::read_link(fd.path()).ok()?;
            link.to_str()?
                .strip_prefix("socket:[")?
                .strip_suffix(']')?
                .parse()
                .ok()
        })
        .collect();
    let table =
        fs::read_to_string("/proc/net/tcp").map_err(Error::file("read", "/proc/net/tcp"))?;
    Ok(table
        .lines()
        .skip(1)
        .filter_map(|line| parse_tcp_row(line, &inodes))
        .collect())
}

fn parse_tcp_row(line: &str, inodes: &HashSet<u64>) -> Option<SocketAddrV4> {
    const ESTABLISHED: &str = "01";
    let columns: Vec<&str> = line.split_whitespace().collect();
    if *columns.get(3)? != ESTABLISHED || !inodes.contains(&columns.get(9)?.parse().ok()?) {
        return None;
    }
    let (address, port) = columns[2].split_once(':')?;
    // The kernel prints the address as a native-endian integer holding network-order bytes.
    let address = u32::from_be(u32::from_str_radix(address, 16).ok()?);
    Some(SocketAddrV4::new(
        Ipv4Addr::from(address),
        u16::from_str_radix(port, 16).ok()?,
    ))
}

/// Rust ignores SIGPIPE, which turns `netlane ... | head` into a panic.
pub fn init() {
    // SAFETY: resets one signal to its default before any thread starts.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
}

pub fn speaks_indonesian() -> bool {
    // The order in which programs on Linux look for the language.
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .is_some_and(|language| language.starts_with("id"))
}

/// There is no setting for it that all desktops share.
pub fn wants_motion() -> bool {
    true
}

pub fn os_name() -> String {
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map_or_else(|| "Linux".into(), |name| name.trim_matches('"').to_owned())
}

pub fn is_elevated() -> bool {
    // SAFETY: no arguments, cannot fail.
    unsafe { libc::geteuid() == 0 }
}

pub fn command(program: &str) -> Command {
    Command::new(program)
}

pub(super) fn spawn_elevated(program: &Path, args: &[String]) -> Result<i32> {
    const DECLINED: [i32; 2] = [126, 127];
    let status = Command::new("pkexec")
        .arg(program)
        .args(args)
        .status()
        .map_err(|e| Error::Os("pkexec", e))?;
    match status.code() {
        Some(code) if DECLINED.contains(&code) => Err(Error::ElevationDeclined),
        code => Ok(code.unwrap_or(1)),
    }
}

/// Names of running programs that have a file on disk, for pickers.
pub fn list_processes() -> Result<Vec<(u32, String)>> {
    let entries = fs::read_dir("/proc").map_err(Error::file("read", "/proc"))?;
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let pid = entry.file_name().to_str()?.parse().ok()?;
            Some((pid, program_name(&entry.path())?))
        })
        .collect())
}

pub fn process_names() -> Result<Vec<String>> {
    Ok(list_processes()?
        .into_iter()
        .map(|(_, name)| name)
        .collect())
}

/// Window titles depend on the desktop, so every program is listed under its own name.
pub fn open_programs() -> Result<Vec<Program>> {
    let entries = fs::read_dir("/proc").map_err(Error::file("read", "/proc"))?;
    let mut programs: Vec<Program> = entries
        .flatten()
        .filter_map(|entry| {
            let root = entry.path();
            let exe = program_name(&root)?;
            let file = fs::read_link(root.join("exe")).unwrap_or_default();
            Some(Program {
                name: exe.clone(),
                exe,
                is_game: in_game_folder(&first_argument(&root)?)
                    || in_game_folder(&file.to_string_lossy()),
            })
        })
        .collect();
    programs.sort_by_key(|p| (!p.is_game, p.name.to_lowercase()));
    programs.dedup_by(|a, b| a.exe == b.exe);
    Ok(programs)
}

fn first_argument(process: &Path) -> Option<String> {
    let command = fs::read(process.join("cmdline")).ok()?;
    let first = command.split(|&b| b == 0).next()?;
    Some(String::from_utf8_lossy(first).into_owned())
}

/// Proton passes the Windows path as argv[0], while /proc/<pid>/exe points at wine.
fn program_name(process: &Path) -> Option<String> {
    let first = first_argument(process)?;
    let name = first.rsplit(['/', '\\']).next()?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// Graphics cards are supported on Windows only.
pub struct Gpu;

impl Gpu {
    pub fn open() -> Result<Option<Self>> {
        Ok(None)
    }

    pub fn read(&self) -> Result<Reading> {
        Err(Error::NoGpu)
    }
}

pub fn graphics_adapters() -> Result<Vec<Adapter>> {
    Ok(Vec::new())
}

pub struct GpuLoad;

impl GpuLoad {
    pub fn open() -> Result<Self> {
        Err(Error::NoGpu)
    }

    pub fn sample(&mut self) -> Result<Vec<(String, f64)>> {
        Err(Error::NoGpu)
    }
}

pub fn process_use() -> Result<Vec<ProcessUse>> {
    // SAFETY: plain queries of constants.
    let (ticks, page) = unsafe {
        (
            libc::sysconf(libc::_SC_CLK_TCK).max(1),
            libc::sysconf(libc::_SC_PAGESIZE).max(1),
        )
    };
    let entries = fs::read_dir("/proc").map_err(Error::file("read", "/proc"))?;
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let root = entry.path();
            let pid = entry.file_name().to_str()?.parse().ok()?;
            let stat = fs::read_to_string(root.join("stat")).ok()?;
            // The name in brackets can hold spaces, so counting starts after it.
            let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
            let ticks_used: u64 =
                fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
            let statm = fs::read_to_string(root.join("statm")).ok()?;
            let pages: Vec<u64> = statm.split(' ').filter_map(|n| n.parse().ok()).collect();
            Some(ProcessUse {
                pid,
                exe: program_name(&root)?,
                busy: Duration::from_secs_f64(ticks_used as f64 / ticks as f64),
                memory: pages.get(1)?.saturating_sub(*pages.get(2)?) * page as u64,
                service: false,
            })
        })
        .collect())
}

pub fn memory() -> Result<Memory> {
    let text = fs::read_to_string("/proc/meminfo").map_err(Error::file("read", "/proc/meminfo"))?;
    let bytes = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kilobytes| kilobytes * 1024)
    };
    let total = bytes("MemTotal:");
    Ok(Memory {
        used: total.saturating_sub(bytes("MemAvailable:")),
        total,
    })
}

/// Shows a file in the program that the player uses for it.
pub fn open_file(path: &Path) -> Result<()> {
    Command::new("xdg-open")
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|error| Error::Os("opening a file", error))
}

/// The home folder on systems without a folder for documents.
pub fn documents_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").filter(|home| !home.is_empty())?);
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home })
}

pub fn open_startup_settings() -> Result<()> {
    Err(Error::NothingToTune("this works on Windows only"))
}

pub fn close_program(exe: &str) -> Result<()> {
    Err(Error::NothingToClose(exe.into()))
}

/// Icons beside the clock differ between Linux desktops, so there is none.
pub struct Tray;

impl Tray {
    pub fn start(_: impl Fn(TrayEvent) + Send + 'static) -> Option<Self> {
        None
    }

    pub fn is_shown(&self) -> bool {
        false
    }

    pub fn notify(&self, _: &str, _: &str, _: bool) {}

    pub fn show(&mut self, _: &Glance) {}

    pub fn mark_overlay(&self, _: bool) {}
}

/// Most Linux desktops do not let a program place a window above a game.
pub struct Overlay;

impl Overlay {
    pub fn start() -> Option<Self> {
        None
    }

    pub fn is_shut_out(&self) -> bool {
        false
    }

    pub fn show(&self, _: Content) {}
}

/// Only the terminal is there for it.
pub fn message_box(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

/// There is no one way for all desktops.
pub const CAN_SEE_WINDOWS: bool = false;

/// See `CAN_SEE_WINDOWS`.
#[derive(Debug, PartialEq, Eq)]
pub struct PictureWindow(std::convert::Infallible);

impl PictureWindow {
    pub fn find(_: u32) -> Option<Self> {
        None
    }

    pub fn prepare(&self, _: &str) {
        match self.0 {}
    }

    pub fn keep_on_top(&self, _: bool) {
        match self.0 {}
    }

    pub fn bring_to_front(&self) {
        match self.0 {}
    }
}

/// Without one way for all desktops, a second window opens.
pub fn show_window(_: &str) -> bool {
    false
}

pub fn open_running_window() -> bool {
    false
}

pub fn is_running() -> bool {
    false
}

pub fn starts_with_system() -> bool {
    false
}

pub fn start_with_system(_: bool) -> Result<()> {
    Err(Error::NothingToTune("this works on Windows only"))
}

pub fn repair_autostart() -> Result<()> {
    Ok(())
}

/// Linux has no per-program switch for Wi-Fi scans, so there is never one to open.
pub struct QuietWifi;

impl QuietWifi {
    pub fn open() -> Result<Option<Self>> {
        Ok(None)
    }

    pub fn refresh(&mut self) -> Result<bool> {
        Ok(false)
    }
}

pub fn state_dir() -> PathBuf {
    "/var/lib/netlane".into()
}

/// Streaming needs Windows, so there is no key to keep.
pub fn secret(_: &str) -> Option<String> {
    None
}

pub fn keep_secret(_: &str, _: &str) -> Result<()> {
    Err(Error::WindowsOnly("keeping the key"))
}

/// Only Windows hands over the picture of a game.
pub struct Recorder(std::convert::Infallible);

impl Recorder {
    pub fn start(_: &crate::stream::Job, _: crate::stream::Sink) -> Result<Self> {
        Err(Error::WindowsOnly("recording a game"))
    }

    pub fn setup(&self) -> &crate::stream::Setup {
        match self.0 {}
    }

    pub fn problem(&self) -> Option<crate::stream::Trouble> {
        match self.0 {}
    }
}

pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

pub fn owns_console() -> bool {
    false
}

pub fn net_mode_path(mode: &NetMode) -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let prefix = format!(
        "steamapps/compatdata/{}/pfx/drive_c/users/steamuser/Documents",
        mode.steam_app_id?
    );
    [".local/share/Steam", ".steam/steam"]
        .into_iter()
        .map(|root| home.join(root).join(&prefix).join(&mode.documents_path))
        .find(|path| path.is_file())
}

/// The connection that the kernel would use for this address.
pub fn connection_to(address: Ipv4Addr) -> Option<Connection> {
    /// Kernel type of links without hardware addresses, such as tun and WireGuard.
    const NO_HARDWARE: &str = "65534";
    // Connecting a UDP socket sends nothing. It only makes the kernel choose the way.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((address, 9)).ok()?;
    let own = socket.local_addr().ok()?.ip();
    let name = interface_with(own)?;
    let kind = fs::read_to_string(format!("/sys/class/net/{name}/type")).unwrap_or_default();
    Some(Connection {
        tunnel: kind.trim() == NO_HARDWARE,
        description: String::new(),
        name,
    })
}

/// What the connection to the internet has carried so far.
pub fn traffic() -> Option<Traffic> {
    let name = connection_to(Ipv4Addr::new(1, 1, 1, 1))?.name;
    let count = |file: &str| {
        fs::read_to_string(format!("/sys/class/net/{name}/statistics/{file}"))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    Some(Traffic {
        received: count("rx_bytes")?,
        sent: count("tx_bytes")?,
    })
}

/// On the drive with the home folder.
pub fn free_space() -> Option<Space> {
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
    let path = std::ffi::CString::new(home.into_encoded_bytes()).ok()?;
    // SAFETY: all fields are numbers, for which zero is valid.
    let mut drive: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the path ends with a zero and `drive` is a live local.
    if unsafe { libc::statvfs(path.as_ptr(), &raw mut drive) } != 0 {
        return None;
    }
    #[allow(clippy::useless_conversion)] // The width differs between systems.
    let bytes = |blocks: libc::fsblkcnt_t| u64::from(blocks) * u64::from(drive.f_frsize);
    Some(Space {
        free: bytes(drive.f_bavail),
        total: bytes(drive.f_blocks),
    })
}

/// `None` without a battery.
pub fn on_battery() -> Option<bool> {
    let supplies = fs::read_dir("/sys/class/power_supply").ok()?;
    let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_default();
    let states: Vec<(String, String)> = supplies
        .flatten()
        .map(|entry| {
            (
                read(entry.path().join("type")),
                read(entry.path().join("online")),
            )
        })
        .collect();
    let plugged_in =
        |(kind, online): &(String, String)| kind.trim() != "Battery" && online.trim() == "1";
    states
        .iter()
        .any(|(kind, _)| kind.trim() == "Battery")
        .then(|| !states.iter().any(plugged_in))
}

/// Strength in percent, or `None` if the way to the internet has no Wi-Fi.
pub fn wifi_signal() -> Option<u8> {
    let name = connection_to(Ipv4Addr::new(1, 1, 1, 1))?.name;
    parse_wireless(&fs::read_to_string("/proc/net/wireless").ok()?, &name)
}

fn parse_wireless(table: &str, name: &str) -> Option<u8> {
    /// The quality goes up to this with nearly all drivers.
    const HIGHEST: f64 = 70.0;
    let row = table.lines().find_map(|line| {
        let (interface, row) = line.split_once(':')?;
        (interface.trim() == name).then_some(row)
    })?;
    let quality: f64 = row
        .split_whitespace()
        .nth(1)?
        .trim_end_matches('.')
        .parse()
        .ok()?;
    Some((quality / HIGHEST * 100.0).clamp(0.0, 100.0) as u8)
}

/// Events by source and number.
pub type Counts = BTreeMap<(&'static str, u16), u32>;

/// Only asked for to see pictures of games.
pub fn own_user() -> Result<String> {
    Err(Error::NothingToTune("FPS can be read on Windows only"))
}

/// Linux has no place that tells about pictures of every game.
pub struct FrameWatch;

impl FrameWatch {
    pub fn start() -> Result<Self> {
        Err(Error::NothingToTune("FPS can be read on Windows only"))
    }

    pub fn start_beside() -> Result<Self> {
        Self::start()
    }

    pub fn diagnose() -> Result<Self> {
        Self::start()
    }

    pub fn has_ended(&self) -> bool {
        true
    }

    pub fn follow(&self, _: &[u32]) {}

    pub fn take(&self) -> Vec<Picture> {
        Vec::new()
    }

    pub fn counts(&self) -> Counts {
        Counts::new()
    }
}

/// Drivers come with the system here, which keeps them up to date.
pub fn graphics_drivers() -> Vec<Driver> {
    Vec::new()
}

fn interface_with(address: IpAddr) -> Option<String> {
    let mut list = std::ptr::null_mut();
    // SAFETY: `list` is a live local; on success it holds a list that is freed below.
    if unsafe { libc::getifaddrs(&raw mut list) } != 0 {
        return None;
    }
    let mut found = None;
    let mut next = list;
    while !next.is_null() && found.is_none() {
        // SAFETY: `next` is an entry of the list, its address is checked for null and family
        // before it is read as IPv4, and the name ends with a zero.
        unsafe {
            let entry = &*next;
            if !entry.ifa_addr.is_null() && i32::from((*entry.ifa_addr).sa_family) == libc::AF_INET
            {
                let ipv4 = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
                if address == Ipv4Addr::from(u32::from_be(ipv4.sin_addr.s_addr)) {
                    let name = CStr::from_ptr(entry.ifa_name);
                    found = Some(name.to_string_lossy().into_owned());
                }
            }
            next = entry.ifa_next;
        }
    }
    // SAFETY: the list came from getifaddrs and is not used any more.
    unsafe { libc::freeifaddrs(list) };
    found
}

pub fn default_interface() -> Result<String> {
    let table =
        fs::read_to_string("/proc/net/route").map_err(Error::file("read", "/proc/net/route"))?;
    table
        .lines()
        .skip(1)
        .find_map(|line| {
            let mut columns = line.split_whitespace();
            let interface = columns.next()?;
            (columns.next()? == "00000000").then(|| interface.to_owned())
        })
        .ok_or(Error::NothingToTune("no default route"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn wifi_strength_is_in_percent() {
        let table = "Inter-| sta-|   Quality\n face | tus | link level noise\n wlan0: 0000   49.  -61.  -256        0\n";
        assert_eq!(parse_wireless(table, "wlan0"), Some(70));
        assert_eq!(parse_wireless(table, "eth0"), None);
    }

    #[test]
    fn parses_established_rows_of_owned_sockets_only() {
        let row = |state: &str, inode: u64| {
            format!(
                "0: 0100007F:1F90 0102000A:17E0 {state} 00000000:00000000 00:00000000 00000000 0 0 {inode} 1"
            )
        };
        let inodes = HashSet::from([42]);
        assert_eq!(
            parse_tcp_row(&row("01", 42), &inodes),
            Some("10.0.2.1:6112".parse().unwrap())
        );
        assert_eq!(parse_tcp_row(&row("06", 42), &inodes), None);
        assert_eq!(parse_tcp_row(&row("01", 7), &inodes), None);
    }

    #[test]
    fn echo_request_checksum_validates() {
        let packet = echo_request(0xbeef, 0x1234);
        let sum: u32 = packet
            .chunks(2)
            .map(|p| u32::from(u16::from_be_bytes([p[0], p[1]])))
            .sum();
        assert_eq!((sum & 0xffff) + (sum >> 16), 0xffff);
    }
}
