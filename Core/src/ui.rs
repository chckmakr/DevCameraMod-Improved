//! The menu. It is laid out and handled here, and C# only draws the finished list of shapes and text.

use crate::app::{App, MODES, format_clock, reset_offset, TIMES};
use crate::math::*;
use crate::painter::{Job, MARGIN};
use crate::presence::{self, Presence, State};
use crate::referee::{Phase, Tone, format_time};
use crate::scenes::{BOTTOM, Kind, TOP, View, WIDTH};
use crate::settings::TAG_FONTS;
use crate::theme::{AUTO, BAD, CHOICES, GOOD, THEMES, WARN, for_day};
use crate::world::*;
use std::collections::HashMap;

pub const PAGES: [&str; 9] = ["Camera", "Casting", "Tags", "Gorilla", "Scores", "Referee", "Time", "Game", "Theme"];
const HEADER: f32 = 48.0;
const TABS: f32 = 38.0;
/// Space between the window's edge and the sheet, and between the sheet and the controls.
const EDGE: f32 = 14.0;
const INSET: f32 = 16.0;
const INNER: f32 = WIDTH - 2.0 * (EDGE + INSET);
const ROW: f32 = 32.0;
const LABEL: f32 = 176.0;

/// Sides of a text box that text can stick to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum At {
    Left,
    Middle,
    Right,
}

pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The list of things C# draws, in pixels.
pub struct Draw {
    pub items: Vec<Item>,
    pub text: Vec<u16>,
    /// Pixels per unit.
    pub u: f32,
    pub fade: f32,
    pub shift: f32,
}

impl Default for Draw {
    fn default() -> Self {
        Self { items: Vec::new(), text: Vec::new(), u: 1.0, fade: 1.0, shift: 0.0 }
    }
}

impl Draw {
    pub fn clear(&mut self) {
        self.items.clear();
        self.text.clear();
        self.fade = 1.0;
        self.shift = 0.0;
    }

    fn push(&mut self, kind: i32, [x, y, w, h]: [f32; 4], size: f32, color: Color) -> &mut Item {
        let u = self.u;
        self.items.push(Item {
            hash: 0,
            kind,
            style: 0,
            x: x * u,
            y: (y + self.shift) * u,
            w: w * u,
            h: h * u,
            size: size * u,
            color: color.fade(self.fade),
            text: 0,
            len: 0,
        });
        self.items.last_mut().expect("just pushed")
    }

    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, radius: f32) {
        if color.a * self.fade > 0.003 && w > 0.0 && h > 0.0 {
            self.push(item::FILL, [x, y, w, h], radius.min(w / 2.0).min(h / 2.0), color);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, w: f32, h: f32, text: &str, size: f32, color: Color, font: i32, at: At) {
        if text.is_empty() || color.a * self.fade < 0.003 {
            return;
        }
        let from = self.text.len();
        self.text.extend(text.encode_utf16());
        let len = (self.text.len() - from) as i32;
        let item = self.push(item::TEXT, [x, y, w, h], size, color);
        item.hash = hash(text);
        item.style = font | (at as i32) << 5;
        item.text = from as i32;
        item.len = len;
    }

    pub fn picture(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.push(item::PICTURE, [x, y, w, h], 0.0, Color::WHITE);
    }

    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.push(item::CLIP, [x, y, w, h], 0.0, Color::WHITE);
    }

    pub fn unclip(&mut self) {
        self.push(item::UNCLIP, [0.0; 4], 0.0, Color::WHITE);
    }
}

pub const BOLD: i32 = 16;

struct Focus {
    id: u64,
    since: f64,
}

pub struct Ui {
    pub open: bool,
    opened: f64,
    /// When the scene last appeared, for its entrance.
    shown: f64,
    season: Option<usize>,
    pub page: usize,
    pub x: f32,
    pub y: f32,
    height: f32,
    grab: Option<(f32, f32)>,
    gust: f32,
    focus: Option<Focus>,
    pub typed: String,
    repeat: f64,
    /// The slider being dragged.
    active: Option<u64>,
    anims: HashMap<u64, f32>,
    scroll: [f32; PAGES.len()],
    target: [f32; PAGES.len()],
    content: [f32; PAGES.len()],
    pub room: String,
    asked: f64,
    sure: Option<(u64, f64)>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            open: false,
            opened: 0.0,
            shown: 0.0,
            season: None,
            page: 0,
            x: 32.0,
            y: 32.0,
            height: 520.0,
            grab: None,
            gust: 0.0,
            focus: None,
            typed: String::new(),
            repeat: 0.0,
            active: None,
            anims: HashMap::new(),
            scroll: [0.0; PAGES.len()],
            target: [0.0; PAGES.len()],
            content: [0.0; PAGES.len()],
            room: String::new(),
            asked: 0.0,
            sure: None,
        }
    }
}

impl Ui {
    pub fn toggle(&mut self, now: f64) {
        self.open = !self.open;
        self.focus = None;
        self.grab = None;
        self.active = None;
        self.typed.clear();
        if self.open {
            self.opened = now;
            self.shown = now;
            self.season = None;
        }
    }

    pub fn typing(&self) -> bool {
        self.open && self.focus.is_some()
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn show_page(&mut self, page: usize) {
        self.page = page.min(PAGES.len() - 1);
        self.focus = None;
    }
}

/// The page being laid out: where the next row goes and what the pointer is doing.
struct Page<'a> {
    a: &'a mut App,
    x: f32,
    y: f32,
    w: f32,
    mouse: (f32, f32),
    /// The pointer is over the visible part of the page.
    over: bool,
    down: bool,
    first: bool,
}

impl App {
    /// How large the menu and notices are drawn.
    fn unit(&self) -> f32 {
        (self.w.screen[1] / 1080.0).clamp(0.8, 3.0)
    }

