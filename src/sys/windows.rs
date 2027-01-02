use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io,
    mem::{size_of, zeroed},
    net::{Ipv4Addr, SocketAddrV4},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use chrono::NaiveDate;
use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{
    GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW,
};
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OPENFILENAMEW,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER,
        ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
        RECT, STATUS_INFO_LENGTH_MISMATCH,
    },
    NetworkManagement::IpHelper::{
        ConvertInterfaceIndexToLuid, ConvertInterfaceLuidToGuid, GetBestInterface,
        GetExtendedTcpTable, GetIfEntry2, ICMP_ECHO_REPLY, IF_TYPE_IEEE80211, IF_TYPE_PROP_VIRTUAL,
        IF_TYPE_TUNNEL, IP_OPTION_INFORMATION, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
        MIB_IF_ROW2, MIB_TCP_STATE_ESTAB, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
        TCP_TABLE_OWNER_PID_CONNECTIONS,
    },
    Networking::WinSock::AF_INET,
    System::{
        Com::CoTaskMemFree,
        Console::GetConsoleProcessList,
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Registry::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, REG_SZ, RRF_RT_REG_DWORD,
            RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
        },
        Threading::{
            CREATE_NO_WINDOW, GetExitCodeProcess, INFINITE, OpenProcess,
            PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, WaitForSingleObject,
        },
    },
    UI::{
        Shell::{
            FOLDERID_Documents, IsUserAnAdmin, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
            SHGetKnownFolderPath, ShellExecuteExW, ShellExecuteW,
        },
        WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowRect,
            GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, MB_ICONERROR,
            MessageBoxW, PostMessageW, SPI_GETCLIENTAREAANIMATION, SW_HIDE, SW_SHOWNORMAL,
            SystemParametersInfoW, WM_CLOSE, WS_EX_TOOLWINDOW,
        },
    },
};

use super::{
    BACKGROUND_ARG, Process, ProcessUse, Program, Reply, friendly_name, in_game_folder,
    without_ending,
};
use crate::{
    apps::Memory,
    error::{Error, Result},
    profile::{NetMode, is_no_game},
    ready::{Driver, Space, Traffic},
    vpn::Connection,
};

const IP_SUCCESS: u32 = 0;
const IP_STATUS_BASE: u32 = 11000;
const IP_TTL_EXPIRED_TRANSIT: u32 = 11013;
const IP_GENERAL_FAILURE: u32 = 11050;

pub(super) struct Owned(pub(super) HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by a successful open and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

struct IcmpHandle(HANDLE);

impl Drop for IcmpHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from IcmpCreateFile and is closed once.
        unsafe { IcmpCloseHandle(self.0) };
    }
}

pub fn echo(dst: Ipv4Addr, ttl: u8, timeout: Duration) -> Result<Reply> {
    // SAFETY: no arguments.
    let handle = unsafe { IcmpCreateFile() };
    if handle == INVALID_HANDLE_VALUE {
        return Err(Error::IcmpUnavailable(io::Error::last_os_error()));
    }
    let handle = IcmpHandle(handle);
    let payload = [0u8; 24];
    let options = IP_OPTION_INFORMATION {
        Ttl: ttl,
        Tos: 0,
        Flags: 0,
        OptionsSize: 0,
        OptionsData: null_mut(),
    };
    // u64 storage keeps the reply header aligned.
    let mut reply = [0u64; 32];
    // SAFETY: every pointer references a live local and the sizes passed match them.
    let count = unsafe {
        IcmpSendEcho(
            handle.0,
            u32::from(dst).to_be(),
            payload.as_ptr().cast(),
            payload.len() as u16,
            &raw const options,
            reply.as_mut_ptr().cast(),
            size_of::<[u64; 32]>() as u32,
            timeout.as_millis() as u32,
        )
    };
    if count == 0 {
        let error = io::Error::last_os_error();
        return match error.raw_os_error().map(|code| code as u32) {
            Some(IP_STATUS_BASE..=IP_GENERAL_FAILURE) => Ok(Reply::Timeout),
            _ => Err(Error::Os("ICMP probe", error)),
        };
    }
    // SAFETY: a non-zero count means the buffer starts with a filled ICMP_ECHO_REPLY.
    let reply = unsafe { &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>() };
    let ms = f64::from(reply.RoundTripTime);
    Ok(match reply.Status {
        IP_SUCCESS => Reply::Echo { ms },
        IP_TTL_EXPIRED_TRANSIT => Reply::Hop {
            from: Ipv4Addr::from(u32::from_be(reply.Address)),
            ms,
        },
        _ => Reply::Timeout,
    })
}

