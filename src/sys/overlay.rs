//! A small window above the game. It is an ordinary window of netlane: it lets every click
//! through, never takes the focus, and has no connection to the game.

use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread::{self, JoinHandle},
};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            ANTIALIASED_QUALITY, BeginPaint, BitBlt, CLIP_DEFAULT_PRECIS, ClientToScreen,
            CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateRoundRectRgn,
            CreateSolidBrush, DEFAULT_CHARSET, DeleteDC, DeleteObject, EndPaint, FW_SEMIBOLD,
            FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, HDC, HFONT, InvalidateRect,
            MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, OUT_DEFAULT_PRECIS,
            PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
            TRANSPARENT, TextOutW,
        },
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
                GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HTTRANSPARENT,
                HWND_TOPMOST, LWA_ALPHA, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
                SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
                SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, WM_CLOSE,
                WM_DESTROY, WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSW,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

use super::windows::{list_processes, wide};
use crate::overlay::{Content, Tone};

const CLASS: PCWSTR = w!("netlane-overlay");
/// Often enough to follow the game when the player switches windows.
const LOOK_EVERY_MS: u32 = 250;
/// Of 255. The game shines through a little.
const OPACITY: u8 = 215;
const USUAL_DPI: i32 = 96;

type Shared = Arc<Mutex<Option<Content>>>;

/// Dropping it closes the window.
pub struct Overlay {
    window: isize,
    content: Shared,
    thread: Option<JoinHandle<()>>,
}