    pub fn measure(&mut self, text: &str, size: f32, font: i32) -> f32 {
        let pixels = (size * self.draw.u).max(1.0).round();
        let key = (hash(text), font, pixels as i32);
        if let Some(width) = self.widths.get(&key) {
            return width / self.draw.u;
        }
        if self.widths.len() > 3000 {
            self.widths.clear();
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let width = (self.host.measure)(wide.as_ptr(), wide.len() as i32, font, pixels);
        self.widths.insert(key, width);
        width / self.draw.u
    }

    /// Lays out everything on screen for this frame.
    pub fn paint(&mut self) {
        self.draw.clear();
        self.draw.u = self.unit();
        self.paint_tags();
        self.draw.u = self.unit();
        if self.ui.open {
            self.paint_menu();
        } else {
            self.ui.typed.clear();
        }
        self.draw.fade = 1.0;
        self.draw.shift = 0.0;
        self.paint_mic();
        self.paint_notices();
    }

    fn paint_menu(&mut self) {
        let (now, dt) = (self.w.real, self.w.real_dt.clamp(0.0, 0.1));
        let scenic = self.s.scenery;
        let theme = self.theme();
        let index = THEMES.iter().position(|t| std::ptr::eq(t, theme));
        if self.ui.season != index {
            self.ui.season = index;
            self.ui.shown = now;
        }
        let u = self.draw.u;
        let (screen_w, screen_h) = (self.w.screen[0] / u, self.w.screen[1] / u);
        let (top, bottom) = if scenic { (TOP, BOTTOM) } else { (4.0, EDGE) };

        // The window grows and shrinks to fit the page.
        let page = self.ui.page;
        let chrome = top + HEADER + TABS + 22.0 + bottom;
        let wanted = (chrome + self.ui.content[page].max(150.0)).clamp(300.0, (screen_h - self.ui.y - 8.0).max(300.0)).round();
        self.ui.height = if now - self.ui.opened < 0.02 || (self.ui.height - wanted).abs() < 0.6 { wanted } else { lerp(self.ui.height, wanted, rate_alpha(16.0, dt)) };
        let height = self.ui.height;

        let mouse = (self.w.mouse[0] / u, self.w.mouse[1] / u);
        let (pressed, held) = (self.w.pressed(Key::Mouse), self.w.held(Key::Mouse));
        self.drag(mouse, held, dt, screen_w, screen_h);
        let (x, y) = (self.ui.x, self.ui.y);
        let inside = |l: f32, t: f32, w: f32, h: f32| mouse.0 >= l && mouse.0 < l + w && mouse.1 >= t && mouse.1 < t + h;
        if !held {
            self.ui.active = None;
        }
        if pressed {
            self.ui.focus = None;
        }

        // Fades in and settles into place.
        let open = clamp01(((now - self.ui.opened) / 0.18) as f32);
        self.draw.fade = open;
        self.draw.shift = (1.0 - open).powi(2) * 14.0;

        let sheet = [EDGE, top + HEADER, WIDTH - EDGE * 2.0, height - top - HEADER - bottom];
        self.backdrop(scenic, sheet, mouse);

        // Header
        let title = theme.text;
        let cy = y + top;
        self.draw.text(x + EDGE + 8.0, cy, 200.0, HEADER, "DevImproved", 19.0, title, BOLD, At::Left);
        let title_w = self.measure("DevImproved", 19.0, BOLD);
        self.draw.text(x + EDGE + 18.0 + title_w, cy + 2.0, 60.0, HEADER, concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR")), 12.0, title.fade(0.6), 0, At::Left);
        let close = [x + WIDTH - EDGE - 32.0, cy + 10.0, 28.0, 28.0];
        let over_close = inside(close[0], close[1], close[2], close[3]);
        self.draw.text(close[0] - 90.0, cy, 82.0, HEADER, "F1 to close", 12.0, title.fade(0.6), 0, At::Right);
        self.draw.fill(close[0], close[1], close[2], close[3], theme.control.alpha(if over_close { 0.95 } else { 0.55 }), 6.0);
        self.draw.text(close[0], close[1], close[2], close[3], "×", 18.0, theme.text, 0, At::Middle);

        if pressed && over_close {
            self.ui.toggle(now);
            return self.tap();
        }
        if pressed && inside(x, y, WIDTH, height) && !inside(x + sheet[0], y + sheet[1], sheet[2], sheet[3]) {
            // Grab the window anywhere outside the sheet. The scenery reacts to it.
            self.ui.grab = Some((mouse.0 - x, mouse.1 - y));
            if scenic {
                self.burst(Kind::Season, mouse.0 - x, mouse.1 - y);
            }
        }

        // Tabs
        let tab_y = y + sheet[1] + 4.0;
        let tab_w = INNER / PAGES.len() as f32;
        let mut under = 0.0;
        for (i, name) in PAGES.into_iter().enumerate() {
            let tx = x + EDGE + INSET + i as f32 * tab_w;
            let over = inside(tx, tab_y, tab_w, TABS - 4.0);
            let on = i == self.ui.page;
            under = if on { tx } else { under };
            let color = if on { theme.highlight } else if over { theme.text } else { theme.muted };
            self.draw.text(tx, tab_y, tab_w, TABS - 6.0, name, 14.0, color, if on { BOLD } else { 0 }, At::Middle);
            if pressed && over && !on {
                self.ui.show_page(i);
                self.click();
            }
        }
        let line = tab_y + TABS - 5.0;
        self.draw.fill(x + EDGE + INSET, line, INNER, 1.0, theme.line, 0.0);
        let at = self.anim(hash("tab"), under - x, 18.0);
        self.draw.fill(x + at + 6.0, line - 1.0, tab_w - 12.0, 2.0, theme.highlight, 1.0);

        // Page
        let body = [x + sheet[0], line + 1.0, sheet[2], y + sheet[1] + sheet[3] - line - 1.0];
        let over = inside(body[0], body[1], body[2], body[3]);
        let page = self.ui.page;
        let room = (self.ui.content[page] + 18.0 - body[3]).max(0.0);
        if over && self.w.scroll != 0.0 {
            self.ui.target[page] -= self.w.scroll.clamp(-3.0, 3.0) * 64.0;
        }
        self.ui.target[page] = if height + 1.0 < wanted { 0.0 } else { self.ui.target[page].clamp(0.0, room) };
        self.ui.scroll[page] = lerp(self.ui.scroll[page], self.ui.target[page], rate_alpha(20.0, dt));
        self.draw.clip(body[0], body[1], body[2], body[3]);
        let start = body[1] + 10.0 - self.ui.scroll[page];
        let mut p = Page { x: x + EDGE + INSET, y: start, w: INNER, mouse, over, down: pressed && over, first: true, a: self };
        match page {
            0 => p.camera(),
            1 => p.casting(),
            2 => p.tags(),
            3 => p.gorilla(),
            4 => p.scores(),
            5 => p.referee(),
            6 => p.time(),
            7 => p.game(),
            _ => p.theme(),
        }
        let end = p.y;
        self.ui.content[page] = end - start;
        self.draw.unclip();
        if room > 1.0 && height + 1.0 >= wanted {
            let bar = (body[3] * body[3] / (body[3] + room)).max(30.0);
            let at = self.ui.scroll[page] / room * (body[3] - bar - 8.0);
            self.draw.fill(body[0] + body[2] - 7.0, body[1] + 4.0 + at, 4.0, bar, theme.muted.fade(0.5), 2.0);
        }
        self.ui.typed.clear();
        self.ui.anims.retain(|_, v| v.is_finite());
    }

    fn drag(&mut self, mouse: (f32, f32), held: bool, dt: f32, screen_w: f32, screen_h: f32) {
        let before = self.ui.x;
        match self.ui.grab {
            Some((dx, dy)) if held => (self.ui.x, self.ui.y) = (mouse.0 - dx, mouse.1 - dy),
            _ => self.ui.grab = None,
        }
        // Always leave the header reachable.
        self.ui.x = self.ui.x.clamp(8.0, (screen_w - WIDTH - 8.0).max(8.0));
        self.ui.y = self.ui.y.clamp(8.0, (screen_h - TOP - HEADER - 8.0).max(8.0));
        let speed = if dt > 1e-4 { ((self.ui.x - before) / dt).clamp(-1500.0, 1500.0) } else { 0.0 };
        self.ui.gust = lerp(self.ui.gust, speed * -0.02, rate_alpha(5.0, dt));
    }

    fn backdrop(&mut self, scenic: bool, glass: [f32; 4], mouse: (f32, f32)) {
        let theme = self.theme();
        let (x, y, height, u) = (self.ui.x, self.ui.y, self.ui.height, self.draw.u);
        self.painter.collect();
        let ready = scenic && self.painter.front.scale > 0.0;
        if ready {
            let front = &self.painter.front;
            // Stretched for the moment it takes to paint the window's new size.
            let w = front.w as f32 / front.scale;
            self.draw.picture(x - MARGIN, y - MARGIN, w, height + MARGIN * 2.0);
        } else {
            self.draw.fill(x - 1.0, y - 1.0, WIDTH + 2.0, height + 2.0, theme.line, 11.0);
            self.draw.fill(x, y, WIDTH, height, theme.panel, 10.0);
        }
        if !scenic || !self.painter.idle() || self.w.real - self.ui.asked < 0.024 {
            return;
        }
        self.ui.asked = self.w.real;
        let at = self.scene_time();
        self.bursts.retain(|b| (0.0..b.life()).contains(&(at - b.at)));
        let beat = (1.0 - (self.w.real - self.beat_at) * 2.0).clamp(0.0, 1.0) as f32;
        let view = View {
            season: theme.season,
            height,
            time: at,
            mouse: (mouse.0 - x, mouse.1 - y),
            gust: self.ui.gust,
            shown: (self.w.real - self.ui.shown).min(1000.0) as f32,
            beat: if self.refereeing { beat } else { 0.0 },
            bursts: self.bursts.clone(),
            glass,
        };
        self.painter.ask(Job { view, scale: u.min(1.5), border: theme.line });
    }

    fn anim(&mut self, id: u64, to: f32, rate: f32) -> f32 {
        let t = rate_alpha(rate, self.w.real_dt.clamp(0.0, 0.1));
        let value = self.ui.anims.entry(id).or_insert(to);
        *value = if (*value - to).abs() < 0.002 { to } else { lerp(*value, to, t) };
        *value
    }

    // ---- Small overlays

    fn paint_notices(&mut self) {
        let (screen_w, screen_h) = (self.w.screen[0] / self.draw.u, self.w.screen[1] / self.draw.u);
        let theme = self.theme();
        let list: Vec<_> = self.notices.iter().map(|n| (n.text.clone(), n.tone, n.since, n.until)).collect();
        let mut y = screen_h - 180.0;
        for (text, tone, since, until) in list.into_iter().rev() {
            let (age, left) = ((self.w.real - since) as f32, (until - self.w.real) as f32);
            let fade = clamp01(age * 6.0) * clamp01(left * 3.0);
            let big = matches!(tone, Tone::Win | Tone::Point | Tone::Go);
            let size = if big { 17.0 } else { 14.0 };
            let font = if big { BOLD } else { 0 };
            let width = self.measure(&text, size, font) + 54.0;
            let height = if big { 44.0 } else { 36.0 };
            let x = (screen_w - width) / 2.0;
            let up = (1.0 - clamp01(age * 6.0)) * 10.0;
            let color = self.tone_color(tone);
            self.draw.fill(x, y + up, width, height, theme.panel.alpha(0.94 * fade), 10.0);
            self.draw.fill(x + 14.0, y + up + height / 2.0 - 5.0, 10.0, 10.0, color.alpha(fade), 5.0);
            self.draw.text(x + 34.0, y + up, width - 34.0, height, &text, size, theme.text.alpha(fade), font, At::Left);
            y -= height + 8.0;
        }
    }

    fn paint_mic(&mut self) {
        if !self.s.micStatus || !self.w.is(flag::MIC_READY) {
            return;
        }
        let theme = self.theme();
        let (text, color) = if self.muted { ("MIC OFF", BAD) } else { ("MIC ON", GOOD) };
        let width = self.measure(text, 13.0, BOLD) + 40.0;
        let (x, y) = (self.w.screen[0] / self.draw.u - width - 16.0, self.w.screen[1] / self.draw.u - 46.0);
        self.draw.fill(x, y, width, 30.0, theme.panel.alpha(0.85), 8.0);
        self.draw.fill(x + 12.0, y + 11.0, 8.0, 8.0, color, 4.0);
        self.draw.text(x + 28.0, y, width, 30.0, text, 13.0, theme.text, BOLD, At::Left);
    }
}

fn text_on(color: Color) -> Color {
    if color.luma() > 0.55 { rgb(0x101014) } else { Color::WHITE }
}

impl Page<'_> {
    // ---- Widgets

    fn hit(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        self.over && self.a.ui.active.is_none() && self.mouse.0 >= x && self.mouse.0 < x + w && self.mouse.1 >= y && self.mouse.1 < y + h
    }

    fn id(&self, label: &str) -> u64 {
        hash(label) ^ (self.a.ui.page as u64 + 1).wrapping_mul(0x9E37_79B9)
    }

    fn put(&mut self, x: f32, y: f32, w: f32, h: f32, text: &str, size: f32, color: Color, font: i32, at: At) {
        self.a.draw.text(x, y, w, h, text, size, color, font, at);
    }

    fn heading(&mut self, text: &str) {
        let theme = self.a.theme();
        if !std::mem::take(&mut self.first) {
            self.y += 8.0;
            self.a.draw.fill(self.x, self.y, self.w, 1.0, theme.line, 0.0);
            self.y += 8.0;
        }
        self.put(self.x, self.y, self.w, 26.0, text, 15.0, theme.highlight, BOLD, At::Left);
        self.y += 28.0;
    }

    fn hint(&mut self, text: &str) {
        self.lines(text, 12.5, self.a.theme().muted);
    }

    /// Text broken into as many lines as it needs.
    fn lines(&mut self, text: &str, size: f32, color: Color) {
        let mut line = String::new();
        let mut done = Vec::new();
        for word in text.split(' ') {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && self.a.measure(&longer, size, 0) > self.w {
                done.push(std::mem::replace(&mut line, word.into()));
            } else {
                line = longer;
            }
        }
        done.push(line);
        for line in done {
            self.put(self.x, self.y, self.w, 20.0, &line, size, color, 0, At::Left);
            self.y += 20.0;
        }
        self.y += 2.0;
    }

    fn toggle(&mut self, label: &str, on: bool, key: &str) -> bool {
        let theme = self.a.theme();
        let over = self.hit(self.x, self.y, self.w, ROW);
        self.put(self.x, self.y, self.w - 50.0, ROW, label, 14.0, theme.text, 0, At::Left);
        if !key.is_empty() {
            self.put(self.x + self.w - 110.0, self.y, 62.0, ROW, key, 12.0, theme.muted, 0, At::Right);
        }
        let t = self.a.anim(self.id(label), f32::from(on), 18.0);
        let (px, py) = (self.x + self.w - 38.0, self.y + 6.0);
        let base = if over { theme.hover } else { theme.control };
        self.a.draw.fill(px, py, 38.0, 20.0, base.lerp(theme.accent, t), 10.0);
        self.a.draw.fill(px + 3.0 + 18.0 * t, py + 3.0, 14.0, 14.0, theme.muted.lerp(theme.on_accent, t), 7.0);
        self.y += ROW;
        let hit = self.down && over;
        if hit {
            self.a.click();
        }
        on != hit
    }

    fn slider(&mut self, label: &str, value: f32, min: f32, max: f32, decimals: usize, unit: &str) -> f32 {
        self.slide(label, value, min, max, 10f32.powi(-(decimals as i32)), |v| format!("{v:.decimals$}{unit}"))
    }

    fn slide(&mut self, label: &str, value: f32, min: f32, max: f32, step: f32, show: impl Fn(f32) -> String) -> f32 {
        let theme = self.a.theme();
        let id = self.id(label);
        let (left, width) = (self.x + LABEL, self.w - LABEL - 62.0);
        self.put(self.x, self.y, LABEL, ROW, label, 14.0, theme.text, 0, At::Left);
        let over = self.hit(left - 8.0, self.y, width + 16.0, ROW);
        if self.down && over {
            self.a.ui.active = Some(id);
        }
        let dragging = self.a.ui.active == Some(id);
        let mut value = value;
        if dragging {
            let raw = min + clamp01((self.mouse.0 - left) / width) * (max - min);
            value = ((raw / step).round() * step).clamp(min, max);
        }
        let t = clamp01((value - min) / (max - min));
        let cy = self.y + ROW / 2.0;
        self.a.draw.fill(left, cy - 2.0, width, 4.0, theme.control, 2.0);
        self.a.draw.fill(left, cy - 2.0, width * t, 4.0, theme.accent, 2.0);
        let size = 14.0 + 3.0 * self.a.anim(id, f32::from(over || dragging), 20.0);
        self.a.draw.fill(left + width * t - size / 2.0, cy - size / 2.0, size, size, if dragging { theme.highlight } else { theme.accent }, size / 2.0);
        self.put(self.x + self.w - 60.0, self.y, 60.0, ROW, &show(value), 13.0, theme.muted, 0, At::Right);
        self.y += ROW;
        value
    }

    fn button_at(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, on: bool, enabled: bool) -> bool {
        let theme = self.a.theme();
        let over = enabled && self.hit(x, y, w, h);
        let base = if !enabled { theme.control.fade(0.5) } else if on { theme.accent } else if over { theme.hover } else { theme.control };
        self.a.draw.fill(x, y, w, h, base, 6.0);
        let color = if !enabled { theme.disabled } else if on { theme.on_accent } else { theme.text };
        self.put(x, y, w, h, label, 13.0, color, if on { BOLD } else { 0 }, At::Middle);
        let hit = self.down && over;
        if hit {
            self.a.click();
        }
        hit
    }

    /// A row of equally wide buttons. Returns the one that was pressed.
    fn buttons(&mut self, labels: &[(&str, bool)]) -> Option<usize> {
        let gap = 8.0;
        let width = (self.w - gap * (labels.len() - 1) as f32) / labels.len() as f32;
        let mut hit = None;
        for (i, &(label, enabled)) in labels.iter().enumerate() {
            if self.button_at(self.x + i as f32 * (width + gap), self.y + 2.0, width, 30.0, label, false, enabled) {
                hit = Some(i);
            }
        }
        self.y += 38.0;
        hit
    }

    /// A button for something that can't be taken back: it asks once more before doing it.
    fn confirm(&mut self, x: f32, y: f32, w: f32, label: &str, enabled: bool) -> bool {
        let id = self.id(label);
        let now = self.a.w.real;
        let asking = self.a.ui.sure.is_some_and(|(sure, until)| sure == id && now < until);
        if !self.button_at(x, y, w, 30.0, if asking { "Sure?" } else { label }, asking, enabled) {
            return false;
        }
        self.a.ui.sure = if asking { None } else { Some((id, now + 3.0)) };
        asking
    }

    fn choice(&mut self, labels: &[&str], selected: Option<usize>, per_row: usize) -> Option<usize> {
        let gap = 6.0;
        let width = (self.w - gap * (per_row - 1) as f32) / per_row as f32;
        let mut hit = None;
        for (i, label) in labels.iter().enumerate() {
            let (col, row) = ((i % per_row) as f32, (i / per_row) as f32);
            let on = selected == Some(i);
            if self.button_at(self.x + col * (width + gap), self.y + 2.0 + row * 34.0, width, 28.0, label, on, true) && !on {
                hit = Some(i);
            }
        }
        self.y += labels.len().div_ceil(per_row) as f32 * 34.0 + 4.0;
        hit
    }

    /// A text field. Returns true when Enter is pressed in it.
    #[allow(clippy::too_many_arguments)]
    fn field(&mut self, name: &str, x: f32, y: f32, w: f32, text: &mut String, max: usize, code: bool, empty: &str) -> bool {
        let theme = self.a.theme();
        let id = self.id(name);
        let now = self.a.w.real;
        let over = self.hit(x, y, w, 30.0);
        if self.down && over {
            self.a.ui.focus = Some(Focus { id, since: now });
            self.a.click();
        }
        let since = self.a.ui.focus.as_ref().filter(|f| f.id == id).map(|f| f.since);
        let mut done = false;
        if since.is_some() {
            done = self.edit(text, max, code);
        }
        let on = since.is_some();
        self.a.draw.fill(x, y, w, 30.0, if on { theme.accent } else { theme.line }, 6.0);
        self.a.draw.fill(x + 1.0, y + 1.0, w - 2.0, 28.0, if over && !on { theme.hover } else { theme.control }, 5.0);
        if text.is_empty() && !on {
            self.put(x + 10.0, y, w - 20.0, 30.0, empty, 14.0, theme.disabled, 0, At::Left);
        } else {
            self.put(x + 10.0, y, w - 20.0, 30.0, text, 14.0, theme.text, 0, At::Left);
        }
        if since.is_some_and(|s| ((now - s) % 1.0) < 0.55) {
            let end = if text.is_empty() { 0.0 } else { self.a.measure(text, 14.0, 0) };
            self.a.draw.fill(x + 11.0 + end, y + 7.0, 1.5, 16.0, theme.highlight, 0.0);
        }
        done
    }

    fn edit(&mut self, text: &mut String, max: usize, code: bool) -> bool {
        let (now, ctrl) = (self.a.w.real, self.a.w.held(Key::LeftCtrl) || self.a.w.held(Key::RightCtrl));
        let mut typed = std::mem::take(&mut self.a.ui.typed);
        if ctrl {
            typed.clear();
            if self.a.w.pressed(Key::V) {
                typed = self.clipboard();
            }
        }
        let before = text.len();
        for c in typed.chars().filter(|c| !c.is_control()) {
            if text.chars().count() >= max {
                break;
            }
            if code { text.extend(c.to_uppercase().filter(|c| c.is_ascii_alphanumeric())) } else { text.push(c) }
        }
        let erase = if self.a.w.pressed(Key::Backspace) {
            self.a.ui.repeat = now + 0.4;
            true
        } else if self.a.w.held(Key::Backspace) && now >= self.a.ui.repeat {
            self.a.ui.repeat = now + 0.05;
            true
        } else {
            false
        };
        if erase {
            text.pop();
        }
        if text.len() != before {
            self.a.tap();
        }
        let enter = self.a.w.pressed(Key::Enter);
        if enter || self.a.w.pressed(Key::Escape) {
            self.a.ui.focus = None;
        }
        enter
    }

    fn clipboard(&self) -> String {
        let mut buffer = [0u16; 128];
        let len = (self.a.host.clipboard)(buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..len.clamp(0, 128) as usize]).trim().into()
    }