/// Uses only the process list and image path. It never opens the game with memory access rights,
/// so anti-cheat has nothing to object to.
pub fn find_processes(names: &[String]) -> Result<Vec<Process>> {
    Ok(list_processes()?
        .into_iter()
        .filter_map(|(pid, running)| {
            let name = names.iter().find(|n| running.eq_ignore_ascii_case(n))?;
            Some(Process {
                pid,
                name: name.clone(),
                dirs: image_path(pid)
                    .and_then(|p| p.parent().map(Path::to_path_buf))
                    .into_iter()
                    .collect(),
            })
        })
        .collect())
}

/// Names of running programs, for pickers.
pub fn process_names() -> Result<Vec<String>> {
    Ok(list_processes()?
        .into_iter()
        .map(|(_, name)| name)
        .filter(|name| name.to_ascii_lowercase().ends_with(".exe"))
        .collect())
}

/// Overlays and background helpers own windows that nobody would call an open program.
fn is_helper_window(window: HWND) -> bool {
    const MIN_WIDTH: i32 = 200;
    const MIN_HEIGHT: i32 = 100;
    let mut area = RECT::default();
    // SAFETY: plain queries on a window handle, which may be stale; `area` is a live local.
    unsafe {
        if GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            || !GetWindow(window, GW_OWNER).is_null()
        {
            return true;
        }
        // Minimised windows report a tiny size, and games minimise when netlane comes to front.
        IsIconic(window) == 0
            && GetWindowRect(window, &raw mut area) != 0
            && (area.right - area.left < MIN_WIDTH || area.bottom - area.top < MIN_HEIGHT)
    }
}

/// Parts of Windows that always own a window.
const SHELL: [&str; 5] = [
    "explorer.exe",
    "ApplicationFrameHost.exe",
    "TextInputHost.exe",
    "SystemSettings.exe",
    "Taskmgr.exe",
];

pub(super) struct Window {
    pub handle: HWND,
    pub pid: u32,
    title: String,
    helper: bool,
}

pub(super) fn titled_windows() -> Result<Vec<Window>> {
    unsafe extern "system" fn collect(handle: HWND, found: LPARAM) -> i32 {
        let mut title = [0u16; 256];
        let mut pid = 0u32;
        // SAFETY: `handle` is valid during the callback, the buffers are live locals, and `found`
        // is the exclusive pointer that titled_windows passes for the duration of EnumWindows.
        unsafe {
            if IsWindowVisible(handle) != 0
                && GetWindowTextW(handle, title.as_mut_ptr(), title.len() as i32) > 0
            {
                GetWindowThreadProcessId(handle, &raw mut pid);
                (*(found as *mut Vec<Window>)).push(Window {
                    handle,
                    pid,
                    title: from_wide(&title).trim().to_owned(),
                    helper: is_helper_window(handle),
                });
            }
        }
        1
    }

    let mut windows: Vec<Window> = Vec::new();
    // SAFETY: the callback matches the expected signature and `windows` outlives the call.
    if unsafe { EnumWindows(Some(collect), (&raw mut windows) as LPARAM) } == 0 {
        return Err(Error::Os("window listing", io::Error::last_os_error()));
    }
    windows.retain(|w| w.pid != std::process::id() && !w.title.is_empty());
    Ok(windows)
}

