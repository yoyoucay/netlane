//! The window in which a program that netlane has started shows a phone.

use std::ptr::null_mut;

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::{
        GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, SMTO_ABORTIFHUNG, SW_RESTORE,
        SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SendMessageTimeoutW, SetForegroundWindow, SetWindowPos, ShowWindowAsync, WM_SETTEXT,
    },
};

use super::windows::{titled_windows, wide};

/// Whether `PictureWindow` can find anything.
pub const CAN_SEE_WINDOWS: bool = true;

/// The window of a program that netlane has started itself. Never use it for a game.
#[derive(Debug, PartialEq, Eq)]
pub struct PictureWindow(isize);

impl PictureWindow {
    pub fn find(process: u32) -> Option<Self> {
        let windows = titled_windows().ok()?;
        let window = windows.into_iter().find(|window| window.pid == process)?;
        Some(Self(window.handle as isize))
    }

    fn handle(&self) -> HWND {
        self.0 as HWND
    }

    /// Gives it a name, and makes it fit if it is larger than the screen.
    pub fn prepare(&self, title: &str) {
        const PATIENCE_MS: u32 = 500;
        let title = wide(title);
        let mut all = RECT::default();
        let mut screen = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: the title lives until the call returns, all others are live locals, and a window
        // that is gone only makes the calls fail.
        unsafe {
            SendMessageTimeoutW(
                self.handle(),
                WM_SETTEXT,
                0,
                title.as_ptr() as LPARAM,
                SMTO_ABORTIFHUNG,
                PATIENCE_MS,
                null_mut(),
            );
            let monitor = MonitorFromWindow(self.handle(), MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(self.handle(), &raw mut all) == 0
                || GetMonitorInfoW(monitor, &raw mut screen) == 0
            {
                return;
            }
        }
        let room = [
            screen.rcWork.left,
            screen.rcWork.top,
            screen.rcWork.right,
            screen.rcWork.bottom,
        ];
        let window = [all.left, all.top, all.right, all.bottom];
        if let Some([left, top, width, height]) = super::fit_into(window, room) {
            self.place(null_mut(), [left, top, width, height], SWP_NOZORDER);
        }
    }

    pub fn keep_on_top(&self, on: bool) {
        let order = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        self.place(order, [0; 4], SWP_NOMOVE | SWP_NOSIZE);
    }

    fn place(&self, order: HWND, [left, top, width, height]: [i32; 4], flags: u32) {
        let flags = flags | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        // SAFETY: plain call; a window that is gone only makes it fail.
        unsafe { SetWindowPos(self.handle(), order, left, top, width, height, flags) };
    }

    pub fn bring_to_front(&self) {
        // SAFETY: plain calls; a window that is gone only makes them fail.
        unsafe {
            if IsIconic(self.handle()) != 0 {
                ShowWindowAsync(self.handle(), SW_RESTORE);
            }
            SetForegroundWindow(self.handle());
        }
    }
}