    // ---- Pages

    fn camera(&mut self) {
        self.heading("Mode");
        let names = ["Regular", "First Person", "Enhanced", "Spectator", "Player Focus"];
        let current = MODES.iter().position(|m| *m == self.a.mode);
        if let Some(mode) = self.choice(&names, current, 5) {
            self.a.set_mode(MODES[mode]);
        }
        let first = self.toggle("See through the watched player's eyes", self.a.first_person, "F2");
        if first != self.a.first_person {
            self.a.set_first_person(first);
        }
        self.hint("Left and Right Ctrl also switch modes. Number keys pick a player in Player Focus.");

        self.heading("Lens and smoothing");
        self.a.s.fov = self.slider("Field of view", self.a.s.fov, 30.0, 160.0, 0, "°");
        self.a.s.cameraLerp = self.slider("Position speed", self.a.s.cameraLerp, 0.02, 0.3, 3, "");
        self.a.s.quatLerp = self.slider("Rotation speed", self.a.s.quatLerp, 0.02, 0.3, 3, "");
        self.a.s.clipPlane = self.slider("Near clip", self.a.s.clipPlane, 0.01, 0.5, 2, "");
        self.hint("Lower speed is smoother, higher speed follows closer.");

        self.heading("Position");
        self.a.s.currentSpeed = self.slider("Move speed", self.a.s.currentSpeed, 0.0, 5.0, 1, "");
        self.a.s.tracker = self.toggle("Follow the head instead of the body", self.a.s.tracker, "");
        self.a.s.listener = self.toggle("Hear from the camera", self.a.s.listener, "");
        if let Some(mask) = self.choice(&["Show what the headset sees", "Show the desktop view"], Some(self.a.mask as usize), 2) {
            self.a.mask = mask as i32;
        }
        self.hint("WASD and Q/E move the camera, arrows turn it in Spectator, Shift is faster.");
        if self.buttons(&[("Reset camera position", true)]).is_some() {
            reset_offset(&mut self.a.s);
        }
    }