/// Programs with a visible window, games first. Reads window titles and install folders only.
pub fn open_programs() -> Result<Vec<Program>> {
    let mut windows = titled_windows()?;
    let processes = list_processes()?;
    let mut programs: Vec<Program> = Vec::new();
    // Main windows first, so a game is listed under its own title and not that of a helper.
    windows.sort_by_key(|w| w.helper);
    for window in windows {
        let Some((_, exe)) = processes.iter().find(|(id, _)| *id == window.pid) else {
            continue;
        };
        if SHELL.iter().any(|s| s.eq_ignore_ascii_case(exe))
            || programs.iter().any(|p| p.exe.eq_ignore_ascii_case(exe))
        {
            continue;
        }
        let path = image_path(window.pid);
        let is_game = !is_no_game(exe)
            && path
                .as_ref()
                .is_some_and(|p| in_game_folder(&p.to_string_lossy()));
        if is_game || !window.helper {
            programs.push(Program {
                name: if is_game {
                    window.title
                } else {
                    maker_name(exe, path.as_deref())
                },
                exe: exe.clone(),
                is_game,
            });
        }
    }
    programs.sort_by_key(|p| (!p.is_game, p.name.to_lowercase()));
    Ok(programs)
}

/// What the file of a program says about itself. Each file is read once.
fn maker_name(exe: &str, path: Option<&Path>) -> String {
    static KNOWN: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());
    let Some(path) = path else {
        return without_ending(exe).into();
    };
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(name) = known.get(path) {
        return name.clone();
    }
    let name = friendly_name(
        exe,
        &version_texts(path, ["FileDescription", "ProductName"]),
    );
    known.insert(path.into(), name.clone());
    name
}

/// Texts from the version details of a file, as the file explorer shows them.
fn version_texts<const N: usize>(path: &Path, names: [&str; N]) -> [Option<String>; N] {
    const LARGEST: u32 = 1 << 20;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the path ends with a zero.
    let size = unsafe { GetFileVersionInfoSizeW(file.as_ptr(), null_mut()) };
    if size == 0 || size > LARGEST {
        return names.map(|_| None);
    }
    // u32 storage keeps the details aligned.
    let mut details = vec![0u32; size.div_ceil(4) as usize];
    // SAFETY: the buffer holds at least `size` bytes.
    let read = unsafe { GetFileVersionInfoW(file.as_ptr(), 0, size, details.as_mut_ptr().cast()) };
    if read == 0 {
        return names.map(|_| None);
    }
    // The length counts characters for a text, and bytes for everything else.
    let find = |entry: &str, unit: usize| -> Option<&[u16]> {
        let entry = wide(entry);
        let mut value = null_mut();
        let mut length = 0u32;
        // SAFETY: `details` was filled above. On success, `value` points into it, and `unit` turns
        // the length into the number of u16 that are there.
        unsafe {
            let found = VerQueryValueW(
                details.as_ptr().cast(),
                entry.as_ptr(),
                &raw mut value,
                &raw mut length,
            );
            (found != 0 && length > 0 && !value.is_null())
                .then(|| std::slice::from_raw_parts(value.cast::<u16>(), length as usize / unit))
        }
    };
    let own = find(r"\VarFileInfo\Translation", 2)
        .filter(|pair| pair.len() >= 2)
        .map(|pair| format!("{:04x}{:04x}", pair[0], pair[1]));
    // Some files name a language that they do not have. English is the usual one.
    let languages = own
        .into_iter()
        .chain(["040904b0", "040904e4", "000004b0"].map(String::from));
    let languages: Vec<String> = languages.collect();
    names.map(|name| {
        languages
            .iter()
            .find_map(|language| find(&format!(r"\StringFileInfo\{language}\{name}"), 1))
            .map(from_wide)
            .filter(|text| !text.trim().is_empty())
    })
}

/// Asks every window of the program to close, like its own X button. The program can still ask
/// to save something, or refuse. It is never ended by force.
pub fn close_program(exe: &str) -> Result<()> {
    let nothing = || Error::NothingToClose(exe.into());
    if SHELL.iter().any(|s| s.eq_ignore_ascii_case(exe)) {
        return Err(nothing());
    }
    let pids: Vec<u32> = list_processes()?
        .into_iter()
        .filter(|(_, name)| name.eq_ignore_ascii_case(exe))
        .map(|(pid, _)| pid)
        .collect();
    let windows: Vec<Window> = titled_windows()?
        .into_iter()
        .filter(|w| pids.contains(&w.pid) && !w.helper)
        .collect();
    if windows.is_empty() {
        return Err(nothing());
    }
    for window in windows {
        // SAFETY: posting a message to a window that is gone meanwhile only fails.
        if unsafe { PostMessageW(window.handle, WM_CLOSE, 0, 0) } == 0 {
            return Err(Error::Os("closing the program", io::Error::last_os_error()));
        }
    }
    Ok(())
}

