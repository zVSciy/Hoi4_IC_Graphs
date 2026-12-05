//! Motion helpers.
//!
//! Two kinds of animation are used:
//! * entrance effects with gpui's `with_animation`, keyed so that they replay
//!   when the thing they introduce changes (a page, a status message, a toast);
//! * [`Tween`]s for values that glide to a new target (the sidebar marker, a
//!   chart's y-axis range, the line "draw-in"). A view holding a tween calls
//!   [`Tween::tick`] while rendering, which keeps frames coming until it settles.

use std::time::{Duration, Instant};

use gpui::Window;

pub const FAST: Duration = Duration::from_millis(160);
pub const MEDIUM: Duration = Duration::from_millis(280);
pub const SLOW: Duration = Duration::from_millis(700);

/// Decelerating curve: quick start, soft landing.
pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Overshoots slightly before settling; for small "pop" effects.
///
/// Its output leaves `0..=1`, which gpui's `Animation` easing rejects: apply it
/// inside the animator closure instead of passing it to `with_easing`.
pub fn ease_out_back(t: f32) -> f32 {
    const C1: f32 = 1.4;
    const C3: f32 = C1 + 1.0;
    1.0 + C3 * (t - 1.0).powi(3) + C1 * (t - 1.0).powi(2)
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Tween {
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            duration: Duration::ZERO,
        }
    }

    /// Glides from the current value to `to`.
    pub fn set(&mut self, to: f32, duration: Duration) {
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        self.from = self.value();
        self.to = to;
        self.start = Instant::now();
        self.duration = duration;
    }

    /// Restarts from `from` towards `to`, e.g. to replay a draw-in.
    pub fn replay(&mut self, from: f32, to: f32, duration: Duration) {
        self.from = from;
        self.to = to;
        self.start = Instant::now();
        self.duration = duration;
    }

    /// Jumps to `value` without animating.
    pub fn snap(&mut self, value: f32) {
        *self = Self::new(value);
    }

    fn progress(&self) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        (self.start.elapsed().as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
    }

    pub fn value(&self) -> f32 {
        self.from + (self.to - self.from) * ease_out_cubic(self.progress())
    }

    pub fn is_animating(&self) -> bool {
        self.progress() < 1.0
    }

    /// Current value; asks for another frame while still moving.
    pub fn tick(&self, window: &mut Window) -> f32 {
        if self.is_animating() {
            window.request_animation_frame();
        }
        self.value()
    }
}
