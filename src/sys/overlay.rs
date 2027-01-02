//! A small window above the game. It is an ordinary window of netlane: it lets every click
//! through, never takes the focus, and has no connection to the game.

use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, AddFontMemResourceEx, BITMAPINFO,
            BITMAPINFOHEADER, BLENDFUNCTION, CLIP_DEFAULT_PRECIS, ClientToScreen,
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, FW_BOLD, FW_SEMIBOLD, GdiFlush, GetMonitorInfoW,
            GetTextExtentPoint32W, HBITMAP, HDC, HFONT, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MonitorFromWindow, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode,
            SetTextAlign, SetTextColor, TA_BASELINE, TRANSPARENT, TextOutW,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
                GetForegroundWindow, GetMessageW, GetWindowRect, GetWindowThreadProcessId,
                HTTRANSPARENT, HWND_TOPMOST, IsIconic, KillTimer, MSG, PostMessageW,
                PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SetTimer, SetWindowPos, ShowWindow, ULW_ALPHA,
                UpdateLayeredWindow, WM_CLOSE, WM_DESTROY, WM_NCHITTEST, WM_TIMER, WNDCLASSW,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::windows::{list_processes, titled_windows, wide};
use crate::{
    fonts::Face,
    overlay::{Content, Layout, When, arrange, compose},
};

const CLASS: PCWSTR = w!("netlane-overlay");
/// Often enough to follow the game when the player switches windows.
const LOOK_EVERY_MS: u32 = 250;
const LIST_EVERY: Duration = Duration::from_secs(2);
const LOOK: usize = 1;
const FADE: usize = 2;
const FADE_EVERY_MS: u32 = 30;
const USUAL_DPI: i32 = 96;

type Shared = Arc<Mutex<Option<Content>>>;