pub fn list_processes() -> Result<Vec<(u32, String)>> {
    // SAFETY: plain call; the result is checked before use.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(Error::Os("process listing", io::Error::last_os_error()));
    }
    let snapshot = Owned(snapshot);
    // SAFETY: PROCESSENTRY32W is plain data for which zero is valid.
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut found = Vec::new();
    // SAFETY: `entry` is initialised with its size as the API requires.
    let mut more = unsafe { Process32FirstW(snapshot.0, &raw mut entry) };
    while more != 0 {
        found.push((entry.th32ProcessID, from_wide(&entry.szExeFile)));
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot.0, &raw mut entry) };
    }
    let end = io::Error::last_os_error();
    if end.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
        return Err(Error::Os("process listing", end));
    }
    Ok(found)
}

/// Asks for all processes at once. That opens none of them, which matters for games: anti-cheat
/// systems watch who opens their process.
pub fn process_use() -> Result<Vec<ProcessUse>> {
    const SPARE: usize = 64 * 1024;
    let mut buffer = vec![0u64; 32 * 1024];
    let mut status = STATUS_INFO_LENGTH_MISMATCH;
    // Programs that start between two calls make the list longer.
    for _ in 0..5 {
        let mut needed = 0u32;
        // SAFETY: the size of the buffer is passed in bytes, and `needed` is a live local.
        status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                size_of_val(buffer.as_slice()) as u32,
                &raw mut needed,
            )
        };
        if status != STATUS_INFO_LENGTH_MISMATCH {
            break;
        }
        buffer.resize((needed as usize + SPARE).div_ceil(size_of::<u64>()), 0);
    }
    if status != 0 {
        return Err(Error::Command {
            command: "the list of programs".into(),
            detail: format!("Windows answered {status:#x}"),
        });
    }
    let mut found = Vec::new();
    let mut offset = 0;
    while offset + size_of::<SYSTEM_PROCESS_INFORMATION>() <= size_of_val(buffer.as_slice()) {
        // SAFETY: the entry is inside the buffer. Copied, because Wine does not align entries.
        let entry = unsafe {
            buffer
                .as_ptr()
                .byte_add(offset)
                .cast::<SYSTEM_PROCESS_INFORMATION>()
                .read_unaligned()
        };
        // The id 0 only stands for a processor that has nothing to do.
        if !entry.UniqueProcessId.is_null() {
            found.push(use_of(&entry));
        }
        match entry.NextEntryOffset {
            0 => break,
            next => offset += next as usize,
        }
    }
    Ok(found)
}

fn use_of(entry: &SYSTEM_PROCESS_INFORMATION) -> ProcessUse {
    // Not named in the header, but unchanged since Windows Vista: private memory in use, then at
    // 32 and 40 the time spent in the program and in Windows, in tenths of a microsecond.
    let field = |at: usize| {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&entry.Reserved1[at..at + 8]);
        u64::from_le_bytes(bytes)
    };
    let name = entry.ImageName;
    let exe = if name.Buffer.is_null() {
        "System".into()
    } else {
        let letters: Vec<u16> = (0..usize::from(name.Length) / 2)
            // SAFETY: Windows puts the name into the same buffer, and `Length` counts bytes.
            .map(|at| unsafe { name.Buffer.add(at).read_unaligned() })
            .collect();
        String::from_utf16_lossy(&letters)
    };
    ProcessUse {
        pid: entry.UniqueProcessId as usize as u32,
        exe,
        busy: Duration::from_nanos((field(32) + field(40)).saturating_mul(100)),
        memory: match field(0) {
            0 => entry.WorkingSetSize as u64,
            private => private,
        },
        // Players are signed in from session 1 on.
        service: entry.SessionId == 0,
    }
}