    fn casting(&mut self) {
        self.heading("Autopilot");
        let on = self.toggle("Pick players automatically", self.a.autopilot, "F6");
        if on != self.a.autopilot {
            self.a.set_autopilot(on);
        }
        let mode = self.a.s.autopilotMode;
        if let Some(mode) = self.choice(&["New tags", "Most taggers", "Everyone"], Some(mode as usize), 3) {
            self.a.set_autopilot_mode(mode);
        }
        self.hint(match mode {
            0 => "Cuts to players as they get tagged, then to the last runner in a scrim.",
            1 => "Follows the runner with the most taggers nearby, then the last runner in a scrim.",
            _ => "Rotates through every player.",
        });
        self.a.s.autoDwell = self.slider("Switch time", self.a.s.autoDwell, 0.5, 10.0, 1, "s");
        if mode == 1 {
            self.a.s.autoRadius = self.slider("Tagger distance", self.a.s.autoRadius, 1.0, 12.0, 1, "m");
        }

        self.heading("Microphone");
        if self.a.w.is(flag::MIC_ELSEWHERE) {
            self.hint("MicToggle.dll is installed too, so it handles the T key. Remove it to use this one.");
        } else if self.a.w.is(flag::MIC_READY) {
            let muted = self.toggle("Mute me in game", self.a.muted, "T");
            self.a.set_mic(muted);
            self.a.s.micStatus = self.toggle("Show mic status on screen", self.a.s.micStatus, "");
        } else {
            self.hint("Not available in this game version.");
        }
        self.hint("Mic toggle by sollie.");

        if !presence::APP_ID.is_empty() {
            self.heading("Discord");
            self.a.s.discordStatus = self.toggle("Show my status in Discord", self.a.s.discordStatus, "");
            let state = self.a.presence.as_ref().map_or(State::Off, Presence::state);
            self.hint(&match state {
                State::Off => "Friends don't see that you're casting.".into(),
                State::Waiting => "Shows up once the Discord app is open on this PC.".into(),
                State::Shown => format!("Showing \"{}\".", presence::TEXT),
                State::Refused => "Discord didn't accept the status.".into(),
            });
        }
        self.heading("Presets");
        for slot in 1..=3 {
            let saved = self.a.presets[slot - 1];
            let theme = self.a.theme();
            let name = format!("Preset {slot}{}", if saved { "" } else { " (empty)" });
            self.put(self.x, self.y, 200.0, ROW, &name, 14.0, if saved { theme.text } else { theme.muted }, 0, At::Left);
            let right = self.x + self.w;
            if self.button_at(right - 172.0, self.y + 2.0, 82.0, 28.0, "Load", false, saved) {
                self.a.load_preset(slot);
            }
            if self.button_at(right - 82.0, self.y + 2.0, 82.0, 28.0, "Save", false, true) {
                self.a.save_preset(slot);
            }
            self.y += 34.0;
        }
    }

