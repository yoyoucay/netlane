//! Hears from Windows when a game hands it a picture, as Microsoft's own tools do. Nothing goes
//! into the game, and only the time and the number of the program are read.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    io,
    mem::size_of,
    ptr::{null, null_mut},
    sync::{Arc, Mutex, PoisonError},
    thread::{self, JoinHandle},
};

use windows_sys::{
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, LocalFree},
        NetworkManagement::NetManagement::{
            LOCALGROUP_MEMBERS_INFO_0, MAX_PREFERRED_LENGTH, NetApiBufferFree,
            NetLocalGroupAddMembers, NetLocalGroupDelMembers, NetLocalGroupGetMembers,
        },
        Security::{
            Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW},
            CheckTokenMembership, EqualSid, GetTokenInformation, LookupAccountSidW, PSID,
            TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::{
            Diagnostics::Etw::{
                CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, ENABLE_TRACE_PARAMETERS,
                ENABLE_TRACE_PARAMETERS_VERSION_2, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                EVENT_FILTER_DESCRIPTOR, EVENT_FILTER_EVENT_ID, EVENT_FILTER_TYPE_EVENT_ID,
                EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
                EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW,
                PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE,
                ProcessTrace, StartTraceW, WNODE_FLAG_TRACED_GUID,
            },
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    },
    core::{GUID, PWSTR},
};

use super::windows::{Owned, from_wide, is_elevated, wide};
use crate::{
    error::{Error, Result},
    frames::Picture,
};

/// Each purpose has a session of its own. With one name for both, the command line would end the
/// session of the window.
const WINDOW: &str = "netlane frames";
const COMMAND: &str = "netlane frames command";
/// Performance Log Users. Its members may listen to such events without administrator rights.
const GROUP: &str = "S-1-5-32-559";

const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
const DXGKRNL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);

struct Source {
    name: &'static str,
    provider: GUID,
    /// The event for the beginning of "present".
    event: u16,
    from_kernel: bool,
}

const SOURCES: [Source; 3] = [
    Source {
        name: "DXGI",
        provider: DXGI,
        event: 42,
        from_kernel: false,
    },
    Source {
        name: "D3D9",
        provider: D3D9,
        event: 1,
        from_kernel: false,
    },
    Source {
        name: "DxgKrnl",
        provider: DXGKRNL,
        event: 184,
        from_kernel: true,
    },
];