pub fn memory() -> Result<Memory> {
    // SAFETY: MEMORYSTATUSEX is plain data for which zero is valid.
    let mut status: MEMORYSTATUSEX = unsafe { zeroed() };
    status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `status` is a live local and says how large it is.
    if unsafe { GlobalMemoryStatusEx(&raw mut status) } == 0 {
        return Err(Error::Os("reading the memory", io::Error::last_os_error()));
    }
    Ok(Memory {
        used: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        total: status.ullTotalPhys,
    })
}

/// The page of Windows where the player picks what starts with it.
pub fn open_startup_settings() -> Result<()> {
    shell_open("ms-settings:startupapps", "opening the Windows settings")
}

/// Shows a file in the program that the player uses for it.
pub fn open_file(path: &Path) -> Result<()> {
    shell_open(&path.to_string_lossy(), "opening a file")
}

fn shell_open(what: &str, action: &'static str) -> Result<()> {
    let (verb, page) = (wide("open"), wide(what));
    // SAFETY: the strings are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            page.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    // Up to 32 means an error.
    if result as usize > 32 {
        Ok(())
    } else {
        Err(Error::Os(action, io::Error::last_os_error()))
    }
}

fn image_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: plain call; null is checked.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let process = Owned(process);
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: `length` holds the buffer's capacity.
    let ok =
        unsafe { QueryFullProcessImageNameW(process.0, 0, buffer.as_mut_ptr(), &raw mut length) };
    (ok != 0).then(|| from_wide(&buffer[..length as usize]).into())
}

pub fn tcp_endpoints(pids: &[u32]) -> Result<Vec<SocketAddrV4>> {
    let mut bytes = 32 * 1024u32;
    loop {
        // u32 storage keeps the table aligned.
        let mut buffer = vec![0u32; bytes.div_ceil(4) as usize];
        bytes = (buffer.len() * 4) as u32;
        // SAFETY: `bytes` is the exact size of `buffer`.
        let status = unsafe {
            GetExtendedTcpTable(
                buffer.as_mut_ptr().cast(),
                &raw mut bytes,
                0,
                u32::from(AF_INET),
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            )
        };
        match status {
            0 => {
                // SAFETY: on success the buffer holds a table with dwNumEntries valid rows.
                let rows = unsafe {
                    let table = buffer.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
                    std::slice::from_raw_parts(
                        (&raw const (*table).table).cast::<MIB_TCPROW_OWNER_PID>(),
                        (*table).dwNumEntries as usize,
                    )
                };
                return Ok(rows
                    .iter()
                    .filter(|row| {
                        row.dwState == MIB_TCP_STATE_ESTAB as u32 && pids.contains(&row.dwOwningPid)
                    })
                    .map(|row| {
                        SocketAddrV4::new(
                            Ipv4Addr::from(u32::from_be(row.dwRemoteAddr)),
                            u16::from_be(row.dwRemotePort as u16),
                        )
                    })
                    .collect());
            }
            ERROR_INSUFFICIENT_BUFFER => bytes += 4096,
            code => return Err(win32("TCP table", code)),
        }
    }
}

pub fn init() {}

/// Windows 11 still calls itself version 10, only the build tells them apart.
pub fn speaks_indonesian() -> bool {
    const PRIMARY_LANGUAGE: u16 = 0x3ff;
    const INDONESIAN: u16 = 0x21;
    // SAFETY: the function takes nothing and only returns a number.
    let language = unsafe { GetUserDefaultUILanguage() };
    language & PRIMARY_LANGUAGE == INDONESIAN
}

/// False if the player has switched off the animations of Windows.
pub fn wants_motion() -> bool {
    let mut on: i32 = 1;
    // SAFETY: this query writes one BOOL, for which `on` is a live local.
    let known =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) }
            != 0;
    !known || on != 0
}