/// Dropping it closes the window.
pub struct Overlay {
    window: isize,
    content: Shared,
    exclusive: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Overlay {
    /// `None` if Windows allows no window.
    pub fn start() -> Option<Self> {
        let content = Shared::default();
        let exclusive = Arc::<AtomicBool>::default();
        let (created, window) = mpsc::channel();
        let thread = thread::spawn({
            let (content, exclusive) = (Arc::clone(&content), Arc::clone(&exclusive));
            move || run(content, exclusive, &created)
        });
        Some(Self {
            window: window.recv().ok()?,
            content,
            exclusive,
            thread: Some(thread),
        })
    }

    /// Whether the game had the whole screen for itself when it was last in front. Then Windows
    /// shows no other window above it.
    pub fn is_shut_out(&self) -> bool {
        self.exclusive.load(Ordering::Relaxed)
    }

    /// The window looks for it by itself.
    pub fn show(&self, content: Content) {
        *self.content.lock().unwrap_or_else(PoisonError::into_inner) = Some(content);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: posting to a window that is gone only fails.
        unsafe { PostMessageW(self.window as HWND, WM_CLOSE, 0, 0) };
        if let Some(thread) = self.thread.take() {
            // A window whose thread has failed is gone already.
            let _ = thread.join();
        }
    }
}

struct State {
    content: Shared,
    /// What the window shows now, or `None` while it is hidden.
    drawn: Option<Drawn>,
    /// How far it has faded in, up to 255.
    part: u8,
    game: Option<Game>,
    exclusive: Arc<AtomicBool>,
}

/// The processes of the game at the last look. Looking through all programs four times a second
/// would be a waste.
struct Game {
    at: Instant,
    programs: Vec<String>,
    processes: Vec<u32>,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    content: Content,
    layout: Layout,
    position: [i32; 2],
}

thread_local! {
    /// Set by the thread that owns the window, before the window exists.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Never held while Windows is called, because that can call `handle` again.
fn with_state<T>(work: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with_borrow_mut(|state| state.as_mut().map(work))
}

fn run(content: Shared, exclusive: Arc<AtomicBool>, created: &mpsc::Sender<isize>) {
    STATE.set(Some(State {
        content,
        drawn: None,
        part: 0,
        game: None,
        exclusive,
    }));
    // SAFETY: the class and window belong to this thread, whose state is set before the window
    // exists. All pointers are to live locals or constants.
    unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(handle),
            hInstance: module,
            lpszClassName: CLASS,
            ..std::mem::zeroed()
        };
        RegisterClassW(&raw const class);
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Netlane overlay"),
            WS_POPUP,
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
        SetTimer(window, LOOK, LOOK_EVERY_MS, None);
        // The owner has given up waiting only if it is gone, and then the window closes below.
        if created.send(window as isize).is_err() {
            PostMessageW(window, WM_CLOSE, 0, 0);
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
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
    match message {
        WM_TIMER if wide == FADE => fade(window),
        WM_TIMER => update(window),
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        // SAFETY: plain calls with the window that Windows gave.
        WM_CLOSE => unsafe {
            DestroyWindow(window);
        },
        // SAFETY: ends the message loop of this thread.
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        // SAFETY: passes on exactly what Windows gave.
        _ => return unsafe { DefWindowProcW(window, message, wide, long) },
    }
    0
}

fn update(window: HWND) {
    let Some((content, before)) = with_state(|state| {
        let content = state
            .content
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        (content, state.drawn.clone())
    }) else {
        return;
    };
    let now = content
        .filter(|content| !content.lines.is_empty())
        .and_then(|content| {
            let (area, dpi) = area_of_game(&content)?;
            let layout = measure(&content, dpi)?;
            let margin = layout.text_height;
            let position = content.form.corner.place(area, layout.size, margin);
            Some(Drawn {
                content,
                layout,
                position,
            })
        });
    if now == before {
        if now.is_some() {
            stay_on_top(window);
        }
        return;
    }
    let appears = before.is_none();
    let part = with_state(|state| {
        state.drawn.clone_from(&now);
        if appears {
            state.part = if super::wants_motion() { 0 } else { u8::MAX };
        }
        state.part
    })
    .unwrap_or(u8::MAX);
    let Some(now) = now else {
        // SAFETY: plain call with a window of this thread.
        unsafe { ShowWindow(window, SW_HIDE) };
        return;
    };
    paint(window, &now, part);
    if appears {
        // SAFETY: plain calls with a window of this thread.
        unsafe {
            ShowWindow(window, SW_SHOWNOACTIVATE);
            if part < u8::MAX {
                SetTimer(window, FADE, FADE_EVERY_MS, None);
            }
        }
    }
    stay_on_top(window);
}

/// One step of becoming visible.
fn fade(window: HWND) {
    const STEP: u8 = 36;
    let Some((drawn, part)) = with_state(|state| {
        state.part = state.part.saturating_add(STEP);
        (state.drawn.clone(), state.part)
    }) else {
        return;
    };
    if let Some(drawn) = &drawn {
        paint(window, drawn, part);
    }
    if drawn.is_none() || part == u8::MAX {
        // SAFETY: plain call with a window of this thread.
        unsafe { KillTimer(window, FADE) };
    }
}

/// Some games put themselves above everything when the player clicks into them.
fn stay_on_top(window: HWND) {
    const ONLY_THE_ORDER: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: plain call with a window of this thread.
    unsafe { SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, ONLY_THE_ORDER) };
}

/// Where the overlay may be as left, top, right and bottom, and how finely that screen shows
/// things. `None` if it has to hide.
fn area_of_game(content: &Content) -> Option<([i32; 4], i32)> {
    // SAFETY: plain query.
    let front = unsafe { GetForegroundWindow() };
    let owner = owner(front);
    let own = owner == std::process::id();
    let (window, whole_screen) = if own && content.preview {
        (front, true)
    } else {
        let game = processes_of_game(&content.programs);
        if game.contains(&owner) {
            notice_exclusive_screen();
            (front, false)
        } else if content.form.when == When::GameOpen {
            let window = largest_window(&game)?;
            // SAFETY: plain query; it is false for a window that is gone.
            (window, unsafe { IsIconic(window) } != 0)
        } else {
            return None;
        }
    };
    // SAFETY: plain queries into live locals. A window that is gone meanwhile makes them fail,
    // which leaves an empty area.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut same) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut same) != 0 {
            dpi = USUAL_DPI as u32;
        }
        let area = if whole_screen {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(monitor, &raw mut info);
            info.rcWork
        } else {
            let mut inside = RECT::default();
            let mut corner = POINT::default();
            GetClientRect(window, &raw mut inside);
            ClientToScreen(window, &raw mut corner);
            RECT {
                left: corner.x,
                top: corner.y,
                right: corner.x + inside.right,
                bottom: corner.y + inside.bottom,
            }
        };
        let filled = area.right > area.left && area.bottom > area.top;
        filled.then_some((
            [area.left, area.top, area.right, area.bottom],
            i32::try_from(dpi).unwrap_or(USUAL_DPI),
        ))
    }
}

