// Smooth, draggable scrolling for the full-height sheets (What's New, Settings).
use crate::gfx::R;

#[derive(Default, Clone, Copy)]
pub struct MScroll {
    pub pos: f32,
    pub to: f32,
    pub max: f32,
    pub track: R,
    pub view: R,
    pub thumb_h: f32,
    pub drag: Option<(f32, f32)>,
}

impl MScroll {
    pub fn reset(&mut self) {
        *self = MScroll::default();
    }
    pub fn wheel(&mut self, delta: f32) {
        self.to = (self.to - delta / 120.0 * 96.0).clamp(0.0, self.max.max(0.0));
    }
    pub fn by(&mut self, d: f32) {
        self.to = (self.to + d).clamp(0.0, self.max.max(0.0));
    }
    pub fn home(&mut self) {
        self.to = 0.0;
    }
    pub fn end(&mut self) {
        self.to = self.max;
    }
    /// Advance the animation; true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        let d = self.to - self.pos;
        if d.abs() < 0.5 {
            self.pos = self.to;
            return false;
        }
        self.pos += d * (1.0 - (-dt / 0.06).exp());
        true
    }
    /// Record the content size after layout; keeps positions inside the new range.
    pub fn extent(&mut self, content_h: f32, view: R) {
        self.max = (content_h - view.h).max(0.0);
        self.to = self.to.clamp(0.0, self.max);
        self.pos = self.pos.clamp(0.0, self.max);
        self.view = view;
        self.track = R::new(view.r() - 14.0, view.y + 4.0, 14.0, view.h - 8.0);
        self.thumb_h = if content_h > 0.0 { (self.track.h * view.h / content_h).max(36.0).min(self.track.h) } else { self.track.h };
    }
    pub fn thumb(&self) -> R {
        let f = if self.max > 0.0 { self.pos / self.max } else { 0.0 };
        R::new(self.track.r() - 9.0, self.track.y + (self.track.h - self.thumb_h) * f, 5.0, self.thumb_h)
    }
    pub fn start_drag(&mut self, y: f32) {
        let t = self.thumb();
        if y < t.y || y > t.b() {
            // jump so the thumb centres on the click
            let f = ((y - self.track.y - self.thumb_h / 2.0) / (self.track.h - self.thumb_h).max(1.0)).clamp(0.0, 1.0);
            self.pos = f * self.max;
            self.to = self.pos;
        }
        self.drag = Some((y, self.pos));
    }
    pub fn drag_to(&mut self, y: f32) {
        if let Some((y0, p0)) = self.drag {
            let room = (self.track.h - self.thumb_h).max(1.0);
            self.pos = (p0 + (y - y0) / room * self.max).clamp(0.0, self.max);
            self.to = self.pos;
        }
    }
}