pub fn os_name() -> String {
    const FIRST_WINDOWS_11: u32 = 22_000;
    // SAFETY: OSVERSIONINFOW is plain data for which zero is valid.
    let mut info: OSVERSIONINFOW = unsafe { zeroed() };
    info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    // SAFETY: `info` is a live local and says how large it is.
    if unsafe { RtlGetVersion(&raw mut info) } != 0 {
        return "Windows, version unknown".into();
    }
    let name = match info.dwMajorVersion {
        10 if info.dwBuildNumber >= FIRST_WINDOWS_11 => 11,
        major => major,
    };
    format!("Windows {name}, build {}", info.dwBuildNumber)
}

/// Lets the player pick a program, and waits for it. Call it on a thread of its own.
pub fn pick_program(title: &str) -> Option<PathBuf> {
    // Pairs of a name and a pattern, each with a zero at the end, and one more zero.
    let filter: Vec<u16> = "*.exe\0*.exe\0\0".encode_utf16().collect();
    let title = wide(title);
    let mut file = [0u16; 1024];
    let mut question = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_EXPLORER,
        // SAFETY: all other fields may be zero.
        ..unsafe { zeroed() }
    };
    // SAFETY: all texts end with a zero and live until the call returns.
    let picked = unsafe { GetOpenFileNameW(&raw mut question) } != 0;
    picked.then(|| from_wide(&file).into())
}

/// Waits until the player has closed the message. It has a thread of its own, because a message of
/// the calling thread would wake up its windows, also those that have just crashed.
pub fn message_box(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    let shown = std::thread::spawn(move || {
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
    });
    // A message that cannot be shown must not hide the first problem.
    let _ = shown.join();
}

pub fn is_elevated() -> bool {
    // SAFETY: no arguments.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Without the flag every PowerShell call would flash a console over the window or the game.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub(super) fn spawn_elevated(program: &Path, args: &[String]) -> Result<i32> {
    let parameters = args
        .iter()
        .map(|arg| format!("\"{arg}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let (verb, parameters) = (wide("runas"), wide(&parameters));
    let program: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: SHELLEXECUTEINFOW is plain data for which zero is valid.
    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = program.as_ptr();
    info.lpParameters = parameters.as_ptr();
    info.nShow = SW_HIDE;
    // SAFETY: all strings are NUL-terminated and outlive the call.
    if unsafe { ShellExecuteExW(&raw mut info) } == 0 {
        let error = io::Error::last_os_error();
        return Err(match error.raw_os_error() {
            Some(code) if code == ERROR_CANCELLED as i32 => Error::ElevationDeclined,
            _ => Error::Os("elevation", error),
        });
    }
    let process = Owned(info.hProcess);
    let mut code = 1u32;
    // SAFETY: the handle is valid until `process` drops; `code` is a live local.
    unsafe {
        WaitForSingleObject(process.0, INFINITE);
        GetExitCodeProcess(process.0, &raw mut code);
    }
    Ok(code as i32)
}

pub fn state_dir() -> PathBuf {
    std::env::var_os("ProgramData")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from)
        .join("netlane")
}

/// A password or key that Windows keeps for this user, encrypted.
pub fn secret(name: &str) -> Option<String> {
    let (name, mut found) = (wide(name), null_mut());
    // SAFETY: the name ends with a zero. What Windows returns is read before it is freed.
    unsafe {
        if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut found) == 0 {
            return None;
        }
        let secret = &*found;
        let bytes =
            std::slice::from_raw_parts(secret.CredentialBlob, secret.CredentialBlobSize as usize);
        let text = String::from_utf8(bytes.to_vec()).ok();
        CredFree(found.cast());
        text
    }
}

/// An empty text removes it.
pub fn keep_secret(name: &str, text: &str) -> Result<()> {
    let mut name = wide(name);
    if text.is_empty() {
        // SAFETY: the name ends with a zero. It is fine if there was nothing.
        unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
        return Ok(());
    }
    let mut bytes = text.as_bytes().to_vec();
    let mut user = wide("netlane");
    let secret = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: name.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlob: bytes.as_mut_ptr(),
        CredentialBlobSize: bytes.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        // SAFETY: all other fields may be zero.
        ..unsafe { zeroed() }
    };
    // SAFETY: everything it points to lives until the call returns.
    if unsafe { CredWriteW(&raw const secret, 0) } == 0 {
        return Err(Error::Os("keeping the key", io::Error::last_os_error()));
    }
    Ok(())
}