/// Zero, which is no program, if there is no window.
fn owner(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: `process` is a live local; a null window only makes the call fail.
    unsafe { GetWindowThreadProcessId(window, &raw mut process) };
    process
}

/// Goes by the names in the list of all programs, which does not open them.
fn processes_of_game(programs: &[String]) -> Vec<u32> {
    let known = with_state(|state| {
        state
            .game
            .as_ref()
            .filter(|game| game.programs == programs && game.at.elapsed() < LIST_EVERY)
            .map(|game| game.processes.clone())
    });
    if let Some(Some(processes)) = known {
        return processes;
    }
    let processes = running(programs);
    with_state(|state| {
        state.game = Some(Game {
            at: Instant::now(),
            programs: programs.to_vec(),
            processes: processes.clone(),
        });
    });
    processes
}

/// The largest window of a game and the program it belongs to.
pub(super) fn game_window(programs: &[String]) -> Option<(HWND, u32)> {
    let window = largest_window(&running(programs))?;
    Some((window, owner(window)))
}

fn running(programs: &[String]) -> Vec<u32> {
    list_processes()
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, exe)| programs.iter().any(|p| p.eq_ignore_ascii_case(exe)))
        .map(|(id, _)| id)
        .collect()
}

/// Games can have small helper windows beside the real one. A minimized window counts too.
fn largest_window(processes: &[u32]) -> Option<HWND> {
    titled_windows()
        .ok()?
        .into_iter()
        .filter(|window| processes.contains(&window.pid))
        .max_by_key(|window| {
            let mut all = RECT::default();
            // SAFETY: `all` is a live local and stays empty if the window is gone.
            unsafe { GetWindowRect(window.handle, &raw mut all) };
            i64::from(all.right - all.left) * i64::from(all.bottom - all.top)
        })
        .map(|window| window.handle)
}

/// Call it while the game is in front.
fn notice_exclusive_screen() {
    let mut state = 0;
    // SAFETY: `state` is a live local.
    let known = unsafe { SHQueryUserNotificationState(&raw mut state) } == 0;
    with_state(|s| {
        let exclusive = known && state == QUNS_RUNNING_D3D_FULL_SCREEN;
        s.exclusive.store(exclusive, Ordering::Relaxed);
    });
}

fn font(face: Face, height: i32) -> HFONT {
    load_font(face);
    let height = (height as f32 * face.scale()).round() as i32;
    let family = super::windows::wide(face.strong_family());
    // Without a weight between, Atkinson Hyperlegible has a bold one.
    let weight = if face == Face::AtkinsonHyperlegible {
        FW_BOLD
    } else {
        FW_SEMIBOLD
    };
    // SAFETY: the name ends with a zero; a negative height asks for the height of the letters.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            u32::from(OUT_DEFAULT_PRECIS),
            u32::from(CLIP_DEFAULT_PRECIS),
            u32::from(ANTIALIASED_QUALITY),
            0,
            family.as_ptr(),
        )
    }
}

/// Lets this program use a font, once. Nothing is installed on the PC. If it fails, Windows takes
/// a font of its own.
fn load_font(face: Face) {
    static LOADED: Mutex<Vec<Face>> = Mutex::new(Vec::new());
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if loaded.contains(&face) {
        return;
    }
    let (bytes, mut count) = (face.strong(), 0);
    // SAFETY: the bytes live as long as the program, and Windows makes its own copy.
    unsafe {
        AddFontMemResourceEx(
            bytes.as_ptr().cast(),
            bytes.len() as u32,
            null(),
            &raw mut count,
        );
    }
    loaded.push(face);
}

