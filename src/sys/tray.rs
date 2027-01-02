//! The icon beside the clock, its menu and its messages.

use std::{
    cell::OnceCell,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{Diagnostics::Debug::MessageBeep, LibraryLoader::GetModuleHandleW},
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NOSOUND, NIIF_WARNING, NIM_ADD,
                NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, AppendMenuW, CreateIcon, CreatePopupMenu,
                CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW,
                FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
                HICON, IDI_APPLICATION, IsIconic, LoadIconW, MB_ICONWARNING, MF_CHECKED, MF_STRING,
                MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
                RegisterWindowMessageW, SM_CXSMICON, SW_RESTORE, SetForegroundWindow, ShowWindow,
                TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
                WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::{TrayEvent, windows::wide};
use crate::{
    glance::{Glance, Light, picture},
    i18n::tr,
};

/// Also how a second start of the program finds the first one.
const CLASS: PCWSTR = w!("netlane-tray");
const ICON_ID: u32 = 1;
const ICON_CLICKED: u32 = WM_APP + 1;
const OPEN_REQUESTED: u32 = WM_APP + 2;
/// Sent by the installer before it replaces the program. `tools/installer.nsi` has the number too.
const QUIT_REQUESTED: u32 = WM_APP + 3;
const LOOK_CHANGED: u32 = WM_APP + 4;
/// Number that `build.rs` gives the icon in the program file.
const PROGRAM_ICON: PCWSTR = 1 as PCWSTR;

/// What the icon shows now: a picture, if it is not that of the program, and the text on hover.
/// Kept for the case that the taskbar starts again.
type Look = Arc<Mutex<(isize, String)>>;

struct State {
    on_event: Box<dyn Fn(TrayEvent)>,
    /// Windows sends this when the taskbar starts again and has forgotten all icons.
    taskbar_created: u32,
    icon: HICON,
    look: Look,
    shown: Arc<AtomicBool>,
    overlay: Arc<AtomicBool>,
}

thread_local! {
    /// Set once by the thread that owns the window, before the window exists.
    static STATE: OnceCell<State> = const { OnceCell::new() };
}

/// Dropping it removes the icon.
pub struct Tray {
    window: isize,
    shown: Arc<AtomicBool>,
    look: Look,
    overlay: Arc<AtomicBool>,
    /// Pictures that were made already, each once.
    pictures: Vec<(Light, isize)>,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// `on_event` is called on the thread of the icon. `None` if Windows allows no window.
    pub fn start(on_event: impl Fn(TrayEvent) + Send + 'static) -> Option<Self> {
        let shown = Arc::new(AtomicBool::new(false));
        let look: Look = Arc::new(Mutex::new((0, "Netlane".into())));
        let overlay = Arc::new(AtomicBool::new(false));
        let (created, window) = mpsc::channel();
        let thread = thread::spawn({
            let (shown, look) = (Arc::clone(&shown), Arc::clone(&look));
            let overlay = Arc::clone(&overlay);
            move || run(Box::new(on_event), shown, look, overlay, &created)
        });
        let window = window.recv().ok()?;
        Some(Self {
            window,
            shown,
            look,
            overlay,
            pictures: Vec::new(),
            thread: Some(thread),
        })
    }

    /// False when there is no taskbar, so a hidden window could not be opened again.
    pub fn is_shown(&self) -> bool {
        self.shown.load(Ordering::Relaxed)
    }

    /// Whether the overlay has a tick in the menu.
    pub fn mark_overlay(&self, on: bool) {
        self.overlay.store(on, Ordering::Relaxed);
    }

    /// Changes the picture and the text on hover.
    pub fn show(&mut self, glance: &Glance) {
        let picture = self.picture(glance.light);
        let look = (picture, glance.text.clone());
        *self.look.lock().unwrap_or_else(PoisonError::into_inner) = look;
        // SAFETY: posting to a window that is gone only fails.
        unsafe { PostMessageW(self.window as HWND, LOOK_CHANGED, 0, 0) };
    }

    /// Zero stands for the icon of the program.
    fn picture(&mut self, light: Light) -> isize {
        if light == Light::Off {
            return 0;
        }
        if let Some((_, known)) = self.pictures.iter().find(|(l, _)| *l == light) {
            return *known;
        }
        let made = make_icon(light) as isize;
        self.pictures.push((light, made));
        made
    }

    /// Windows holds messages back during most full-screen games. The sound is separate and
    /// still heard.
    pub fn notify(&self, title: &str, text: &str, sound: bool) {
        let mut data = icon_data(self.window as HWND);
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING | NIIF_NOSOUND;
        copy(title, &mut data.szInfoTitle);
        copy(text, &mut data.szInfo);
        // SAFETY: `data` is complete and only read during the call.
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &raw const data);
            if sound {
                MessageBeep(MB_ICONWARNING);
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: posting to a window that is gone only fails.
        unsafe { PostMessageW(self.window as HWND, WM_CLOSE, 0, 0) };
        if let Some(thread) = self.thread.take() {
            // The icon is removed by the thread; there is nothing to do if it has failed.
            let _ = thread.join();
        }
        for (_, icon) in self.pictures.drain(..) {
            // SAFETY: made by `make_icon`, and the icon in the taskbar is gone.
            unsafe { DestroyIcon(icon as HICON) };
        }
    }
}

pub fn is_running() -> bool {
    // SAFETY: plain call with a constant name.
    unsafe { !FindWindowW(CLASS, null()).is_null() }
}

/// Brings a window of ours with this title to the front. False if there is none.
pub fn show_window(title: &str) -> bool {
    let title = super::windows::wide(title);
    // SAFETY: the title ends with a zero, and a window that is gone only makes the calls fail.
    unsafe {
        let window = FindWindowW(null(), title.as_ptr());
        if window.is_null() {
            return false;
        }
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window) != 0
    }
}