pub fn config_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// Absolute, because a bare name would first match a file planted next to netlane.exe.
pub fn powershell_path() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// True when started by double-click: the window closes as soon as the process exits.
pub fn owns_console() -> bool {
    let mut pids = [0u32; 2];
    // SAFETY: the buffer length is passed.
    unsafe { GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32) == 1 }
}

/// Asks the shell instead of using %USERPROFILE% because OneDrive often relocates Documents.
pub fn documents_dir() -> Option<PathBuf> {
    let mut raw = null_mut();
    // SAFETY: `raw` receives a NUL-terminated string that must be freed even on failure.
    unsafe {
        let status = SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &raw mut raw);
        let path = (status == 0).then(|| {
            let length = (0..).take_while(|&i| *raw.add(i) != 0).count();
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, length)))
        });
        CoTaskMemFree(raw.cast());
        path
    }
}

pub fn net_mode_path(mode: &NetMode) -> Option<PathBuf> {
    let documents = documents_dir()?;
    let path: PathBuf = documents.join(&mode.documents_path).components().collect();
    path.is_file().then_some(path)
}

/// The connection that Windows would use for this address.
pub fn connection_to(address: Ipv4Addr) -> Option<Connection> {
    let mut row = MIB_IF_ROW2::default();
    // SAFETY: both functions fill in live locals, and the second one finds the adapter by the
    // index that the first one gave.
    let found = unsafe {
        GetBestInterface(u32::from(address).to_be(), &raw mut row.InterfaceIndex) == 0
            && GetIfEntry2(&raw mut row) == 0
    };
    found.then(|| Connection {
        name: from_wide(&row.Alias),
        description: from_wide(&row.Description),
        tunnel: matches!(row.Type, IF_TYPE_TUNNEL | IF_TYPE_PROP_VIRTUAL),
    })
}

/// What the connection to the internet has carried so far.
pub fn traffic() -> Option<Traffic> {
    let row = internet_adapter()?;
    Some(Traffic {
        received: row.InOctets,
        sent: row.OutOctets,
    })
}

/// Whether the way to the internet begins with Wi-Fi.
pub(super) fn is_on_wifi() -> bool {
    internet_adapter().is_some_and(|row| row.Type == IF_TYPE_IEEE80211)
}

fn internet_adapter() -> Option<MIB_IF_ROW2> {
    let mut row = MIB_IF_ROW2::default();
    // SAFETY: as in `connection_to`.
    let found = unsafe {
        GetBestInterface(
            u32::from(Ipv4Addr::new(1, 1, 1, 1)).to_be(),
            &raw mut row.InterfaceIndex,
        ) == 0
            && GetIfEntry2(&raw mut row) == 0
    };
    found.then_some(row)
}

/// On the drive with Windows.
pub fn free_space() -> Option<Space> {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let (mut free, mut total) = (0, 0);
    // SAFETY: the path ends with a zero and both numbers are live locals.
    let known = unsafe {
        GetDiskFreeSpaceExW(
            wide(&format!("{drive}\\")).as_ptr(),
            &raw mut free,
            &raw mut total,
            null_mut(),
        )
    };
    (known != 0).then_some(Space { free, total })
}

/// `None` without a battery.
pub fn on_battery() -> Option<bool> {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a live local.
    let known = unsafe { GetSystemPowerStatus(&raw mut status) } != 0;
    let has_battery = status.BatteryFlag != UNKNOWN && status.BatteryFlag & NO_BATTERY == 0;
    (known && has_battery && status.ACLineStatus != UNKNOWN).then_some(status.ACLineStatus == 0)
}