    fn tags(&mut self) {
        self.heading("Name tags");
        self.a.s.nameTags = self.toggle("Show above players", self.a.s.nameTags, "F3");
        self.a.s.tagPlatform = self.toggle("Platform", self.a.s.tagPlatform, "");
        self.a.s.tagHz = self.toggle("Hz", self.a.s.tagHz, "");
        self.a.s.tagStatus = self.toggle("Red when tagged", self.a.s.tagStatus, "");

        self.heading("Look");
        if let Some(layout) = self.choice(&["Simple", "Plate"], Some(self.a.s.tagLayout as usize), 2) {
            self.a.s.tagLayout = layout as i32;
        }
        if let Some(font) = self.choice(&TAG_FONTS, Some(self.a.s.tag_font()), 3) {
            self.a.s.tagFontName = TAG_FONTS[font].into();
        }
        // The preview stands on a dark strip, like it would in the game.
        let size = self.a.s.tagSize;
        let height = 56.0 * size + 16.0;
        self.a.draw.fill(self.x, self.y, self.w, height, rgb(0x2B3A33), 8.0);
        let color = rgb(0x6FD0FF);
        self.a.tag(self.x + self.w / 2.0, self.y + height - 8.0, size, "GORILLA", "Steam", "90 Hz", color, false, 1.0);
        self.y += height + 6.0;
        self.a.s.tagSize = self.slider("Size", self.a.s.tagSize, 0.6, 1.6, 2, "x");
        if self.a.s.tagLayout == 1 {
            self.a.s.tagOpacity = self.slider("Background", self.a.s.tagOpacity, 0.0, 1.0, 2, "");
        }
        self.a.s.tagHeight = self.slider("Height above head", self.a.s.tagHeight, 0.1, 0.8, 2, "m");
        self.a.s.tagRange = self.slider("Range", self.a.s.tagRange, 5.0, 100.0, 0, "m");

        self.heading("Player check");
        if self.a.w.players.is_empty() {
            self.hint("Join a room to see each player's platform and Hz.");
            return;
        }
        let theme = self.a.theme();
        for player in self.a.w.players.clone() {
            self.a.draw.fill(self.x, self.y + 7.0, 12.0, 12.0, player.color, 3.0);
            self.put(self.x + 22.0, self.y, 210.0, 26.0, &App::display_name(&player), 14.0, theme.text, 0, At::Left);
            self.put(self.x + 250.0, self.y, 110.0, 26.0, &App::platform_text(&player), 14.0, theme.highlight, BOLD, At::Left);
            let hz = self.a.hz_text(&player);
            self.put(self.x + self.w - 100.0, self.y, 100.0, 26.0, &hz, 14.0, theme.text, 0, At::Right);
            self.y += 26.0;
        }
        self.hint("Hz is the frame rate each player's game reports.");
    }

    fn gorilla(&mut self) {
        self.heading("Move my gorilla");
        let on = self.toggle("WASD movement", self.a.flying, "F5");
        self.a.set_fly(on);
        let theme = self.a.theme();
        let (text, color) = if !self.a.w.is(flag::CAN_FLY) {
            ("Only works offline and in private rooms.", theme.ink(BAD))
        } else if self.a.flying {
            ("On: the keyboard moves your gorilla.", theme.ink(GOOD))
        } else {
            ("Off: the keyboard moves the camera.", theme.muted)
        };
        self.lines(text, 12.5, color);
        self.a.s.flySpeed = self.slider("Speed", self.a.s.flySpeed, 1.0, 8.0, 1, " m/s");

        self.heading("Controls");
        for (key, action) in [("W A S D", "Move, relative to the desktop view"), ("E / Q", "Up / down"), ("Left / Right", "Turn"), ("Shift", "Double speed")] {
            self.put(self.x, self.y, 110.0, 26.0, key, 13.0, theme.highlight, BOLD, At::Left);
            self.put(self.x + 120.0, self.y, self.w - 120.0, 26.0, action, 14.0, theme.text, 0, At::Left);
            self.y += 26.0;
        }
        self.y += 4.0;
        self.hint("Leave it on to hover in place, turn it off to drop. Use Regular or Enhanced mode to see your gorilla.");
    }

