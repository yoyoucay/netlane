//! Keeps the size of the window usable. A minimized window has the size zero on Windows. The
//! toolkit saves that like any other size, and the next start would show a tiny window.

use eframe::{
    Storage,
    egui::{self, Vec2, ViewportBuilder, ViewportCommand, vec2},
};
use serde::Deserialize;

pub const NORMAL: Vec2 = vec2(1040.0, 700.0);
pub const SMALLEST: Vec2 = vec2(760.0, 520.0);
/// The largest choice under "Text size".
pub const LARGEST_TEXT: f32 = 1.3;
/// Where the toolkit saves the window.
const KEY: &str = "window";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Saved {
    inner_size_points: Option<Vec2>,
}

fn is_usable(size: Vec2) -> bool {
    // The size counts in units of the text. So the smallest window with large text has less of
    // them, and one that is minimized has none.
    size.x >= SMALLEST.x / 2.0 && size.y >= SMALLEST.y / 2.0
}

/// Makes room after the text has become larger.
pub fn make_room(ctx: &egui::Context) {
    // Players can also zoom with the keyboard, further than a screen has room for.
    if ctx.zoom_factor() > LARGEST_TEXT + 0.01 {
        return;
    }
    ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(SMALLEST));
    let now = ctx.content_rect().size();
    if now.x < SMALLEST.x || now.y < SMALLEST.y {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(now.max(SMALLEST)));
    }
}

/// Replaces a size from a version that still saved minimized windows.
pub fn repair(window: ViewportBuilder) -> ViewportBuilder {
    if window.inner_size.is_some_and(is_usable) {
        return window;
    }
    ViewportBuilder {
        // A minimized window is also far outside of the screen.
        position: None,
        ..window.with_inner_size(NORMAL)
    }
}

/// The window as it was last saved with a usable size.
#[derive(Default)]
pub struct Memory(Option<String>);

impl Memory {
    pub fn new(storage: Option<&dyn Storage>) -> Self {
        Self(storage.and_then(usable))
    }

    /// Call it after the toolkit has saved the window.
    pub fn save(&mut self, storage: &mut dyn Storage) {
        if let Some(window) = usable(storage) {
            self.0 = Some(window);
        } else if let Some(window) = &self.0 {
            storage.set_string(KEY, window.clone());
        }
    }
}

fn usable(storage: &dyn Storage) -> Option<String> {
    let saved: Saved = eframe::get_value(storage, KEY)?;
    saved.inner_size_points.filter(|size| is_usable(*size))?;
    storage.get_string(KEY)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Memo(Option<String>);

    impl Storage for Memo {
        fn get_string(&self, _: &str) -> Option<String> {
            self.0.clone()
        }
        fn set_string(&mut self, _: &str, value: String) {
            self.0 = Some(value);
        }
        fn remove_string(&mut self, _: &str) {
            self.0 = None;
        }
        fn flush(&mut self) {}
    }

    fn window(x: f32, y: f32) -> String {
        format!(
            "(inner_position_pixels:None,outer_position_pixels:Some((x:5.0,y:5.0)),fullscreen:false,maximized:false,inner_size_points:Some((x:{x:.1},y:{y:.1})))"
        )
    }

    #[test]
    fn a_minimized_window_keeps_its_last_size() {
        let mut storage = Memo(Some(window(900.0, 600.0)));
        let mut memory = Memory::new(Some(&storage));
        storage.0 = Some(window(0.0, 0.0));
        memory.save(&mut storage);
        assert_eq!(storage.0.as_deref(), Some(window(900.0, 600.0).as_str()));
        storage.0 = Some(window(1200.0, 800.0));
        memory.save(&mut storage);
        storage.0 = Some(window(0.0, 0.0));
        memory.save(&mut storage);
        assert_eq!(storage.0.unwrap(), window(1200.0, 800.0));
    }

    #[test]
    fn a_tiny_window_is_repaired() {
        let tiny = ViewportBuilder::default()
            .with_position([-32000.0, -32000.0])
            .with_inner_size([64.0, 64.0]);
        let repaired = repair(tiny);
        assert_eq!(repaired.inner_size, Some(NORMAL));
        assert_eq!(repaired.position, None);
        // The smallest window after the text was made very large.
        assert!(is_usable(SMALLEST / LARGEST_TEXT));
        let good = ViewportBuilder::default()
            .with_position([5.0, 5.0])
            .with_inner_size(SMALLEST);
        assert_eq!(repair(good.clone()), good);
    }
}