/// A picture in memory that Windows can write text on.
struct Canvas {
    context: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    pixels: *mut u8,
    size: [i32; 2],
}

impl Canvas {
    fn new(size: [i32; 2]) -> Option<Self> {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size[0],
            // Negative: the first row is the top one.
            biHeight: -size[1],
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO {
            bmiHeader: header,
            ..Default::default()
        };
        let mut pixels = null_mut();
        // SAFETY: `info` and `pixels` are live locals. What is created is deleted in `drop`, or
        // here if the other part fails.
        unsafe {
            let context = CreateCompatibleDC(null_mut());
            if context.is_null() {
                return None;
            }
            let bitmap = CreateDIBSection(
                context,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut pixels,
                null_mut(),
                0,
            );
            if bitmap.is_null() || pixels.is_null() {
                DeleteDC(context);
                return None;
            }
            Some(Self {
                context,
                bitmap,
                before: SelectObject(context, bitmap),
                pixels: pixels.cast(),
                size,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        let length = self.size[0] as usize * self.size[1] as usize * 4;
        // SAFETY: Windows made exactly this many bytes for the picture, which lives as long as
        // `self`. `GdiFlush` makes sure that it has finished writing.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, length)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: made in `new`, and the old bitmap goes back before the new one is deleted.
        unsafe {
            SelectObject(self.context, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.context);
        }
    }
}

fn width(screen: HDC, text: &str) -> i32 {
    let text = wide(text);
    let mut size = SIZE::default();
    // SAFETY: the length leaves out the zero at the end, and `size` is a live local.
    unsafe { GetTextExtentPoint32W(screen, text.as_ptr(), text.len() as i32 - 1, &raw mut size) };
    size.cx
}

fn measure(content: &Content, dpi: i32) -> Option<Layout> {
    let canvas = Canvas::new([1, 1])?;
    let scale = dpi * 100 / USUAL_DPI;
    let font = font(
        content.form.font,
        content.form.size.text_height() * scale / 100,
    );
    // SAFETY: the old font goes back before the new one is deleted.
    unsafe {
        let before = SelectObject(canvas.context, font);
        let layout = arrange(&content.form, &content.lines, scale, |text| {
            width(canvas.context, text)
        });
        SelectObject(canvas.context, before);
        DeleteObject(font);
        Some(layout)
    }
}

/// Draws the window and moves it to its place. `part` is how far it has faded in, up to 255.
fn paint(window: HWND, drawn: &Drawn, part: u8) -> Option<()> {
    let Drawn {
        content,
        layout,
        position,
    } = drawn;
    let mut canvas = Canvas::new(layout.size)?;
    let font = font(content.form.font, layout.text_height);
    // SAFETY: the old font goes back before the new one is deleted. The lengths leave out the
    // zero at the end.
    unsafe {
        let before = SelectObject(canvas.context, font);
        // White on black, so that the brightness says how much a letter covers.
        SetBkMode(canvas.context, TRANSPARENT as i32);
        SetTextColor(canvas.context, 0x00ff_ffff);
        SetTextAlign(canvas.context, TA_BASELINE);
        for run in &layout.runs {
            let text = wide(&run.text);
            TextOutW(
                canvas.context,
                run.x,
                layout.baseline(run),
                text.as_ptr(),
                text.len() as i32 - 1,
            );
        }
        SelectObject(canvas.context, before);
        DeleteObject(font);
    }
    let coverage: Vec<u8> = canvas.pixels().iter().skip(1).step_by(4).copied().collect();
    let picture = compose(&content.form, layout, &coverage);
    if picture.len() != canvas.pixels().len() {
        return None;
    }
    canvas.pixels().copy_from_slice(&picture);
    let (at, origin) = (
        POINT {
            x: position[0],
            y: position[1],
        },
        POINT::default(),
    );
    let size = SIZE {
        cx: layout.size[0],
        cy: layout.size[1],
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: part,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: all pointers are to live locals, and the picture has the size that `size` says.
    unsafe {
        UpdateLayeredWindow(
            window,
            null_mut(),
            &raw const at,
            &raw const size,
            canvas.context,
            &raw const origin,
            0,
            &raw const blend,
            ULW_ALPHA,
        );
    }
    Some(())
}