    fn team_row(&mut self, team: usize) {
        let theme = self.a.theme();
        let right = self.x + self.w;
        let mut name = if team == 0 { self.a.s.leftTeamName.clone() } else { self.a.s.rightTeamName.clone() };
        self.field(["left", "right"][team], self.x, self.y + 2.0, self.w - 210.0, &mut name, 7, false, ["Left team", "Right team"][team]);
        if team == 0 { self.a.s.leftTeamName = name } else { self.a.s.rightTeamName = name }
        self.put(right - 194.0, self.y, 56.0, 34.0, ["F / G", "H / J"][team], 12.0, theme.muted, 0, At::Middle);
        let score = self.a.referee.score[team];
        if self.button_at(right - 130.0, self.y + 2.0, 34.0, 30.0, "–", false, score > 0) {
            self.a.adjust_score(team, -1);
        }
        self.put(right - 94.0, self.y, 58.0, 34.0, &score.to_string(), 20.0, theme.highlight, BOLD, At::Middle);
        if self.button_at(right - 34.0, self.y + 2.0, 34.0, 30.0, "+", false, true) {
            self.a.adjust_score(team, 1);
        }
        self.y += 38.0;
    }

    fn scores(&mut self) {
        self.heading("Teams");
        self.team_row(0);
        self.team_row(1);
        match self.buttons(&[("Swap sides", true), ("Reset scores", true)]) {
            Some(0) => self.a.swap_sides(),
            Some(_) => self.a.referee.score = [0, 0],
            None => {}
        }

        self.heading("Timer");
        let theme = self.a.theme();
        let color = self.a.clock_color();
        self.put(self.x, self.y, 220.0, 36.0, &format_clock(self.a.clock), 26.0, color, BOLD, At::Left);
        let lap = if self.a.lap > 0.0 { format!("Lap {}", format_clock(self.a.lap)) } else { "Lap --".into() };
        self.put(self.x + 220.0, self.y, self.w - 220.0, 36.0, &lap, 14.0, theme.muted, 0, At::Right);
        self.y += 42.0;
        if self.a.refereeing {
            self.hint("The auto referee is running the timer.");
        } else {
            let start = if self.a.timing { "Pause (B)" } else { "Start (V)" };
            match self.buttons(&[(start, true), ("Reset (N)", true), ("Set lap (M)", true)]) {
                Some(0) => self.a.timing = !self.a.timing,
                Some(1) => self.a.reset_timer(),
                Some(_) => self.a.lap = self.a.clock,
                None => {}
            }
        }

        self.heading("Leaderboard");
        let show = self.toggle("Show leaderboard", self.a.board_wanted, "F4");
        if show != self.a.board_wanted {
            self.a.show_board(show);
        }
        self.hint("Appears in Player Focus mode. Score and timer keys only work while it shows.");
    }

    fn referee(&mut self) {
        let on = self.toggle("Auto referee", self.a.refereeing, "F8");
        if on != self.a.refereeing {
            self.a.set_referee(on);
        }
        self.first = false;
        if let Some(saved) = &self.a.saved_match {
            let text = format!("Unfinished match: {} {} - {} {}", saved.names[0], saved.score[0], saved.score[1], saved.names[1]);
            self.lines(&text, 13.0, self.a.theme().text);
            match self.buttons(&[("Resume it", true), ("Forget it", true)]) {
                Some(0) => {
                    self.a.resume_match();
                    self.a.set_referee(true);
                }
                Some(_) => self.a.saved_match = None,
                None => {}
            }
        }
        if !self.a.refereeing {
            self.hint("Starts rounds, times them, counts tags, spots odd ones and keeps the score. Set the teams, tag one team up and play.");
        } else {
            self.match_card();
        }
        self.teams_card();
        self.results_card();
        self.rules_card();
    }

    /// The state of the round at a glance.
    fn match_card(&mut self) {
        let theme = self.a.theme();
        let r = &self.a.referee;
        let (phase, clock) = (r.phase, r.clock);
        let names = [r.team_name(0), r.team_name(1)];
        let (score, tagging) = (r.score, r.tagging);
        let (status, warnings) = (r.status(), r.warnings());
        let beat = r.time_to_beat().filter(|_| r.first().is_some_and(|t| t.cleared()));
        let runners: Vec<bool> = r.members.iter().filter(|m| r.running() && m.team != tagging).map(|m| m.caught).collect();
        let (limit, head) = (r.rules.time_limit, r.rules.head_start.max(0.1));
        let (x, y, w) = (self.x, self.y + 4.0, self.w);
        self.a.draw.fill(x, y, w, 112.0, theme.control.alpha(0.6), 8.0);
        for team in 0..2 {
            let left = team == 0;
            let tx = if left { x + 14.0 } else { x + w - 164.0 };
            let at = if left { At::Left } else { At::Right };
            let on = phase != Phase::MatchOver && (r_running(phase) && tagging == team);
            self.put(tx, y + 6.0, 150.0, 24.0, &names[team], 15.0, if on { theme.ink(BAD) } else { theme.text }, BOLD, at);
            self.put(tx, y + 28.0, 150.0, 40.0, &score[team].to_string(), 30.0, theme.highlight, BOLD, at);
        }
        let color = self.a.clock_color();
        self.put(x + 150.0, y + 6.0, w - 300.0, 40.0, &format_clock(clock), 28.0, color, BOLD, At::Middle);
        if let Some(beat) = beat {
            self.put(x + 150.0, y + 44.0, w - 300.0, 20.0, &format!("{} to beat", format_time(beat)), 13.0, theme.muted, 0, At::Middle);
        }
        // Head start, then time used, with a mark at the time to beat.
        let (bar, by) = (w - 28.0, y + 74.0);
        self.a.draw.fill(x + 14.0, by, bar, 6.0, theme.line, 3.0);
        let (part, tone) = match phase {
            Phase::Countdown => (clamp01((-clock / head) as f32), theme.highlight),
            Phase::Live => (clamp01((clock / limit) as f32), theme.accent),
            _ => (0.0, theme.accent),
        };
        self.a.draw.fill(x + 14.0, by, bar * part, 6.0, tone, 3.0);
        if let Some(beat) = beat {
            self.a.draw.fill(x + 13.0 + bar * clamp01((beat / limit) as f32), by - 4.0, 2.0, 14.0, theme.ink(WARN), 1.0);
        }
        let mut dot = x + w - 14.0;
        for caught in runners.iter().rev() {
            dot -= 14.0;
            self.a.draw.fill(dot, y + 90.0, 10.0, 10.0, theme.ink(if *caught { BAD } else { GOOD }), 5.0);
        }
        let room = dot - x - 24.0;
        self.put(x + 14.0, y + 84.0, room, 22.0, &status, 13.0, theme.text, 0, At::Left);
        self.y = y + 120.0;
        for warning in warnings {
            self.lines(&warning, 12.5, theme.ink(WARN));
        }
        let running = r_running(phase);
        let over = phase == Phase::MatchOver;
        let undo = self.a.referee.can_undo();
        let main = if running { "Replay round (N)" } else { "Start now (V)" };
        match self.buttons(&[(main, !over), ("Undo last result", undo)]) {
            Some(0) if running => self.a.referee.replay(),
            Some(0) => self.a.force_round(),
            Some(_) => self.a.referee.undo(),
            None => {}
        }
    }

