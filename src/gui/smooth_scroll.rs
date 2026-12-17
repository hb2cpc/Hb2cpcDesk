//! Eases scroll-wheel steps. GPUI moves a scroll container by a whole step per wheel notch;
//! the view takes each jump back and glides to where it would have landed over the next frames.
//! GPUI still decides which container scrolls and by how much, so dialogs and menus above the
//! container keep their own wheel handling.

use std::time::Instant;

use ui_gpui::gpui_kit::*;

/// Seconds for the remaining distance to shrink by about two thirds.
const TIME_CONSTANT: f32 = 0.07;

#[derive(Default)]
pub(crate) struct SmoothScroll {
    shown: Option<f32>,
    target: f32,
    last: Option<Instant>,
}

impl SmoothScroll {
    /// Call at the start of the view's render; true while a glide needs another frame.
    pub(crate) fn step(&mut self, handle: &ScrollHandle) -> bool {
        let max = f32::from(handle.max_offset().y).max(0.);
        let clamp = |y: f32| y.clamp(-max, 0.);
        let offset = f32::from(handle.offset().y);
        let Some(shown) = self.shown else {
            self.sync(handle);
            return false;
        };
        let jumped = (offset - shown).abs() > 0.01;
        if !jumped && self.last.is_none() {
            return false;
        }
        if jumped {
            self.target = clamp(self.target + offset - shown);
        }
        let now = Instant::now();
        let dt = self
            .last
            .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32())
            .min(0.05);
        let mut y = shown + (self.target - shown) * (1. - (-dt / TIME_CONSTANT).exp());
        let done = (self.target - y).abs() < 0.5;
        if done {
            y = self.target;
        }
        let y = clamp(y);
        handle.set_offset(point(handle.offset().x, px(y)));
        self.shown = Some(y);
        self.last = (!done).then_some(now);
        !done
    }

    /// Adopt an offset the view set itself, so it is not mistaken for a wheel step.
    pub(crate) fn sync(&mut self, handle: &ScrollHandle) {
        let y = f32::from(handle.offset().y);
        self.shown = Some(y);
        self.target = y;
        self.last = None;
    }
}