/// Events of the watched programs: source, number, and how often.
pub type Counts = BTreeMap<(&'static str, u16), u32>;

#[derive(Default)]
struct Inbox {
    programs: Mutex<Vec<u32>>,
    pictures: Mutex<Vec<Picture>>,
    /// Only filled for a diagnosis.
    counts: Option<Mutex<Counts>>,
}

fn open<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Listens until it is dropped. After a crash, Windows keeps the session until the next start of
/// netlane or of Windows. It then only fills a small buffer.
pub struct FrameWatch {
    inbox: Arc<Inbox>,
    session: CONTROLTRACE_HANDLE,
    trace: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
}

/// The settings of the session, with room for its name behind them, as Windows wants it.
#[repr(C)]
struct Properties {
    settings: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

impl Properties {
    fn new() -> Self {
        const BUFFER_KILOBYTES: u32 = 64;
        const BY_PERFORMANCE_COUNTER: u32 = 1;
        // SAFETY: both parts are plain numbers, for which zero is valid.
        let mut this: Self = unsafe { std::mem::zeroed() };
        this.settings.Wnode.BufferSize = size_of::<Self>() as u32;
        this.settings.Wnode.ClientContext = BY_PERFORMANCE_COUNTER;
        this.settings.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        this.settings.BufferSize = BUFFER_KILOBYTES;
        this.settings.MinimumBuffers = 4;
        this.settings.MaximumBuffers = 16;
        this.settings.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        // In seconds, and the shortest there is. Otherwise events wait until a buffer is full.
        this.settings.FlushTimer = 1;
        this.settings.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        this
    }
}

impl FrameWatch {
    pub fn start() -> Result<Self> {
        Self::start_with(WINDOW, Inbox::default(), true)
    }

    /// The same, for the command line.
    pub fn start_beside() -> Result<Self> {
        Self::start_with(COMMAND, Inbox::default(), true)
    }

    /// True when somebody else has ended the session.
    pub fn has_ended(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Counts all events of the sources, to find out what a game uses.
    pub fn diagnose() -> Result<Self> {
        let inbox = Inbox {
            counts: Some(Mutex::default()),
            ..Inbox::default()
        };
        Self::start_with(COMMAND, inbox, false)
    }

    fn start_with(name: &str, inbox: Inbox, only_pictures: bool) -> Result<Self> {
        let session = start_session(name)?;
        let mut watch = Self {
            inbox: Arc::new(inbox),
            session,
            trace: PROCESSTRACE_HANDLE::default(),
            thread: None,
        };
        for source in &SOURCES {
            enable(session, source, only_pictures)?;
        }
        let mut name = wide(name);
        // SAFETY: all fields are numbers or pointers, for which zero is valid.
        let mut log: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
        log.LoggerName = name.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        // Lives as long as `watch`, whose drop waits for the thread that uses it.
        log.Context = Arc::as_ptr(&watch.inbox).cast_mut().cast();
        // SAFETY: `log` and the name are live locals, and are copied.
        watch.trace = unsafe { OpenTraceW(&raw mut log) };
        if watch.trace.Value == u64::MAX {
            return Err(Error::Os(
                "listening to pictures",
                io::Error::last_os_error(),
            ));
        }
        let trace = watch.trace.Value;
        watch.thread = Some(thread::spawn(move || {
            let trace = PROCESSTRACE_HANDLE { Value: trace };
            // SAFETY: the handle is open until this returns, which it does when the session ends.
            unsafe { ProcessTrace(&raw const trace, 1, null(), null()) };
        }));
        Ok(watch)
    }

    /// Only these programs are counted.
    pub fn follow(&self, programs: &[u32]) {
        *open(&self.inbox.programs) = programs.to_vec();
    }

    /// What came since the last call. Windows delivers once a second.
    pub fn take(&self) -> Vec<Picture> {
        std::mem::take(&mut *open(&self.inbox.pictures))
    }

    pub fn counts(&self) -> Counts {
        self.inbox
            .counts
            .as_ref()
            .map(|counts| open(counts).clone())
            .unwrap_or_default()
    }
}

impl Drop for FrameWatch {
    fn drop(&mut self) {
        let mut properties = Properties::new();
        // SAFETY: the session was started here, and the properties are a live local.
        unsafe {
            ControlTraceW(
                self.session,
                null(),
                (&raw mut properties).cast(),
                EVENT_TRACE_CONTROL_STOP,
            );
        }
        if let Some(thread) = self.thread.take() {
            // SAFETY: opened in `start_with` and closed once. The thread ends with the session.
            unsafe { CloseTrace(self.trace) };
            let _ = thread.join();
        }
    }
}

fn start_session(name: &str) -> Result<CONTROLTRACE_HANDLE> {
    let name = wide(name);
    let mut session = CONTROLTRACE_HANDLE::default();
    // SAFETY: all pointers are to live locals, and the properties have room for the name.
    let mut start = || unsafe {
        let mut properties = Properties::new();
        StartTraceW(
            &raw mut session,
            name.as_ptr(),
            (&raw mut properties).cast(),
        )
    };
    let mut code = start();
    if code == ERROR_ALREADY_EXISTS {
        // Left over from a crash.
        let mut properties = Properties::new();
        // SAFETY: as above. The name alone is enough to stop it.
        unsafe {
            ControlTraceW(
                CONTROLTRACE_HANDLE::default(),
                name.as_ptr(),
                (&raw mut properties).cast(),
                EVENT_TRACE_CONTROL_STOP,
            );
        }
        code = start();
    }
    match code {
        ERROR_SUCCESS => Ok(session),
        ERROR_ACCESS_DENIED => Err(Error::FramesDenied),
        code => Err(failure("starting to listen to pictures", code)),
    }
}

fn enable(session: CONTROLTRACE_HANDLE, source: &Source, only_pictures: bool) -> Result<()> {
    const ALL_LEVELS: u8 = 5;
    // Windows throws everything else away before it costs anything.
    let wanted = EVENT_FILTER_EVENT_ID {
        FilterIn: true,
        Reserved: 0,
        Count: 1,
        Events: [source.event],
    };
    let mut filter = EVENT_FILTER_DESCRIPTOR {
        Ptr: (&raw const wanted) as u64,
        Size: size_of::<EVENT_FILTER_EVENT_ID>() as u32,
        Type: EVENT_FILTER_TYPE_EVENT_ID,
    };
    let parameters = ENABLE_TRACE_PARAMETERS {
        Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
        EnableFilterDesc: if only_pictures {
            &raw mut filter
        } else {
            null_mut()
        },
        FilterDescCount: u32::from(only_pictures),
        ..ENABLE_TRACE_PARAMETERS::default()
    };
    // SAFETY: the session is open and all pointers are to live locals.
    let code = unsafe {
        EnableTraceEx2(
            session,
            &raw const source.provider,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            ALL_LEVELS,
            0,
            0,
            0,
            &raw const parameters,
        )
    };
    match code {
        ERROR_SUCCESS => Ok(()),
        ERROR_ACCESS_DENIED => Err(Error::FramesDenied),
        code => Err(failure("asking for pictures", code)),
    }
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: Windows passes a valid record, and the context is the inbox, which lives until the
    // thread that calls this has ended.
    let (header, inbox) = unsafe {
        (
            &(*record).EventHeader,
            &*(*record).UserContext.cast::<Inbox>(),
        )
    };
    let is = |source: &&Source| same(&source.provider, &header.ProviderId);
    let Some(source) = SOURCES.iter().find(is) else {
        return;
    };
    if !open(&inbox.programs).contains(&header.ProcessId) {
        return;
    }
    let event = header.EventDescriptor.Id;
    if let Some(counts) = &inbox.counts {
        *open(counts).entry((source.name, event)).or_default() += 1;
    }
    if event == source.event {
        open(&inbox.pictures).push(Picture {
            at: u64::try_from(header.TimeStamp).unwrap_or(0),
            from_kernel: source.from_kernel,
        });
    }
}

fn same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

/// A security id that Windows has allocated from text.
struct Sid(PSID);

impl Sid {
    fn parse(text: &str) -> Result<Self> {
        let mut sid = null_mut();
        // SAFETY: the text ends with a zero and `sid` is a live local.
        if unsafe { ConvertStringSidToSidW(wide(text).as_ptr(), &raw mut sid) } == 0 {
            return Err(Error::Os("reading a user id", io::Error::last_os_error()));
        }
        Ok(Self(sid))
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: allocated by ConvertStringSidToSidW and freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// Whether this sign-in may listen to pictures.
pub fn may_watch_frames() -> bool {
    if is_elevated() {
        return true;
    }
    let Ok(group) = Sid::parse(GROUP) else {
        return false;
    };
    let mut member = 0;
    // SAFETY: null means this program itself, and both other pointers are valid.
    unsafe { CheckTokenMembership(null_mut(), group.0, &raw mut member) != 0 && member != 0 }
}

/// The user of this program, as text that stays the same after renaming.
pub fn own_user() -> Result<String> {
    let failed = || Error::Os("looking up your user", io::Error::last_os_error());
    let mut token = null_mut();
    // SAFETY: `token` is a live local.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(failed());
    }
    let token = Owned(token);
    // u64 storage keeps the answer aligned. It is a pointer and at most 68 bytes.
    let mut answer = [0u64; 32];
    let mut size = 0;
    // SAFETY: the buffer and its size belong together, and the text is copied before it is freed.
    unsafe {
        if GetTokenInformation(
            token.0,
            TokenUser,
            answer.as_mut_ptr().cast(),
            size_of_val(&answer) as u32,
            &raw mut size,
        ) == 0
        {
            return Err(failed());
        }
        let user = (*answer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let mut text: PWSTR = null_mut();
        if ConvertSidToStringSidW(user, &raw mut text) == 0 {
            return Err(failed());
        }
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        let result = from_wide(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(result)
    }
}

/// The name of the group differs between languages.
fn group_name(group: &Sid) -> Result<Vec<u16>> {
    let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
    let (mut name_size, mut domain_size) = (name.len() as u32, domain.len() as u32);
    let mut kind = 0;
    // SAFETY: each buffer is passed with its size.
    let found = unsafe {
        LookupAccountSidW(
            null(),
            group.0,
            name.as_mut_ptr(),
            &raw mut name_size,
            domain.as_mut_ptr(),
            &raw mut domain_size,
            &raw mut kind,
        )
    };
    if found == 0 {
        return Err(Error::Os(
            "looking up the group for performance logs",
            io::Error::last_os_error(),
        ));
    }
    Ok(name[..=name_size as usize].to_vec())
}

pub fn is_frames_member(user: &str) -> Result<bool> {
    let (group, user) = (Sid::parse(GROUP)?, Sid::parse(user)?);
    let name = group_name(&group)?;
    let mut list: *mut u8 = null_mut();
    let (mut read, mut total) = (0, 0);
    // SAFETY: the name ends with a zero, and the out pointers are live locals.
    let code = unsafe {
        NetLocalGroupGetMembers(
            null(),
            name.as_ptr(),
            0,
            &raw mut list,
            MAX_PREFERRED_LENGTH,
            &raw mut read,
            &raw mut total,
            null_mut(),
        )
    };
    if code != ERROR_SUCCESS {
        return Err(failure("reading the group for performance logs", code));
    }
    if list.is_null() {
        return Ok(false);
    }
    // SAFETY: on success the list has `read` entries of this kind, and is freed once after use.
    unsafe {
        let members =
            std::slice::from_raw_parts(list.cast::<LOCALGROUP_MEMBERS_INFO_0>(), read as usize);
        let found = members
            .iter()
            .any(|member| EqualSid(member.lgrmi0_sid, user.0) != 0);
        NetApiBufferFree(list.cast::<c_void>());
        Ok(found)
    }
}

/// Lets the user listen to pictures from the next sign-in on, or takes that back. Nothing happens
/// if it is that way already.
pub fn set_frames_member(user: &str, member: bool) -> Result<()> {
    if is_frames_member(user)? == member {
        return Ok(());
    }
    let (group, user) = (Sid::parse(GROUP)?, Sid::parse(user)?);
    let name = group_name(&group)?;
    let entry = LOCALGROUP_MEMBERS_INFO_0 { lgrmi0_sid: user.0 };
    let change = if member {
        NetLocalGroupAddMembers
    } else {
        NetLocalGroupDelMembers
    };
    // SAFETY: the name ends with a zero, and one entry of level 0 is passed.
    let code = unsafe { change(null(), name.as_ptr(), 0, (&raw const entry).cast(), 1) };
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(failure("changing the group for performance logs", code)),
    }
}

fn failure(action: &'static str, code: u32) -> Error {
    Error::Os(action, io::Error::from_raw_os_error(code as i32))
}