    fn teams_card(&mut self) {
        self.heading("Teams");
        let seen = self.a.seen();
        let running = self.a.referee.running();
        let theme = self.a.theme();
        let names = [0, 1].map(|t| self.a.referee.team_name(t));
        if seen.is_empty() {
            self.hint("Join a room to put players on teams.");
        }
        for player in &seen {
            let team = self.a.referee.team_of(&player.id);
            let dot = if player.tagged { theme.ink(BAD) } else { theme.ink(GOOD) };
            self.a.draw.fill(self.x, self.y + 11.0, 10.0, 10.0, dot, 5.0);
            self.put(self.x + 20.0, self.y, 210.0, ROW, &player.name, 14.0, theme.text, 0, At::Left);
            for side in 0..2 {
                let bx = self.x + self.w - 208.0 + side as f32 * 106.0;
                if self.button_at(bx, self.y + 2.0, 102.0, 28.0, &names[side], team == Some(side), !running) {
                    self.a.referee.assign(player, if team == Some(side) { None } else { Some(side) });
                }
            }
            self.y += 34.0;
        }
        // Players who left stay on their team until someone takes them off.
        let gone: Vec<_> = self.a.referee.members.iter().filter(|m| !seen.iter().any(|p| p.id == m.id)).map(|m| (m.id.clone(), m.name.clone(), m.team)).collect();
        for (id, name, team) in gone {
            self.put(self.x + 20.0, self.y, 260.0, ROW, &format!("{name} ({}, not here)", names[team]), 14.0, theme.muted, 0, At::Left);
            if self.button_at(self.x + self.w - 102.0, self.y + 2.0, 102.0, 28.0, "Remove", false, !running) {
                self.a.referee.members.retain(|m| m.id != id);
                self.a.referee.changes += 1;
            }
            self.y += 34.0;
        }
        if seen.is_empty() {
            return;
        }
        let split = !running && seen.iter().any(|p| p.tagged) && seen.iter().any(|p| !p.tagged);
        let labels = names.each_ref().map(|n| format!("Tagged are {n}"));
        match self.buttons(&[(&labels[0], split), (&labels[1], split), ("Clear teams", !running)]) {
            Some(2) => self.a.referee.clear_teams(),
            Some(team) => {
                // The caster usually isn't playing, so they only stay in if they are on a team already.
                let me = self.a.w.own.as_ref().map(|p| p.id.clone()).unwrap_or_default();
                let playing = me.is_empty() || self.a.referee.team_of(&me).is_some();
                let others: Vec<_> = seen.iter().filter(|p| playing || p.id != me).cloned().collect();
                if !self.a.referee.assign_by_tags(&others, team) {
                    self.a.notify("One team has to be tagged and the other not", Tone::Warn);
                }
            }
            None => {}
        }
        self.hint("Tag up one whole team to sort everyone with one click. You are left out unless you are on a team already.");
    }

    fn results_card(&mut self) {
        let r = &self.a.referee;
        if r.turns.is_empty() {
            return;
        }
        let (history, notes, stats) = (r.history(), r.notes(), r.stats());
        let (sets, open) = (r.set_count(), r.turns.len() % 2 == 1);
        let totals = r.rules.total_time.then(|| r.totals());
        let names = [r.team_name(0), r.team_name(1)];
        let running = r.running();
        let theme = self.a.theme();
        self.heading("Results");
        if let Some(totals) = totals {
            let text = format!("Total time: {} {}, {} {}", names[0], format_time(totals[0]), names[1], format_time(totals[1]));
            self.lines(&text, 14.0, theme.highlight);
        }
        for line in &history {
            self.lines(line, 13.0, theme.text);
        }
        if sets > 0 && !open {
            let labels = [format!("{} point", names[0]), "Draw".into(), format!("{} point", names[1])];
            self.hint("Change who got the last set:");
            if let Some(i) = self.buttons(&[(&labels[0], !running), (&labels[1], !running), (&labels[2], !running)]) {
                self.a.referee.overrule([0, -1, 1][i]);
            }
        }
        if !notes.is_empty() {
            self.lines("To check in the replay", 13.0, theme.ink(WARN));
            for note in notes.iter().take(8) {
                self.hint(note);
            }
        }
        if !stats.is_empty() {
            self.y += 4.0;
            for (i, (text, at)) in [("Player", At::Left), ("Tags", At::Right), ("Average survival", At::Right)].into_iter().enumerate() {
                let (cx, cw) = [(0.0, 200.0), (200.0, 90.0), (300.0, self.w - 300.0)][i];
                self.put(self.x + cx, self.y, cw, 22.0, text, 12.5, theme.muted, 0, at);
            }
            self.y += 22.0;
            for s in &stats {
                let average = if s.runs > 0 { format_time(s.survived / s.runs as f64) } else { "--".into() };
                self.put(self.x, self.y, 200.0, 24.0, &s.name, 14.0, theme.text, 0, At::Left);
                self.put(self.x + 200.0, self.y, 90.0, 24.0, &s.tags.to_string(), 14.0, theme.text, BOLD, At::Right);
                self.put(self.x + 300.0, self.y, self.w - 300.0, 24.0, &average, 14.0, theme.text, 0, At::Right);
                self.y += 24.0;
            }
        }
        self.y += 4.0;
        let half = (self.w - 8.0) / 2.0;
        if self.button_at(self.x, self.y + 2.0, half, 30.0, "Copy results", false, true) {
            let report = self.a.referee.report();
            self.a.ask(Do::Copy, 0, report);
            self.a.notify("Results copied", Tone::Info);
        }
        if self.confirm(self.x + half + 8.0, self.y + 2.0, half, "New match", true) {
            self.a.referee.new_match();
        }
        self.y += 38.0;
        self.hint("Finished matches are also saved in Documents > DevImproved Results.");
    }

    fn rules_card(&mut self) {
        self.heading("Rules");
        if let Some(format) = self.choice(&["Faster team gets a point", "Lowest total time wins"], Some(usize::from(self.a.s.refTotalTime)), 2) {
            self.a.s.refTotalTime = format == 1;
        }
        let sets = if self.a.s.refTotalTime { "Sets to play" } else { "First to" };
        self.a.s.refFirstTo = self.slider(sets, self.a.s.refFirstTo as f32, 1.0, 15.0, 0, "") as i32;
        self.a.s.refHeadStart = self.slider("Head start", self.a.s.refHeadStart as f32, 0.0, 30.0, 0, "s") as f64;
        let clock = |v: f32| format!("{}:{:02}", v as i32 / 60, v as i32 % 60);
        self.a.s.refTimeLimit = self.slide("Time limit", self.a.s.refTimeLimit as f32, 30.0, 600.0, 15.0, clock) as f64;
        self.a.s.refAutoStart = self.toggle("Start by itself when a team is tagged up", self.a.s.refAutoStart, "");
        self.a.s.refReplayOnLeave = self.toggle("Replay the round when someone leaves", self.a.s.refReplayOnLeave, "");
        self.hint("Turn that off to count runners who leave as caught.");
        let theme = self.a.theme();
        self.put(self.x, self.y, self.w, 26.0, "If a tagger moves during the head start", 14.0, theme.text, 0, At::Left);
        self.y += 28.0;
        if let Some(rule) = self.choice(&["Ignore", "Warn me", "Replay round"], Some(self.a.s.refFalseStart as usize), 3) {
            self.a.s.refFalseStart = rule as i32;
        }
    }

    fn time(&mut self) {
        self.heading("Time of day");
        self.a.s.timeOn = self.toggle("Change the time", self.a.s.timeOn, "F7");
        self.hint("Uses the game's own lighting and sky. Only you see it.");
        let hour = self.a.s.timeHour;
        let now = TIMES.iter().position(|(_, at)| self.a.s.timeOn && (hour % 24.0 - at).abs() < 0.05);
        if let Some(pick) = self.choice(&TIMES.map(|(name, _)| name), now, 3) {
            self.a.set_hour(TIMES[pick].1);
        }
        let hour = self.a.s.timeHour;
        let picked = self.slide("Time", hour, 0.0, 24.0, 0.25, clock);
        if picked != hour {
            self.a.set_hour(picked);
        }

        self.heading("Day and night");
        self.a.s.timePasses = self.toggle("Let time pass", self.a.s.timePasses, "");
        if self.a.s.timePasses {
            let show = |s: f32| format!("{}:{:02}", s as i32 / 60, s as i32 % 60);
            self.a.s.timePhase = self.slide("Length of a day", self.a.day_length(), 12.0, 360.0, 6.0, show) / 6.0;
        } else {
            self.hint("Off: it stays the time you picked.");
        }
    }