/// Drivers of all graphics cards, also of those that are not built in any more.
pub fn graphics_drivers() -> Vec<Driver> {
    const CARDS: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    const MOST: u32 = 16;
    (0..MOST)
        .filter_map(|number| {
            let key = format!(r"{CARDS}\{number:04}");
            // Windows writes this date the American way in every language.
            let date = registry_text(&key, "DriverDate")?;
            Some(Driver {
                card: registry_text(&key, "DriverDesc")?,
                date: NaiveDate::parse_from_str(&date, "%m-%d-%Y").ok()?,
            })
        })
        .collect()
}

fn registry_text(key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 256];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the strings are NUL-terminated and `text` has `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    (status == 0).then(|| from_wide(&text[..size as usize / 2]).trim().to_owned())
}

/// Registry GUID of the adapter that carries internet traffic, in `{...}` form.
pub fn default_interface() -> Result<String> {
    let mut index = 0;
    // SAFETY: out-pointers reference live locals; each step runs only if the previous succeeded.
    let guid = unsafe {
        let status = GetBestInterface(u32::from(Ipv4Addr::new(1, 1, 1, 1)).to_be(), &raw mut index);
        if status != 0 {
            return Err(win32("route lookup", status));
        }
        let mut luid = zeroed();
        let status = ConvertInterfaceIndexToLuid(index, &raw mut luid);
        if status != 0 {
            return Err(win32("adapter lookup", status));
        }
        let mut guid = zeroed();
        let status = ConvertInterfaceLuidToGuid(&raw const luid, &raw mut guid);
        if status != 0 {
            return Err(win32("adapter lookup", status));
        }
        guid
    };
    let tail = guid.data4.map(|b| format!("{b:02X}")).concat();
    Ok(format!(
        "{{{:08X}-{:04X}-{:04X}-{}-{}}}",
        guid.data1,
        guid.data2,
        guid.data3,
        &tail[..4],
        &tail[4..]
    ))
}

pub fn registry_read(key: &str, name: &str) -> Result<Option<u32>> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated and `value` has `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    match status {
        0 => Ok(Some(value)),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        code => Err(win32("registry read", code)),
    }
}

/// `None` deletes the value.
pub fn registry_write(key: &str, name: &str, value: Option<u32>) -> Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the strings are NUL-terminated and live for the call; the value size is passed.
    let status = unsafe {
        match value {
            Some(value) => RegSetKeyValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                name.as_ptr(),
                REG_DWORD,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            ),
            None => RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr()),
        }
    };
    match status {
        0 => Ok(()),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND if value.is_none() => Ok(()),
        code => Err(win32("registry write", code)),
    }
}

/// Programs that Windows starts when this user signs in.
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "netlane";

/// The command that starts netlane with Windows, if there is one.
fn autostart_command() -> Option<String> {
    let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
    let mut buffer = [0u16; 1024];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: the strings are NUL-terminated, and `bytes` is the size of the buffer.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &raw mut bytes,
        )
    };
    (status == 0).then(|| from_wide(&buffer))
}

pub fn starts_with_system() -> bool {
    autostart_command().is_some()
}

/// Only for the present user, and visible in Task Manager under "Startup apps".
pub fn start_with_system(on: bool) -> Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
    let status = if on {
        let program = std::env::current_exe().map_err(|e| Error::Os("own path lookup", e))?;
        let command = wide(&format!("\"{}\" {BACKGROUND_ARG}", program.display()));
        // SAFETY: the strings are NUL-terminated and the size includes the final zero.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                size_of_val(command.as_slice()) as u32,
            )
        }
    } else {
        // SAFETY: the strings are NUL-terminated.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    };
    match status {
        0 => Ok(()),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND if !on => Ok(()),
        code => Err(win32("the setting to start with Windows", code)),
    }
}

/// After netlane was moved to another folder, Windows would look for it in vain.
pub fn repair_autostart() -> Result<()> {
    let Some(command) = autostart_command() else {
        return Ok(());
    };
    let program = command.trim_start_matches('"').split('"').next();
    if program.is_some_and(|p| Path::new(p).is_file()) {
        Ok(())
    } else {
        start_with_system(true)
    }
}

fn win32(action: &'static str, code: u32) -> Error {
    Error::Os(action, io::Error::from_raw_os_error(code as i32))
}

pub(super) fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain([0]).collect()
}

pub(super) fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
