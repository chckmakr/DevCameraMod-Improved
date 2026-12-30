//! Name tags above players' heads on the desktop view.

use crate::app::App;
use crate::math::*;
use crate::theme::BAD;
use crate::ui::At;
use crate::world::*;

const PLATE: Color = Color::new(0.05, 0.05, 0.075, 1.0);
const PALE: Color = Color::new(0.95, 0.95, 0.97, 1.0);

impl App {
    /// Tags are hidden behind walls like the players are.
    pub fn paint_tags(&mut self) {
        if !self.s.nameTags || !self.w.is(flag::CAMERA) {
            return;
        }
        let eye = self.w.cam;
        let hidden = self.watched.filter(|_| self.first_person);
        let mut order: Vec<(f32, usize)> = Vec::new();
        for (i, p) in self.w.players.iter().enumerate() {
            let far = eye.distance(p.head);
            if !p.local && hidden != Some(p.handle) && far <= self.s.tagRange && (self.host.blocked)(&eye, &p.head) == 0 {
                order.push((far, i));
            }
        }
        // Farthest first, so closer tags sit on top.
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let u = self.w.screen[1] / 1080.0;
        self.draw.u = u;
        // Scale of a tag 1 m away whose letters are about a third of a head tall.
        let perspective = 0.13 * 1080.0 / (2.0 * (self.w.fov * 0.5).to_radians().tan()) / 25.0;
        for (far, i) in order {
            let p = self.w.players[i].clone();
            let (x, y, depth) = self.w.project(p.head + Vec3::UP * (self.s.tagHeight * p.scale));
            if depth <= self.w.near || !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                continue;
            }
            // Simple tags keep their size relative to the player; plates change less so they stay readable.
            let scale = if self.s.tagLayout == 0 { (perspective / depth).clamp(0.55, 2.4) } else { (1.15 - far * 0.03).clamp(0.6, 1.1) };
            let fade = clamp01((self.s.tagRange - far) / (self.s.tagRange * 0.15));
            let (platform, hz) = (App::platform_text(&p), self.hz_text(&p));
            let (x, y) = (x * self.w.screen[0] / u, y * self.w.screen[1] / u);
            self.tag(x, y, scale * self.s.tagSize, &App::display_name(&p), &platform, &hz, p.color, p.colored, fade);
        }
    }

    /// The picked font, or the leaderboard's if that one is missing.
    fn tag_font(&self) -> i32 {
        let font = self.s.tag_font() as i32 + 1;
        if self.w.fonts >> font & 1 != 0 { font } else { 1 }
    }

    /// One tag. `centre` is its middle and `bottom` its lowest edge.
    #[allow(clippy::too_many_arguments)]
    pub fn tag(&mut self, centre: f32, bottom: f32, k: f32, name: &str, platform: &str, hz: &str, color: Color, tagged: bool, fade: f32) {
        let info = match (self.s.tagPlatform, self.s.tagHz) {
            (true, true) => format!("{platform}   {hz}"),
            (true, false) => platform.into(),
            (false, true) => hz.into(),
            _ => String::new(),
        };
        let red = tagged && self.s.tagStatus;
        if self.s.tagLayout == 0 {
            let shown = if red { BAD } else { color.readable() };
            self.shadowed(centre, bottom - 30.0 * k, 30.0 * k, name, 25.0 * k, shown.alpha(fade));
            self.shadowed(centre, bottom - 45.0 * k, 18.0 * k, &info, 14.0 * k, PALE.alpha(0.8 * fade));
            return;
        }
        let font = self.tag_font();
        let (size, small, dot) = (25.0 * k, 16.0 * k, 11.0 * k);
        let name_w = self.measure(name, size, font);
        let info_w = if info.is_empty() { 0.0 } else { self.measure(&info, small, font) };
        let row = dot + 9.0 * k + name_w;
        let width = row.max(info_w) + 36.0 * k;
        let height = if info.is_empty() { 34.0 } else { 50.0 } * k;
        let (x, y, radius) = (centre - width / 2.0, bottom - height, 15.0 * k);
        let opacity = self.s.tagOpacity * fade;
        // Soft shadow, then the plate.
        for i in [3.0, 2.0, 1.0] {
            let spread = i * 1.5 * k;
            self.draw.fill(x - spread, y - spread + k, width + spread * 2.0, height + spread * 2.0, Color::BLACK.alpha(0.09 * opacity), radius + spread);
        }
        self.draw.fill(x, y, width, height, if red { PLATE.lerp(BAD, 0.22) } else { PLATE }.alpha(opacity), radius);
        let (row_x, name_y, name_h) = (centre - row / 2.0, y + if info.is_empty() { 2.0 } else { 3.0 } * k, 30.0 * k);
        self.draw.fill(row_x, name_y + (name_h - dot) / 2.0, dot, dot, color.alpha(fade), dot / 2.0);
        self.soft(row_x + dot + 9.0 * k - 10.0, name_y - 6.0, name_w + 20.0, name_h + 12.0, name, size, if red { BAD } else { PALE }.alpha(fade));
        self.soft(x, y + 27.0 * k, width, 22.0 * k, &info, small, PALE.alpha(0.65 * fade));
    }

    fn shadowed(&mut self, centre: f32, y: f32, h: f32, text: &str, size: f32, color: Color) {
        if text.is_empty() {
            return;
        }
        let font = self.tag_font();
        // Extra room around the text so its edges are never clipped.
        let width = self.measure(text, size, font) + 20.0;
        let drop = (size * 0.06).max(1.0);
        self.soft(centre - width / 2.0, y - 6.0 + drop, width, h + 12.0, text, size, Color::BLACK.alpha(0.7 * color.a));
        self.soft(centre - width / 2.0, y - 6.0, width, h + 12.0, text, size, color);
    }

    /// Text with a faint copy on each side, which rounds off its hard edges.
    #[allow(clippy::too_many_arguments)]
    fn soft(&mut self, x: f32, y: f32, w: f32, h: f32, text: &str, size: f32, color: Color) {
        let font = self.tag_font();
        let px = 1.0 / self.draw.u;
        for (dx, dy) in [(-px, 0.0), (px, 0.0), (0.0, -px), (0.0, px)] {
            self.draw.text(x + dx, y + dy, w, h, text, size, color.fade(0.2), font, At::Middle);
        }
        self.draw.text(x, y, w, h, text, size, color.fade(0.92), font, At::Middle);
    }
}