    fn game(&mut self) {
        self.heading("Frame rate");
        self.a.s.uncapFps = self.toggle("Uncap FPS", self.a.s.uncapFps, "");
        let fps = format!("Now {:.0} FPS", 1.0 / self.a.frame_time.max(0.0001));
        let theme = self.a.theme();
        self.lines(&fps, 14.0, theme.highlight);
        self.hint(if self.a.w.is(flag::HEADSET) {
            "Your headset and SteamVR set the limit in VR, so this only helps when you play without one."
        } else {
            "Removes the game's 144 FPS limit and V-Sync. Movement physics stay the same."
        });

        self.heading("Room");
        let theme = self.a.theme();
        if self.a.w.is(flag::IN_ROOM) {
            self.lines(&format!("Connected, {} players, {} ms ping", self.a.w.players.len(), self.a.w.ping), 14.0, theme.ink(GOOD));
            self.hint("The code stays hidden so it can't leak on stream.");
            if self.buttons(&[("Disconnect", true)]).is_some() {
                self.a.ask(Do::Leave, 0, "");
            }
        } else {
            let mut code = std::mem::take(&mut self.a.ui.room);
            let state = self.a.w.joining;
            let mut join = self.field("room", self.x, self.y + 2.0, self.w - 226.0, &mut code, 12, true, "Room code");
            let right = self.x + self.w;
            if self.button_at(right - 218.0, self.y + 2.0, 105.0, 30.0, "Paste", false, true) {
                code = self.clipboard().to_uppercase().chars().filter(char::is_ascii_alphanumeric).take(12).collect();
            }
            let label = ["Join", "Cancel", "Connecting…"][state.clamp(0, 2) as usize];
            if self.button_at(right - 105.0, self.y + 2.0, 105.0, 30.0, label, state == 0, state != 2) {
                if state == 1 { self.a.ask(Do::Leave, 0, "") } else { join = true }
            }
            if join && state == 0 {
                if code.is_empty() { self.a.notify("Enter a room code first", Tone::Warn) } else { self.a.ask(Do::Join, 0, code.clone()) }
            }
            self.a.ui.room = code;
            self.y += 40.0;
        }

        self.heading("Player smoothing");
        let before = self.a.rigs.settings.clone();
        let mut rig = before.clone();
        rig.rigLerpingEnabled = self.toggle("Smooth other players", rig.rigLerpingEnabled, "");
        rig.rigSmoothingEnabled = rig.rigLerpingEnabled;
        if rig.rigLerpingEnabled {
            rig.rigBodySmooth = self.slider("Follow speed", rig.rigBodySmooth, 0.1, 5.0, 2, "");
            rig.interpolationOn = self.toggle("Interpolation", rig.interpolationOn, "");
            if rig.interpolationOn {
                rig.rigInterpolation = self.slider("Interpolation amount", rig.rigInterpolation, 0.0, 1.0, 2, "");
            }
            rig.extrapolationOn = self.toggle("Extrapolation", rig.extrapolationOn, "");
            if rig.extrapolationOn {
                rig.extrapolation = self.slider("Extrapolation amount", rig.extrapolation, 0.0, 1.0, 2, "");
            }
            rig.exaggerationOn = self.toggle("Exaggeration", rig.exaggerationOn, "");
            if rig.exaggerationOn {
                rig.exaggeration = self.slider("Exaggeration amount", rig.exaggeration, 0.0, 1.0, 2, "");
            }
        }
        self.hint("Only changes what you see.");
        let dirty = hash("rig changed");
        if rig != before {
            self.a.rigs.settings = rig;
            self.a.ui.anims.insert(dirty, 1.0);
        }
        // Written once the slider is let go, not on every step of it.
        if self.a.ui.active.is_none() && self.a.ui.anims.remove(&dirty).is_some() {
            self.a.save_rig();
        }

        self.heading("Game updates");
        let theme = self.a.theme();
        let version = self.a.game_version.clone();
        if !self.a.lost.is_empty() {
            self.lines(&format!("Affected by a game update: {}", self.a.lost.join(", ")), 14.0, theme.ink(WARN));
            self.hint("The rest keeps working. BepInEx\\LogOutput.log says what changed.");
        } else if self.a.game_changes > 0 {
            self.lines(&format!("Adapted to Gorilla Tag {version}"), 14.0, theme.ink(GOOD));
        } else {
            self.lines(&format!("Matches Gorilla Tag {version}"), 14.0, theme.ink(GOOD));
        }    }

    fn theme(&mut self) {
        self.heading("Theme");
        let picked = self.a.s.themeIndex;
        let (gap, per_row) = (8.0, 5usize);
        let width = (self.w - gap * (per_row - 1) as f32) / per_row as f32;
        let top = self.y + 2.0;
        for (i, choice) in CHOICES.into_iter().enumerate() {
            let (x, y) = (self.x + (i % per_row) as f32 * (width + gap), top + (i / per_row) as f32 * 72.0);
            let shown = &THEMES[if choice == AUTO { for_day(self.a.w.day) } else { choice as usize }];
            let (on, over) = (picked == choice, self.hit(x, y, width, 64.0));
            let theme = self.a.theme();
            if on || over {
                self.a.draw.fill(x - 2.0, y - 2.0, width + 4.0, 68.0, if on { theme.highlight } else { theme.muted.fade(0.6) }, 10.0);
            }
            // A small window in the theme's own colours.
            self.a.draw.fill(x, y, width, 64.0, shown.sky[1], 8.0);
            self.a.draw.fill(x + 7.0, y + 7.0, width - 14.0, 26.0, shown.panel, 4.0);
            self.a.draw.fill(x + 13.0, y + 14.0, width * 0.36, 4.0, shown.highlight, 2.0);
            self.a.draw.fill(x + 13.0, y + 23.0, width * 0.26, 4.0, shown.muted, 2.0);
            self.a.draw.fill(x + width - 31.0, y + 15.0, 18.0, 10.0, shown.accent, 5.0);
            let name = if choice == AUTO { "Auto" } else { shown.name };
            self.put(x, y + 36.0, width, 24.0, name, 13.0, text_on(shown.sky[1]), if on { BOLD } else { 0 }, At::Middle);
            if self.down && over && !on {
                self.a.s.themeIndex = choice;
                self.a.click();
            }
        }
        self.y = top + CHOICES.len().div_ceil(per_row) as f32 * 72.0 + 2.0;
        let now = THEMES[for_day(self.a.w.day)].name;
        self.hint(&format!("Auto follows the calendar. Right now that is {now}."));
        self.a.s.scenery = self.toggle("Animated scenery", self.a.s.scenery, "");
        self.hint("Click the scenery to play with it, and drag it to move the window.");

        self.heading("Defaults");
        match self.buttons(&[("Save settings", true), ("Load settings", true)]) {
            Some(0) => self.a.save_settings(),
            Some(_) => self.a.load_settings(),
            None => {}
        }
        self.hint("Saved settings load when the game starts.");
    }
}

/// Like 6:15 PM.
fn clock(hour: f32) -> String {
    let minutes = (hour * 60.0).round() as i32 % 1440;
    let half = if minutes < 720 { "AM" } else { "PM" };
    format!("{}:{:02} {half}", (minutes / 60 + 11) % 12 + 1, minutes % 60)
}

fn r_running(phase: Phase) -> bool {
    matches!(phase, Phase::Countdown | Phase::Live)
}