impl Overlay {
    /// `None` if Windows allows no window.
    pub fn start() -> Option<Self> {
        let content = Shared::default();
        let (created, window) = mpsc::channel();
        let thread = thread::spawn({
            let content = Arc::clone(&content);
            move || run(content, &created)
        });
        Some(Self {
            window: window.recv().ok()?,
            content,
            thread: Some(thread),
        })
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
    /// The window in front at the last look, and whether it belongs to the game. Looking through
    /// all programs four times a second would be a waste.
    front: Option<(isize, Vec<String>, bool)>,
}

#[derive(Clone, PartialEq)]
struct Drawn {
    content: Content,
    layout: Layout,
    position: [i32; 2],
}

#[derive(Clone, Copy, PartialEq)]
struct Layout {
    text: i32,
    row: i32,
    padding: i32,
    size: [i32; 2],
}

thread_local! {
    /// Set by the thread that owns the window, before the window exists.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Never held while Windows is called, because that can call `handle` again.
fn with_state<T>(work: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with_borrow_mut(|state| state.as_mut().map(work))
}

fn run(content: Shared, created: &mpsc::Sender<isize>) {
    STATE.set(Some(State {
        content,
        drawn: None,
        front: None,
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
        SetLayeredWindowAttributes(window, 0, OPACITY, LWA_ALPHA);
        SetTimer(window, 1, LOOK_EVERY_MS, None);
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
        WM_TIMER => update(window),
        WM_PAINT => paint(window),
        // `paint` fills everything, so this would only flicker.
        WM_ERASEBKGND => return 1,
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
            let layout = measure(window, &content, dpi)?;
            let margin = layout.text;
            let position = content.corner.place(area, layout.size, margin);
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
    with_state(|state| state.drawn.clone_from(&now));
    // SAFETY: plain calls with a window of this thread. Windows owns the region afterwards.
    unsafe {
        let Some(now) = now else {
            ShowWindow(window, SW_HIDE);
            return;
        };
        let ([x, y], [width, height]) = (now.position, now.layout.size);
        if before.is_none_or(|before| before.layout.size != now.layout.size) {
            let round = now.layout.padding * 2;
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, round, round);
            SetWindowRgn(window, region, 0);
        }
        SetWindowPos(
            window,
            HWND_TOPMOST,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(window, null(), 0);
    }
}

/// Some games put themselves above everything when the player clicks into them.
fn stay_on_top(window: HWND) {
    const ONLY_THE_ORDER: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: plain call with a window of this thread.
    unsafe { SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, ONLY_THE_ORDER) };
}

/// The inside of the window in front as left, top, right and bottom, if it belongs to the game,
/// and how finely its screen shows things.
fn area_of_game(content: &Content) -> Option<([i32; 4], i32)> {
    // SAFETY: plain queries into live locals. A window that is gone meanwhile makes them fail,
    // which leaves an empty area.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() {
            return None;
        }
        let mut process = 0;
        GetWindowThreadProcessId(front, &raw mut process);
        let own = process == GetCurrentProcessId();
        if !(own && content.preview || !own && is_game(front, process, &content.programs)) {
            return None;
        }
        let monitor = MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST);
        let (mut dpi, mut same) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut same) != 0 {
            dpi = USUAL_DPI as u32;
        }
        let area = if own {
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(monitor, &raw mut info);
            info.rcWork
        } else {
            let mut inside = RECT::default();
            let mut corner = POINT::default();
            GetClientRect(front, &raw mut inside);
            ClientToScreen(front, &raw mut corner);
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

/// Goes by the name of the program in the list of all programs, which does not open it.
fn is_game(window: HWND, process: u32, programs: &[String]) -> bool {
    let window = window as isize;
    let known = with_state(|state| {
        state
            .front
            .as_ref()
            .filter(|(at, names, _)| *at == window && names == programs)
            .map(|(_, _, game)| *game)
    });
    if let Some(Some(game)) = known {
        return game;
    }
    let Ok(all) = list_processes() else {
        return false;
    };
    let game = all.iter().any(|(id, exe)| {
        *id == process && programs.iter().any(|game| game.eq_ignore_ascii_case(exe))
    });
    with_state(|state| state.front = Some((window, programs.to_vec(), game)));
    game
}

fn font(height: i32) -> HFONT {
    // SAFETY: plain call; a negative height asks for the height of the letters.
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            u32::from(OUT_DEFAULT_PRECIS),
            u32::from(CLIP_DEFAULT_PRECIS),
            u32::from(ANTIALIASED_QUALITY),
            0,
            w!("Segoe UI"),
        )
    }
}

fn width(screen: HDC, text: &str) -> i32 {
    let text = wide(text);
    let mut size = SIZE::default();
    // SAFETY: the length leaves out the zero at the end, and `size` is a live local.
    unsafe { GetTextExtentPoint32W(screen, text.as_ptr(), text.len() as i32 - 1, &raw mut size) };
    size.cx
}

fn measure(window: HWND, content: &Content, dpi: i32) -> Option<Layout> {
    let text = content.size.text_height() * dpi / USUAL_DPI;
    // SAFETY: what is taken here is given back here.
    let (labels, values) = unsafe {
        let screen = GetDC(window);
        if screen.is_null() {
            return None;
        }
        let font = font(text);
        let before = SelectObject(screen, font);
        let widest = |texts: &mut dyn Iterator<Item = &str>| {
            texts.map(|text| width(screen, text)).max().unwrap_or(0)
        };
        let labels = widest(&mut content.lines.iter().map(|line| line.label));
        let values = widest(&mut content.lines.iter().map(|line| line.value.as_str()));
        SelectObject(screen, before);
        DeleteObject(font);
        ReleaseDC(window, screen);
        (labels, values)
    };
    let (row, padding) = (text * 3 / 2, text * 2 / 3);
    // In steps, so that the window does not change its width with every digit.
    let step = text * 2;
    let inside = (labels + text + values + step - 1) / step * step;
    Some(Layout {
        text,
        row,
        padding,
        size: [
            inside + 2 * padding,
            row * i32::try_from(content.lines.len()).ok()? + 2 * padding,
        ],
    })
}

/// Windows wants blue first.
const fn color(red: u32, green: u32, blue: u32) -> u32 {
    red | green << 8 | blue << 16
}

fn paint(window: HWND) {
    // The colours of `theme.rs`.
    const BACKGROUND: u32 = color(0x12, 0x21, 0x2a);
    const MUTED: u32 = color(0xa3, 0xb7, 0xbf);
    let drawn = with_state(|state| state.drawn.clone()).flatten();
    // SAFETY: everything that is created here is deleted here, after the old object was put back.
    unsafe {
        let mut job = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &raw mut job);
        if let Some(Drawn {
            content, layout, ..
        }) = drawn
            && !screen.is_null()
        {
            let [full_width, full_height] = layout.size;
            let canvas = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, full_width, full_height);
            let old_bitmap = SelectObject(canvas, bitmap);
            let brush = CreateSolidBrush(BACKGROUND);
            let all = RECT {
                left: 0,
                top: 0,
                right: full_width,
                bottom: full_height,
            };
            FillRect(canvas, &raw const all, brush);
            DeleteObject(brush);
            let font = font(layout.text);
            let old_font = SelectObject(canvas, font);
            SetBkMode(canvas, TRANSPARENT as i32);
            let write = |text: &str, x: i32, y: i32, ink: u32| {
                let text = wide(text);
                SetTextColor(canvas, ink);
                TextOutW(canvas, x, y, text.as_ptr(), text.len() as i32 - 1);
            };
            let mut y = layout.padding;
            for line in &content.lines {
                write(line.label, layout.padding, y, MUTED);
                let x = full_width - layout.padding - width(canvas, &line.value);
                write(&line.value, x, y, ink(line.tone));
                y += layout.row;
            }
            BitBlt(screen, 0, 0, full_width, full_height, canvas, 0, 0, SRCCOPY);
            SelectObject(canvas, old_font);
            DeleteObject(font);
            SelectObject(canvas, old_bitmap);
            DeleteObject(bitmap);
            DeleteDC(canvas);
        }
        EndPaint(window, &raw const job);
    }
}

fn ink(tone: Tone) -> u32 {
    match tone {
        Tone::Plain => color(0xe6, 0xee, 0xf0),
        Tone::Good => color(0x5f, 0xc4, 0x8f),
        Tone::Slow => color(0xf0, 0xcf, 0x5a),
        Tone::Bad => color(0xff, 0x7a, 0x66),
    }
}