/// Opens the window of a netlane that is running already. False if there is none.
pub fn open_running_window() -> bool {
    // SAFETY: plain calls; a window that is gone meanwhile only makes them fail.
    unsafe {
        let window = FindWindowW(CLASS, null());
        if window.is_null() {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, &raw mut process);
        // Without this, Windows keeps the other window behind the present one.
        AllowSetForegroundWindow(process);
        PostMessageW(window, OPEN_REQUESTED, 0, 0) != 0
    }
}

/// Null if Windows cannot make it. Then the icon of the program stays.
fn make_icon(light: Light) -> HICON {
    // SAFETY: plain query.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64);
    let mut pixels = picture(size as usize, light);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        // Windows wants blue first.
        pixel.swap(0, 2);
    }
    // One bit per pixel, in rows of whole 16 bits. Zero means that the colours decide.
    let mask = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
    // SAFETY: both buffers have the size that `size` and the bits per pixel ask for.
    unsafe {
        CreateIcon(
            null_mut(),
            size,
            size,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    }
}

fn run(
    on_event: Box<dyn Fn(TrayEvent)>,
    shown: Arc<AtomicBool>,
    look: Look,
    overlay: Arc<AtomicBool>,
    created: &mpsc::Sender<isize>,
) {
    // SAFETY: the class and window belong to this thread, whose state is set before the window
    // exists. All pointers are to live locals or constants.
    unsafe {
        let module = GetModuleHandleW(null());
        let own = LoadIconW(module, PROGRAM_ICON);
        let icon = if own.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            own
        };
        let state = State {
            on_event,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            icon,
            look,
            shown,
            overlay,
        };
        if STATE.with(|s| s.set(state)).is_err() {
            return;
        }
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: module,
            lpszClassName: CLASS,
            ..std::mem::zeroed()
        };
        RegisterClassW(&raw const class);
        let window = CreateWindowExW(
            0,
            CLASS,
            CLASS,
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if window.is_null() {
            return;
        }
        set_icon(window, NIM_ADD);
        // The owner has given up waiting only if it is gone, and then the window closes below.
        if created.send(window as isize).is_err() {
            PostMessageW(window, WM_CLOSE, 0, 0);
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

unsafe extern "system" fn handle(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let taskbar_created = STATE.with(|s| s.get().map_or(0, |s| s.taskbar_created));
    match message {
        ICON_CLICKED => match long as u32 {
            WM_LBUTTONUP | NIN_BALLOONUSERCLICK => send(TrayEvent::Open),
            WM_RBUTTONUP => {
                if let Some(event) = ask(window) {
                    send(event);
                }
            }
            _ => {}
        },
        OPEN_REQUESTED => send(TrayEvent::Open),
        LOOK_CHANGED => set_icon(window, NIM_MODIFY),
        QUIT_REQUESTED => send(TrayEvent::Quit),
        WM_DESTROY => {
            let data = icon_data(window);
            // SAFETY: `data` names the icon of this window; the second call ends this thread's
            // message loop.
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &raw const data);
                PostQuitMessage(0);
            }
        }
        // Zero is no valid message number here, so an unset state never matches.
        message if message == taskbar_created && message != 0 => set_icon(window, NIM_ADD),
        // SAFETY: passes on exactly what Windows gave.
        _ => return unsafe { DefWindowProcW(window, message, wide, long) },
    }
    0
}

fn send(event: TrayEvent) {
    STATE.with(|s| {
        if let Some(state) = s.get() {
            (state.on_event)(event);
        }
    });
}

fn ask(window: HWND) -> Option<TrayEvent> {
    const OPEN: usize = 1;
    const QUIT: usize = 2;
    const OVERLAY: usize = 3;
    let (open, quit) = (wide(tr("Open Netlane")), wide(tr("Quit Netlane")));
    let overlay = wide(tr("Show overlay"));
    let is_on = STATE.with(|s| {
        s.get()
            .is_some_and(|state| state.overlay.load(Ordering::Relaxed))
    });
    let mark = if is_on { MF_CHECKED } else { MF_UNCHECKED };
    // SAFETY: the menu is created and destroyed here, and the texts and `at` are live locals.
    let picked = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        AppendMenuW(menu, MF_STRING, OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING | mark, OVERLAY, overlay.as_ptr());
        AppendMenuW(menu, MF_STRING, QUIT, quit.as_ptr());
        let mut at = POINT::default();
        GetCursorPos(&raw mut at);
        // Otherwise the menu stays open when the player clicks somewhere else.
        SetForegroundWindow(window);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            0,
            window,
            null(),
        );
        DestroyMenu(menu);
        picked
    };
    match picked as usize {
        OPEN => Some(TrayEvent::Open),
        OVERLAY => Some(TrayEvent::Overlay),
        QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

fn set_icon(window: HWND, action: NOTIFY_ICON_MESSAGE) {
    STATE.with(|s| {
        let Some(state) = s.get() else { return };
        let mut data = icon_data(window);
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = ICON_CLICKED;
        let (picture, text) = state
            .look
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        data.hIcon = if picture == 0 {
            state.icon
        } else {
            picture as HICON
        };
        copy(&text, &mut data.szTip);
        // SAFETY: `data` is complete and only read during the call.
        let done = unsafe { Shell_NotifyIconW(action, &raw const data) } != 0;
        if action == NIM_ADD {
            state.shown.store(done, Ordering::Relaxed);
        }
    });
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        ..Default::default()
    }
}

/// Cuts text that is too long and always leaves a zero at the end.
fn copy<const N: usize>(text: &str, target: &mut [u16; N]) {
    let mut used = 0;
    for character in text.chars() {
        let mut units = [0; 2];
        let units = character.encode_utf16(&mut units);
        if used + units.len() >= N {
            break;
        }
        target[used..used + units.len()].copy_from_slice(units);
        used += units.len();
    }
    target[used..].fill(0);
}

#[cfg(test)]
mod tests {
    use super::copy;

    #[test]
    fn long_text_is_cut_between_characters() {
        let mut target = [7u16; 5];
        copy("abc\u{1F3AE}", &mut target);
        assert_eq!(target, [97, 98, 99, 0, 0]);
        copy("abcdefg", &mut target);
        assert_eq!(target, [97, 98, 99, 100, 0]);
    }
}
