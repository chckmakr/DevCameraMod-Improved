//! The living scenes around the menu: a sky, land that shifts with the mouse, weather that drifts around the
//! pointer, a garland on top, and small bursts when something happens in the match.

use crate::art;
use crate::math::*;
use crate::raster::{Glass, Pictures, Scene};
use crate::theme::{BAD, GOOD, Season, THEMES};
use std::f32::consts::PI;

pub const WIDTH: f32 = 560.0;
/// Room kept free for the garland and for the scene at the bottom.
pub const TOP: f32 = 24.0;
pub const BOTTOM: f32 = 122.0;

/// Extra land on both sides, shown when it shifts.
const SPARE: f32 = 14.0;
const FESTIVE: [u32; 4] = [0xFF4D4D, 0xFFCD54, 0x58D674, 0x5CAAFF];
const SPOOKY: [u32; 3] = [0xFF8A28, 0xA860FF, 0x82E054];
const BLOSSOMS: [u32; 3] = [0xF49ABA, 0xFFCD6E, 0xBA9CEC];
const PENNANTS: [u32; 4] = [0xFF705C, 0xFFCE54, 0x5ED6C4, 0xFAFAF4];
const LEAVES: [u32; 4] = [0xE2702A, 0xC43E2A, 0xF0B03E, 0xA66030];
const WHITE: Color = Color::WHITE;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Whatever falls in this season, thrown by a click.
    Season,
    Tag,
    Point,
    Win,
}

#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub at: f32,
}

impl Burst {
    pub fn life(&self) -> f32 {
        match self.kind {
            Kind::Season => 1.8,
            Kind::Tag => 1.0,
            Kind::Point => 2.6,
            Kind::Win => 5.0,
        }
    }
}

/// Everything a frame of the scene depends on.
#[derive(Clone, Debug)]
pub struct View {
    pub season: Season,
    pub height: f32,
    pub time: f32,
    /// The pointer, from the window's corner.
    pub mouse: (f32, f32),
    /// Sideways speed of the window, smoothed. Loose things lag behind it.
    pub gust: f32,
    /// Seconds since the menu opened or the theme changed.
    pub shown: f32,
    /// 1 at each beat of the countdown, falling to 0.
    pub beat: f32,
    pub bursts: Vec<Burst>,
    /// Left, top, width and height of the sheet with the controls.
    pub glass: [f32; 4],
}

impl View {
    pub fn sheet(&self) -> Glass {
        let theme = THEMES.iter().find(|t| t.season == self.season).unwrap_or(&THEMES[0]);
        let [x, y, w, h] = self.glass;
        Glass { x, y, w, h, radius: 12.0, color: theme.panel.alpha(if theme.light() { 0.84 } else { 0.8 }), edge: WHITE.alpha(0.35) }
    }
}

/// Paints one frame. `front` goes over the controls' sheet and may stick out of the window.
pub fn paint(pictures: &mut Pictures, view: &View, back: &mut Scene, front: &mut Scene) {
    let theme = THEMES.iter().find(|t| t.season == view.season).unwrap_or(&THEMES[0]);
    let look = (view.mouse.0 / WIDTH * 2.0 - 1.0).clamp(-1.0, 1.0);
    back.sky(theme.sky);
    let mut s = Stage { p: pictures, v: view, b: back, floor: view.height, t: view.time, look };
    match view.season {
        Season::Forest => s.forest(),
        Season::Winter => s.winter(),
        Season::Christmas => s.christmas(),
        Season::Halloween => s.halloween(),
        Season::Spring => s.meadow(false),
        Season::Easter => s.meadow(true),
        Season::Summer => s.summer(),
        Season::Cosmic => s.cosmic(),
        Season::Autumn => s.autumn(),
    }
    let mut s = Stage { p: s.p, v: view, b: front, floor: view.height, t: view.time, look };
    s.trim();
    s.bursts();
}

struct Stage<'a> {
    p: &'a mut Pictures,
    v: &'a View,
    b: &'a mut Scene,
    floor: f32,
    t: f32,
    look: f32,
}

fn pick(colors: &[u32], i: usize) -> Color {
    rgb(colors[i % colors.len()])
}

/// A row of fir tops, as a skyline.
fn firs(x: f32, spacing: f32, low: f32, high: f32, seed: i32) -> f32 {
    let near = (x / spacing) as i32;
    (near - 1..=near + 1)
        .map(|i| {
            let height = low + random(i, seed) * (high - low);
            let centre = (i as f32 + 0.25 + random(i, seed + 1) * 0.5) * spacing;
            let side = (x - centre).abs() / (height * 0.27);
            if side < 1.0 { height * (1.0 - (side * 4.0).floor() / 4.0 * 0.6 - side * 0.4) } else { 0.0 }
        })
        .fold(0.0, f32::max)
}

fn ridge(x: f32) -> f32 {
    let a = ((x / 170.0 + 0.15) % 1.0 * 2.0 - 1.0).abs();
    let b = ((x / 97.0 + 0.6) % 1.0 * 2.0 - 1.0).abs();
    62.0 * a + 34.0 * b
}

impl Stage<'_> {
    // ---- Building blocks

    fn wave(&self, speed: f32, offset: f32) -> f32 {
        (self.t * speed + offset).sin()
    }

    /// Where something closer or further away moves to as the pointer crosses the window.
    fn shift(&self, depth: f32) -> f32 {
        -self.look * depth
    }

    /// Land grows out of the ground when the scene appears.
    fn rise(&self, order: f32) -> f32 {
        let t = clamp01((self.v.shown - order * 0.07) / 0.55);
        (1.0 - t).powi(3) * 46.0
    }

    fn land(&mut self, name: &'static str, height: f32, depth: f32, top: impl Fn(f32) -> f32, shade: impl Fn(f32, f32, f32) -> Color) {
        let picture = self.p.land(name, WIDTH + SPARE * 2.0, height, top, shade);
        let y = self.floor - height + self.rise(depth);
        self.b.strip(&picture, 0.0, y, WIDTH, height, SPARE - self.shift(depth), WHITE);
    }

    fn ground(&mut self, name: &'static str, height: f32, top: impl Fn(f32) -> f32, shade: impl Fn(f32, f32, f32) -> Color) {
        let picture = self.p.land(name, WIDTH, height, top, shade);
        let y = self.floor - height;
        self.b.still(&picture, 0.0, y, WHITE);
    }

    /// Things drifting down (or up). They make way for the pointer and are carried by the wind.
    fn falling(&mut self, count: i32, speed: f32, sway: f32, mut draw: impl FnMut(&mut Self, f32, f32, i32, f32)) {
        let height = self.floor;
        let span = height + 40.0;
        for i in 0..count {
            let fall = speed * (0.6 + random(i, 1) * 0.8);
            let y = (random(i, 2) * span + self.t * fall).rem_euclid(span);
            let near = 1.0 + (i % 4) as f32 * 0.6;
            let x = random(i, 3) * (WIDTH + 40.0) - 20.0 + self.wave(0.4 + random(i, 4) * 0.5, i as f32) * sway + self.shift(2.0 * near) - self.v.gust * near;
            let (x, y) = self.avoid(x, y);
            let fade = clamp01(y / 40.0) * clamp01((height - 14.0 - y) / 30.0) * clamp01(self.v.shown * 1.5);
            if fade > 0.0 {
                draw(self, x, y, i, fade);
            }
        }
    }

    fn avoid(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.v.mouse.0, y - self.v.mouse.1);
        let far = dx.hypot(dy);
        if far >= 70.0 || far < 0.1 {
            return (x, y);
        }
        let push = (1.0 - far / 70.0).powi(2) * 38.0 / far;
        (x + dx * push, y + dy * push)
    }

    fn stars(&mut self, count: i32, depth: f32) {
        for i in 0..count {
            let twinkle = 0.35 + 0.5 * self.wave(0.5 + random(i, 32), i as f32 * 2.0).abs();
            let x = random(i, 33) * WIDTH + self.shift(depth * (0.5 + random(i, 35)));
            let y = 14.0 + random(i, 34) * (self.floor - 90.0);
            self.b.spark(x, y, 1.4 + random(i, 31) * 1.8, WHITE.alpha(twinkle));
        }
        // One falls every now and then.
        let round = (self.t / 9.0).floor();
        let age = self.t - round * 9.0 - 2.0;
        if (0.0..0.9).contains(&age) {
            let n = round as i32;
            let (x, y) = (60.0 + random(n, 36) * 300.0 + age * 260.0, 20.0 + random(n, 37) * 60.0 + age * 90.0);
            let glow = (age / 0.9 * PI).sin();
            self.b.beam(x, y, 199.0, 90.0, 2.2, WHITE.alpha(0.9 * glow));
            self.b.light(x, y, 12.0, WHITE.alpha(0.9 * glow));
        }
    }

    fn mist(&mut self, color: u32, strength: f32, height: f32) {
        for i in 0..5 {
            let n = i as f32;
            let span = WIDTH + 340.0;
            let x = (n * span / 5.0 + self.t * (7.0 + n * 2.0)) % span - 170.0;
            let y = self.floor - height + self.wave(0.5, n * 1.7) * 5.0;
            self.b.haze(x, y, 340.0, 54.0, rgb(color).alpha(strength));
        }
    }

    fn clouds(&mut self, color: Color, strength: f32) {
        let cloud = art::cloud(self.p);
        for i in 0..5 {
            let n = i as f32;
            let size = 0.8 + random(i, 61) * 0.6;
            let span = WIDTH + 200.0;
            let x = (random(i, 62) * span + self.t * (4.0 + n * 1.5)) % span - 100.0 - self.v.gust * 0.5;
            let y = 44.0 + n * (self.floor - 150.0) / 4.0;
            self.b.sprite(&cloud, x, y, 100.0 * size, 38.0 * size, color.alpha(strength), 0.0);
        }
    }

    // ---- The top edge, in front of everything

    fn hang(&self, index: i32, count: i32) -> (f32, f32) {
        let x = WIDTH * (index as f32 + 0.5) / count as f32;
        (x, art::cord_height(x, WIDTH))
    }

    /// Loose things swing in the wind, and wildly at first when the menu opens.
    fn swing(&self, speed: f32, i: i32, by: f32) -> f32 {
        let settle = (-self.v.shown * 1.6).exp() * 26.0;
        self.wave(speed, i as f32 * 0.7) * by + (self.v.shown * 9.0 + i as f32 * 0.4).sin() * settle + self.v.gust * 1.3
    }

    fn cord(&mut self, color: u32) {
        let cord = art::cord(self.p, WIDTH);
        self.b.still(&cord, 0.0, 0.0, rgb(color));
    }

    fn trim(&mut self) {
        let [gx, gy, gw, _] = self.v.glass;
        match self.v.season {
            Season::Christmas | Season::Winter => {
                if self.v.season == Season::Christmas {
                    self.lights(&FESTIVE, 0x0A120E);
                } else {
                    let ice = art::icicles(self.p, WIDTH);
                    self.b.still(&ice, 0.0, 2.0, WHITE.alpha(0.9));
                    let frost = art::frost_corner(self.p);
                    let grow = clamp01(self.v.shown / 1.6).powf(0.5);
                    self.b.turned(&frost, 0.0, 0.0, 120.0, 120.0, WHITE.alpha(0.5 * grow), 60.0, 60.0, 0.0);
                    self.b.turned(&frost, WIDTH, 0.0, -120.0, 120.0, WHITE.alpha(0.5 * grow), WIDTH - 60.0, 60.0, 0.0);
                }
                let cap = art::snow_cap(self.p, WIDTH + 8.0);
                self.b.still(&cap, -4.0, -9.0, WHITE);
                let shelf = art::snow_shelf(self.p, gw + 4.0);
                self.b.still(&shelf, gx - 2.0, gy - 9.0, WHITE);
            }
            Season::Spring => {
                self.cord(0x7EAA60);
                let leaf = art::leaf(self.p);
                for i in 0..28 {
                    let ((x, y), sway) = (self.hang(i, 28), self.swing(1.2, i, 10.0));
                    if i % 2 == 0 {
                        self.bloom(x, y + 2.0, 15.0, i as usize / 2, sway);
                    } else {
                        self.b.turned(&leaf, x - 6.0, y - 11.0, 12.0, 12.0, rgb(0x86B264), x, y, 180.0 + sway);
                    }
                }
            }
            Season::Easter => {
                self.cord(0x9C86C8);
                for i in 0..20 {
                    let ((x, y), sway) = (self.hang(i, 20), self.swing(1.2, i, 10.0));
                    if i % 2 == 0 {
                        let egg = art::egg(self.p, i as usize / 2 % 3);
                        self.b.turned(&egg, x - 6.0, y, 12.0, 15.0, WHITE, x, y, sway);
                    } else {
                        self.bloom(x, y + 2.0, 11.0, i as usize / 2, 0.0);
                    }
                }
            }
            Season::Summer => {
                self.cord(0xDEECEE);
                let pennant = art::pennant(self.p);
                for i in 0..28 {
                    let ((x, y), sway) = (self.hang(i, 28), self.swing(1.6, i, 9.0));
                    self.b.turned(&pennant, x - 8.0, y - 1.0, 16.0, 16.0, pick(&PENNANTS, i as usize), x, y, sway);
                }
            }
            Season::Autumn | Season::Forest => {
                let autumn = self.v.season == Season::Autumn;
                self.cord(if autumn { 0x785236 } else { 0x5A4A7C });
                let leaf = art::leaf(self.p);
                for i in 0..28 {
                    let ((x, y), sway) = (self.hang(i, 28), self.swing(1.1, i, 16.0));
                    let size = 15.0 + (i % 3) as f32 * 2.0;
                    let color = if autumn { pick(&LEAVES, i as usize) } else { pick(&[0x7E62C8, 0x5B8F7C, 0x9A7BE8], i as usize) };
                    self.b.turned(&leaf, x - size / 2.0, y - size + 1.0, size, size, color, x, y, 180.0 + sway);
                }
            }
            Season::Halloween => {
                let web = art::web(self.p);
                self.b.still(&web, WIDTH - 74.0, 2.0, WHITE.alpha(0.24));
                self.lights(&SPOOKY, 0x08050C);
            }
            Season::Cosmic => {
                for i in 0..36 {
                    let (x, _) = self.hang(i, 36);
                    let on = 0.3 + 0.7 * self.wave(1.8, i as f32 * 0.55).max(0.0).max(self.v.beat);
                    let color = rgb(0x5B86FF).lerp(rgb(0xE07BFF), i as f32 / 35.0);
                    self.b.light(x, 1.5, 22.0, color.alpha(0.7 * on));
                    self.b.dot(x, 1.5, 3.0, color.lerp(WHITE, 0.6 * on));
                }
            }
        }
    }

    fn lights(&mut self, colors: &[u32], cord: u32) {
        self.cord(cord);
        let (socket, bulb) = (art::socket(self.p), art::bulb(self.p));
        for i in 0..28 {
            let ((x, y), swing) = (self.hang(i, 28), self.swing(0.9, i, 7.0));
            let color = pick(colors, i as usize);
            // Each colour fades in turn. All of them flash with the countdown.
            let on = (0.5 + 0.5 * self.wave(2.2, i as f32 * 1.7)).max(self.v.beat);
            self.b.light(x, y + 8.0, 46.0, color.alpha(0.12 + 0.3 * on));
            self.b.turned(&socket, x - 7.0, y - 2.0, 14.0, 14.0, rgb(0x222E28), x, y, swing);
            let lit = color.lerp(Color::BLACK, 0.45).lerp(color.lerp(WHITE, 0.3), on);
            self.b.turned(&bulb, x - 7.0, y - 1.0, 14.0, 14.0, lit, x, y, swing);
            self.b.dot(x - 1.6, y + 6.0, 2.4, WHITE.alpha(0.3 + 0.5 * on));
        }
    }

    fn bloom(&mut self, x: f32, y: f32, size: f32, kind: usize, angle: f32) {
        let flower = art::flower(self.p);
        self.b.sprite(&flower, x, y, size, size, pick(&BLOSSOMS, kind), angle);
        self.b.dot(x, y, size * 0.3, rgb(if kind % 3 == 1 { 0xC47628 } else { 0xFFE278 }));
    }

    // ---- Things that happen

    fn bursts(&mut self) {
        for (n, burst) in self.v.bursts.iter().enumerate() {
            let age = self.t - burst.at;
            if !(0.0..burst.life()).contains(&age) {
                continue;
            }
            let left = 1.0 - age / burst.life();
            let salt = 200 + n as i32 + (burst.at * 7.0) as i32 % 50;
            match burst.kind {
                Kind::Tag => {
                    self.b.light(burst.x, burst.y, 60.0 + age * 260.0, BAD.alpha(0.5 * left * left));
                    self.scatter(burst, 16, salt, |s, x, y, i, _| s.b.spark(x, y, 2.0 + (i % 3) as f32, BAD.lerp(rgb(0xFFD0A0), random(i, 7)).alpha(left)));
                }
                Kind::Point | Kind::Win => {
                    let count = if burst.kind == Kind::Win { 90 } else { 40 };
                    self.scatter(burst, count, salt, |s, x, y, i, turn| {
                        // Confetti: thin strips that turn over as they fall.
                        let color = pick(&[0xFF5C72, 0xFFD166, 0x5ED6A4, 0x5CAAFF, 0xC58CFF], i as usize).alpha(clamp01(left * 3.0));
                        let flip = (s.t * 7.0 + i as f32).cos().abs();
                        let strip = s.p.shape("strip", 10.0, |x, y| x.abs() < 0.55 && y.abs() < 0.95);
                        s.b.sprite(&strip, x, y, 8.0 * (0.25 + 0.75 * flip), 8.0, color, turn);
                    });
                    self.b.light(burst.x, burst.y, 220.0 * left, GOOD.alpha(0.35 * left * left));
                }
                Kind::Season => self.scatter(burst, 14, salt, |s, x, y, i, turn| s.bit(x, y, i, clamp01(left * 2.0), turn)),
            }
        }
    }

    /// Throws things up and out from a point. They slow down in the air and then drop.
    fn scatter(&mut self, burst: &Burst, count: i32, salt: i32, mut draw: impl FnMut(&mut Self, f32, f32, i32, f32)) {
        let age = self.t - burst.at;
        let big = matches!(burst.kind, Kind::Point | Kind::Win);
        for i in 0..count {
            let angle = if big { -PI / 2.0 + (random(i, salt) - 0.5) * 2.4 } else { random(i, salt) * PI * 2.0 };
            let speed = (if big { 300.0 } else { 120.0 }) * (0.35 + 0.65 * random(i, salt + 1));
            let reach = (1.0 - (-age * 2.2).exp()) / 2.2 * speed;
            let drop = if burst.kind == Kind::Tag { 0.0 } else { 46.0 * age * age };
            let x = burst.x + angle.cos() * reach + (age * 3.0 + i as f32).sin() * 5.0 * age.min(1.0);
            let y = burst.y + angle.sin() * reach + drop;
            draw(self, x, y, i, random(i, salt + 2) * 360.0 + age * (120.0 + 160.0 * random(i, salt + 3)));
        }
    }

    /// One piece of what falls in this season.
    fn bit(&mut self, x: f32, y: f32, i: i32, fade: f32, turn: f32) {
        let k = i as usize;
        match self.v.season {
            Season::Christmas | Season::Winter => {
                if i % 3 == 0 {
                    let flake = art::flake(self.p);
                    self.b.sprite(&flake, x, y, 13.0, 13.0, WHITE.alpha(fade), turn);
                } else {
                    self.b.dot(x, y, 2.5 + (i % 4) as f32, WHITE.alpha(fade));
                }
            }
            Season::Spring | Season::Easter => {
                let petal = art::petal(self.p);
                self.b.sprite(&petal, x, y, 9.0, 11.0, pick(&[0xFFD3E0, 0xF58FB4, 0xFFFFFF], k).alpha(fade), turn);
            }
            Season::Autumn => {
                let leaf = art::leaf(self.p);
                self.b.sprite(&leaf, x, y, 15.0, 15.0, pick(&LEAVES, k).alpha(fade), turn);
            }
            Season::Halloween => {
                let bat = art::bat(self.p);
                let flap = 0.4 + 0.6 * self.wave(14.0, i as f32).abs();
                self.b.sprite(&bat, x, y - 30.0 * (1.0 - fade), 20.0, 20.0 * flap, rgb(0xA57CE0).alpha(fade), 0.0);
            }
            Season::Summer => {
                self.b.disc(x, y, 7.0, 7.0, rgb(0xBFF4FF).alpha(0.75 * fade), false);
                self.b.dot(x - 1.2, y - 1.4, 2.0, WHITE.alpha(fade));
            }
            Season::Cosmic | Season::Forest => {
                let color = if self.v.season == Season::Cosmic { rgb(0x9FB8FF) } else { rgb(0xD8FF8A) };
                self.b.light(x, y, 18.0, color.alpha(0.6 * fade));
                self.b.spark(x, y, 2.6, color.lerp(WHITE, 0.5).alpha(fade));
            }
        }
    }

    // ---- Christmas

    fn snow_ground(&mut self) {
        self.ground(
            "snowground",
            46.0,
            |x| 14.0 + 7.0 * (x / 71.0 + 0.4).sin() + 2.0 * (x / 19.0 + 1.0).sin(),
            |_, y, top| WHITE.lerp(rgb(0xBCD6E0), (y - top) / 34.0),
        );
    }

    fn snow(&mut self, count: i32, speed: f32, sway: f32) {
        let flake = art::flake(self.p);
        self.falling(count, speed, sway, |s, x, y, i, fade| {
            let n = i as f32;
            if i % 23 == 7 {
                // Right in front of the viewer, out of focus.
                s.b.blurred(&flake, x, y, 26.0, WHITE.alpha(0.3 * fade), s.t * 12.0 + n, 2.4);
            } else if i % 5 == 0 {
                let size = 11.0 + (i % 3) as f32 * 3.0;
                s.b.sprite(&flake, x, y, size, size, WHITE.alpha(0.65 * fade), s.t * (10.0 + (i % 7) as f32 * 3.0) + n * 31.0);
            } else {
                s.b.dot(x, y, 2.0 + (i % 4) as f32 * 0.9, WHITE.alpha((0.4 + (i % 4) as f32 * 0.15) * fade));
            }
        });
    }

    fn christmas(&mut self) {
        self.stars(50, 2.0);
        self.sleigh();
        self.land(
            "xmasfar",
            150.0,
            3.0,
            |x| 72.0 + 9.0 * (x / 83.0 + 1.0).sin() - firs(x, 17.0, 26.0, 56.0, 41),
            |_, y, _| rgb(0x1E4A46).lerp(rgb(0x3A7468), (y - 20.0) / 110.0),
        );
        self.land(
            "xmasnear",
            78.0,
            6.0,
            |x| 34.0 + 7.0 * (x / 66.0 + 2.2).sin() + 2.0 * (x / 23.0).sin(),
            |_, y, top| rgb(0xCFE2E4).lerp(rgb(0x86AFB4), (y - top) / 40.0),
        );
        let near = self.shift(6.0);
        self.cabin(270.0 + near, self.floor - 86.0, 0.85, 1.0);
        self.cabin(420.0 + near, self.floor - 94.0, 1.1, 2.0);
        self.snow(100, 24.0, 14.0);
        let size = 0.56;
        let (x, y) = (26.0 + self.shift(9.0), self.floor - 134.0);
        self.b.light(x + 36.0, y + 74.0, 130.0, rgb(0xFFC76A).alpha(0.28));
        self.snow_ground();
        let (pine, presents) = (art::big_pine(self.p), art::presents(self.p));
        self.b.sized(&pine, x, y, size, WHITE);
        self.tree_lights(x, y, size);
        self.b.sized(&presents, x + 62.0, self.floor - 41.0, 0.8, WHITE);
    }

    fn tree_lights(&mut self, x: f32, y: f32, size: f32) {
        let mut light = 0;
        for (row, [top, height, half]) in art::BOUGHS.into_iter().enumerate() {
            let count = 2 + row;
            for i in 0..count {
                let along = i as f32 / (count - 1) as f32 * 2.0 - 1.0;
                let lx = x + (64.0 + along * half * 0.62) * size;
                let ly = y + (top + height * 0.68 - 8.0 * along * along + along * 4.0) * size;
                let color = pick(&FESTIVE, light + row);
                let on = (0.35 + 0.65 * self.wave(1.3, light as f32 * 1.3).abs()).max(self.v.beat);
                self.b.light(lx, ly, 20.0, color.alpha(0.5 * on));
                self.b.dot(lx, ly, 3.6, color.lerp(Color::BLACK, 0.3).lerp(color.lerp(WHITE, 0.45), on));
                light += 1;
            }
        }
        let shine = 0.75 + 0.25 * self.wave(1.7, 0.0);
        let star = art::star(self.p);
        self.b.light(x + 64.0 * size, y + 4.0, 66.0, rgb(0xFFDC82).alpha(0.7 * shine));
        self.b.sprite(&star, x + 64.0 * size, y + 4.0, 19.0, 19.0, rgb(0xFFE08A), self.wave(0.8, 1.0) * 6.0);
    }

    fn cabin(&mut self, x: f32, y: f32, size: f32, seed: f32) {
        // Smoke first, so it rises from behind the chimney.
        for i in 0..6 {
            let age = (self.t * 0.16 + i as f32 / 6.0 + seed * 0.37) % 1.0;
            let puff = (12.0 + age * 26.0) * size;
            let px = x + (59.5 + (age * 5.0 + seed).sin() * 5.0 + age * 9.0) * size - self.v.gust * age;
            self.b.haze(px, y + (6.0 - age * 46.0) * size, puff, puff, rgb(0xD5E4E6).alpha(0.4 * clamp01(age * 6.0) * (1.0 - age)));
        }
        let cabin = art::cabin(self.p);
        self.b.sized(&cabin, x, y, size, WHITE);
        let flicker = 0.8 + 0.2 * self.wave(5.0, seed) * self.wave(2.1, seed * 2.0);
        for window in [22.0, 56.0] {
            self.b.light(x + window * size, y + 44.0 * size, 46.0 * size, rgb(0xFFBE58).alpha(0.45 * flicker));
        }
    }

    fn sleigh(&mut self) {
        // Crosses the sky once in a while.
        let along = self.t % 30.0 / 13.0;
        if along >= 1.0 {
            return;
        }
        let x = along * (WIDTH + 200.0) - 180.0;
        let y = 34.0 - (along * PI).sin() * 10.0 + self.wave(2.0, 0.0) * 2.0;
        for i in 0..18 {
            let trail = i as f32 / 18.0;
            let twinkle = (1.0 - trail) * (0.5 + 0.5 * self.wave(7.0, i as f32 * 1.9));
            self.b.spark(x - trail * 120.0, y + 22.0 + trail * 10.0 + self.wave(3.0, i as f32 * 2.0) * 3.0, 3.0 * (1.0 - trail) + 0.8, rgb(0xFFE29A).alpha(twinkle));
        }
        // Fainter behind the title and the close button.
        let clear = clamp01((x - 95.0) / 60.0) * clamp01((WIDTH - 250.0 - x) / 60.0);
        let sleigh = art::sleigh(self.p);
        self.b.sprite(&sleigh, x + 75.0, y + 16.0, 150.0, 32.0, rgb(0xFFE3A6).alpha(0.25 + 0.55 * clear), -3.0 + along * 6.0);
        self.b.light(x + 135.0, y + 7.0, 20.0, rgb(0xFF4A4A).alpha(0.4 + 0.6 * clear));
    }

    // ---- Winter

    fn winter(&mut self) {
        self.stars(70, 2.0);
        for i in 0..26 {
            let n = i as f32;
            let along = n / 25.0;
            let x = 10.0 + along * (WIDTH - 20.0) + self.wave(0.23, n * 0.5) * 18.0 + self.shift(3.0);
            let y = 90.0 + self.wave(0.31, along * 7.0) * 30.0 + along * 30.0;
            let tall = 260.0 + self.wave(0.4, n * 0.9) * 70.0;
            let color = rgb(0x3CE8A8).lerp(rgb(0x9A6CFF), along * 0.8 + 0.25 * self.wave(0.2, n * 0.4));
            self.b.glow_tall(x, y, 80.0, tall, color.alpha(0.13 + 0.07 * self.wave(0.7, n * 1.1)));
        }
        self.land(
            "mountains",
            176.0,
            2.0,
            |x| 14.0 + ridge(x) + 4.0 * (x / 9.0).sin() + 2.0 * (x / 3.7).sin(),
            |x, y, top| {
                let snow = 26.0 + 10.0 * (x / 6.0).sin() + 7.0 * (x / 2.7 + 1.0).sin() - top * 0.12;
                // The slope decides which side is lit. Only the big shapes count, or every bump would leave a stripe.
                let lit = ridge(x + 1.0) < ridge(x - 1.0);
                if y - top < snow {
                    rgb(if lit { 0xEAF4FC } else { 0xA9C6E2 })
                } else {
                    rgb(if lit { 0x4E7099 } else { 0x36557E }).lerp(rgb(0x5D86B0), (y - top) / 90.0)
                }
            },
        );
        self.land(
            "winterfirs",
            112.0,
            5.0,
            |x| 62.0 + 6.0 * (x / 74.0).sin() - firs(x, 15.0, 24.0, 60.0, 51),
            |_, y, _| rgb(0x1D3A5E).lerp(rgb(0x3E668F), (y - 10.0) / 90.0),
        );
        self.mist(0xCFE6FA, 0.3, 64.0);
        self.snow(130, 27.0, 18.0);
        let pine = art::big_pine(self.p);
        let night = rgb(0xA8C8F0);
        for (x, size, depth) in [(20.0, 0.6, 9.0), (84.0, 0.4, 7.0), (500.0, 0.5, 8.0)] {
            self.b.sized(&pine, x + self.shift(depth), self.floor - 212.0 * size - 14.0, size, night);
        }
        self.snow_ground();
        let man = art::snowman(self.p);
        self.b.sprite(&man, 430.0, self.floor - 50.0, 56.0, 72.0, WHITE, self.wave(1.2, 0.0) * 1.5);
    }

    // ---- Spring and Easter

    fn hill(&mut self, name: &'static str, height: f32, low: f32, wave: f32, offset: f32, depth: f32, light: u32, dark: u32) {
        self.land(name, height, depth, |x| low + 12.0 * (x / wave + offset).sin(), |_, y, top| rgb(light).lerp(rgb(dark), (y - top) / (height - low)));
    }

    fn meadow(&mut self, easter: bool) {
        if easter {
            self.stars(40, 2.0);
            self.clouds(rgb(0xC9A8EE), 0.3);
            self.hill("easterfar", 126.0, 30.0, 92.0, 1.0, 3.0, 0x5B4A86, 0x4C4B7A);
            self.hill("easternear", 78.0, 26.0, 70.0, 3.4, 6.0, 0x4F7A78, 0x3D6664);
        } else {
            let sun = 440.0 + self.shift(2.0);
            self.b.haze(sun, 60.0, 260.0, 260.0, rgb(0xFFF1B8));
            for i in 0..7 {
                self.b.beam(sun, 40.0, 40.0 + i as f32 * 18.0 + self.wave(0.1, i as f32) * 6.0, 420.0, 34.0, rgb(0xFFF3C4).alpha(0.1));
            }
            self.clouds(WHITE, 0.85);
            self.hill("springfar", 126.0, 30.0, 92.0, 1.0, 3.0, 0xCFE6C0, 0xAFD49A);
            self.hill("springnear", 78.0, 26.0, 70.0, 3.4, 6.0, 0xB4D88C, 0x8FC06C);
        }
        for i in 0..14 {
            self.tulip(110.0 + i as f32 * 33.0 + random(i, 63) * 14.0 + self.shift(6.0), 48.0 + random(i, 64) * 14.0, 12.0, i, easter);
        }
        let tree = art::blossom_tree(self.p);
        let (x, w, h) = (18.0 + self.shift(8.0), 79.0, 141.0);
        let tint = if easter { rgb(0xD9C4F4) } else { WHITE };
        self.b.turned(&tree, x, self.floor - h - 12.0, w, h, tint, x + 37.0, self.floor - 12.0, self.wave(0.7, 0.0) * 0.8 + self.v.gust * 0.06);
        let petal = art::petal(self.p);
        self.falling(44, 19.0, 22.0, |s, x, y, i, fade| {
            let size = 7.0 + (i % 3) as f32 * 2.5;
            let flip = 0.45 + 0.55 * s.wave(1.3, i as f32).abs();
            let color = rgb(if i % 3 == 0 { 0xFFD3E0 } else { 0xF58FB4 });
            s.b.sprite(&petal, x, y, size * flip, size, color.alpha(0.9 * fade), s.t * (30.0 + (i % 5) as f32 * 9.0) + i as f32 * 50.0);
        });
        self.butterflies(if easter { 3 } else { 5 });
        if easter {
            self.bunny();
        }
        let (name, light, dark) = if easter { ("eastergrass", 0x5FA27C, 0x3F7A62) } else { ("springgrass", 0x93C46A, 0x6FA652) };
        self.ground(
            name,
            42.0,
            |x| 14.0 + 4.0 * (x / 57.0).sin() - 4.0 * (x / 2.9).sin().abs() * (0.5 + 0.5 * (x / 7.0).sin()),
            |_, y, top| rgb(light).lerp(rgb(dark), (y - top) / 34.0),
        );
        for i in 0..10 {
            let x = 112.0 + i as f32 * 46.0 + random(i, 65) * 20.0;
            if easter && i % 2 == 0 {
                let egg = art::egg(self.p, i as usize / 2 % 3);
                self.b.sprite(&egg, x, self.floor - 26.0, 22.0, 28.0, WHITE, random(i, 66) * 30.0 - 15.0);
            } else {
                self.tulip(x, 34.0 + random(i, 67) * 14.0, 17.0, i + 1, easter);
            }
        }
    }

    fn tulip(&mut self, x: f32, height: f32, size: f32, kind: i32, easter: bool) {
        let sway = self.wave(1.1, x * 0.03) * 2.0 + self.v.gust * 0.15;
        let y = self.floor - height;
        self.b.bar(x - 0.8, y, 1.6, height - 18.0, rgb(if easter { 0x4C8A78 } else { 0x5E9A4E }));
        if kind % 4 == 3 {
            return self.bloom(x + sway * 0.3, y, size, kind as usize / 4, sway * 6.0);
        }
        let tulip = art::tulip(self.p);
        self.b.sprite(&tulip, x + sway * 0.3, y - size * 0.3, size, size, pick(&[0xEE6A92, 0xFFC45C, 0xA98AE8], kind as usize % 4), sway * 4.0);
    }

    fn butterflies(&mut self, count: i32) {
        let picture = art::butterfly(self.p);
        for i in 0..count {
            let n = i as f32;
            let x = WIDTH / 2.0 + self.wave(0.19 + n * 0.03, n * 2.3) * (WIDTH / 2.0 - 24.0);
            // Low over the flowers, where the controls don't cover them.
            let y = self.floor - 78.0 + self.wave(0.5 + n * 0.07, n * 1.7) * 26.0 + self.wave(2.4, n) * 5.0;
            let (x, y) = self.avoid(x, y);
            let flap = 0.25 + 0.75 * self.wave(8.0 + n, n * 1.4).abs();
            self.b.sprite(&picture, x, y, 20.0 * flap, 18.0, pick(&[0xFF9F5A, 0x7DB6F2, 0xF27FB0], i as usize), self.wave(0.5 + n * 0.07, n * 1.7 + 1.5) * 22.0);
        }
    }

    fn bunny(&mut self) {
        let along = self.t % 22.0 / 22.0;
        let hop = self.wave(4.6, 0.0).abs();
        let bunny = art::bunny(self.p);
        self.b.sprite(&bunny, along * (WIDTH + 80.0) - 40.0, self.floor - 48.0 - hop * 12.0, 42.0, 40.0, WHITE, (hop - 0.5) * -14.0);
    }

    // ---- Summer

    fn summer(&mut self) {
        let horizon = self.floor - 84.0;
        let sun = 340.0 + self.shift(1.5);
        for i in 0..9 {
            self.b.beam(sun, horizon, 190.0 + i as f32 * 20.0 + self.wave(0.12, i as f32) * 5.0, 380.0, 40.0, rgb(0xFFB866).alpha(0.12));
        }
        self.b.haze(sun, horizon - 24.0, 420.0, 230.0, rgb(0xFF9A4A).alpha(0.6));
        self.b.light(sun, horizon - 10.0, 170.0, rgb(0xFFB35E).alpha(0.5));
        self.b.dot(sun, horizon - 8.0, 62.0, rgb(0xFFD673));
        self.clouds(rgb(0xFFD9B8), 0.28);
        let bird = art::bird(self.p);
        for i in 0..5 {
            let n = i as f32;
            let x = (n * 26.0 + self.t * 15.0) % (WIDTH + 200.0) - 60.0;
            let y = 36.0 + (i % 2) as f32 * 12.0 + self.wave(0.6, n) * 6.0;
            self.b.sprite(&bird, x, y, 19.0, 19.0 * (0.55 + 0.45 * self.wave(4.0, n * 1.3)), WHITE.alpha(0.55), 0.0);
        }
        let sea = self.p.land("sea", WIDTH + SPARE * 2.0, 84.0, |_| 0.0, |_, y, _| rgb(0xF2A05E).lerp(rgb(0x2E9AA8).lerp(rgb(0x146A86), y / 78.0), 0.45 + y / 26.0));
        self.b.strip(&sea, 0.0, horizon, WIDTH, 84.0, SPARE, WHITE);
        for i in 0..13 {
            // Sunlight on the water, wider and calmer towards the viewer.
            let n = i as f32;
            let w = (18.0 + n * 5.0) * (0.6 + 0.4 * self.wave(1.7, n * 2.1));
            self.b.bar(sun - w / 2.0 + self.wave(1.1, n * 1.3) * 5.0, horizon + 2.0 + n * 4.3, w, 1.7, rgb(0xFFE3A0).alpha(0.75 - n * 0.045));
        }
        self.dolphin(horizon);
        self.waves(horizon + 20.0, 0.7, 7.0, rgb(0x4FBAC2).alpha(0.55));
        let boat = art::boat(self.p);
        self.b.sprite(&boat, 462.0 + self.wave(0.12, 0.0) * 26.0 + self.shift(3.0), horizon + 2.0 + self.wave(1.1, 0.0) * 1.6, 48.0, 54.0, WHITE, self.wave(1.1, 0.8) * 3.5);
        self.waves(horizon + 38.0, 0.9, -10.0, rgb(0x38A3B4).alpha(0.75));
        self.waves(horizon + 56.0, 1.2, 14.0, rgb(0x7FDCDC).alpha(0.7));
        self.ground(
            "beach",
            64.0,
            |x| 56.0 - 42.0 / (1.0 + ((x - 190.0) / 46.0).exp()) - 3.0 * (x / 33.0).sin() - 6.0,
            |x, y, top| {
                let grain = random((x * 2.0) as i32 + (y * 2.0) as i32 * 700, 71) * 0.12;
                if y - top < 3.5 { rgb(0xC99A66) } else { rgb(0xFFDFA4).lerp(rgb(0xD9A468), (y - top) / 54.0 + grain) }
            },
        );
        let crab = art::crab(self.p);
        self.b.sprite(&crab, 160.0 + self.wave(0.35, 0.0) * 34.0, self.floor - 17.0 - self.wave(7.0, 0.0).abs() * 1.5, 34.0, 22.0, WHITE, self.wave(7.0, 0.0) * 3.0);
        self.palm(22.0 + self.shift(8.0), self.floor - 142.0, 0.55);
        self.falling(26, -13.0, 18.0, |s, x, y, i, fade| {
            let glow = 0.5 * fade * (0.5 + 0.5 * s.wave(1.1, i as f32 * 2.0));
            s.b.light(x, y, 10.0 + (i % 4) as f32 * 3.0, rgb(0xFFDFA0).alpha(glow));
        });
    }

    fn dolphin(&mut self, horizon: f32) {
        // Jumps out of the water now and then, further along each time.
        let round = (self.t / 11.0).floor();
        let along = (self.t - round * 11.0 - 3.0) / 1.7;
        if !(0.0..1.0).contains(&along) {
            return;
        }
        let from = 170.0 + random(round as i32, 73) * 150.0;
        let (x, up) = (from + along * 90.0, (along * PI).sin());
        let dolphin = art::dolphin(self.p);
        self.b.sprite(&dolphin, x, horizon + 24.0 - up * 34.0, 46.0, 23.0, WHITE, -46.0 + along * 92.0);
        for (at, splash) in [(from - 4.0, 1.0 - along * 3.0), (from + 92.0, along * 3.0 - 2.0)] {
            if splash > 0.0 {
                for i in 0..7 {
                    let n = i as f32 - 3.0;
                    self.b.dot(at + n * 4.0, horizon + 24.0 - splash * (9.0 - n.abs() * 2.0), 2.6, WHITE.alpha(0.8 * splash));
                }
            }
        }
    }

    fn waves(&mut self, y: f32, size: f32, speed: f32, color: Color) {
        let wave = art::wave(self.p);
        self.b.strip(&wave, 0.0, y, WIDTH, wave.height * size, (self.t * speed + self.v.gust).rem_euclid(wave.width), color);
        // Solid water below the crest.
        self.b.bar(0.0, y + wave.height * size - 0.5, WIDTH, 12.0, color.lerp(Color::BLACK, 0.18));
    }

    fn palm(&mut self, x: f32, y: f32, k: f32) {
        let (palm, frond, nut) = (art::palm(self.p), art::frond(self.p), art::coconut(self.p));
        self.b.sized(&palm, x, y, k, WHITE);
        let (cx, cy) = (x + 62.0 * k, y + 6.0 * k);
        // Drawn back to front. The left ones are mirrored.
        for i in 0..8 {
            let pair = (i / 2) as f32;
            let angle = -42.0 + pair * 30.0 + self.wave(0.9, i as f32 * 0.8) * 3.5;
            let size = (0.94 - pair * 0.07) * k * 1.15;
            let (w, h) = (72.0 * size, 52.0 * size);
            let tint = rgb(0xB4C8D0).lerp(WHITE, i as f32 / 7.0);
            if i % 2 == 0 {
                self.b.turned(&frond, cx, cy - h * 0.46, -w, h, tint, cx, cy, -angle + self.v.gust * 0.3);
            } else {
                self.b.turned(&frond, cx, cy - h * 0.46, w, h, tint, cx, cy, angle + self.v.gust * 0.3);
            }
        }
        for (dx, dy) in [(-5.0, 7.0), (5.0, 8.0), (0.0, 12.0)] {
            self.b.sprite(&nut, cx + dx * k, cy + dy * k, 11.0 * k, 11.0 * k, WHITE, 0.0);
        }
    }

    // ---- Autumn

    #[allow(clippy::too_many_arguments)]
    fn woods(&mut self, name: &'static str, height: f32, low: f32, spacing: f32, seed: i32, depth: f32, light: u32, middle: u32, dark: u32) {
        // Round treetops along a hill.
        let top = move |x: f32| {
            let hill = low + 8.0 * (x / 80.0 + seed as f32).sin();
            let near = (x / spacing) as i32;
            (near - 1..=near + 1)
                .map(|i| {
                    let r = spacing * (0.6 + random(i, seed) * 0.4);
                    let off = (x - (i as f32 + 0.5) * spacing) / r;
                    if off.abs() < 1.0 { hill - r * (1.1 + random(i, seed + 2)) * (1.0 - off * off).sqrt() } else { hill }
                })
                .fold(hill, f32::min)
        };
        self.land(name, height, depth, top, move |x, y, top| {
            // Treetops catch the light, and the forest below them blends together.
            let tint = 0.5 + 0.3 * (x / 41.0 + seed as f32).sin() + 0.2 * (x / 17.0).sin();
            let leaves = rgb(light).lerp(rgb(middle), tint).lerp(rgb(dark), (y - low + 34.0) / 62.0);
            if y - top < 2.5 { leaves.lerp(rgb(light), 0.55) } else { leaves }
        });
    }

    fn autumn(&mut self) {
        let (sun, high) = (390.0 + self.shift(1.5), self.floor - 118.0);
        self.b.haze(sun, high, 420.0, 340.0, rgb(0xFFA04A).alpha(0.5));
        self.b.light(sun, high, 150.0, rgb(0xFFC27A).alpha(0.8));
        for i in 0..9 {
            self.b.beam(sun, high, 200.0 + i as f32 * 18.0 + self.wave(0.1, i as f32) * 6.0, 380.0, 34.0, rgb(0xFFC98A).alpha(0.1));
        }
        let bird = art::bird(self.p);
        let lead = self.t * 19.0 % (WIDTH + 300.0) - 20.0;
        for i in 0..7 {
            let row = ((i + 1) / 2) as f32;
            let y = 38.0 + if i % 2 == 0 { row } else { -row } * 5.0 + self.wave(0.5, 0.0) * 4.0;
            self.b.sprite(&bird, lead - row * 21.0, y, 15.0, 15.0 * (0.6 + 0.4 * self.wave(5.0, i as f32 * 0.9)), rgb(0xF6D2AC).alpha(0.6), 0.0);
        }
        self.woods("autumnfar", 132.0, 50.0, 11.0, 81, 3.0, 0xDB9358, 0xC26A40, 0x8A4A34);
        self.mist(0xFFC48A, 0.3, 76.0);
        self.woods("autumnnear", 92.0, 46.0, 16.0, 83, 6.0, 0xF0A03E, 0xD25F2C, 0x6A301E);
        let (tree, leaf) = (art::maple_tree(self.p), art::leaf(self.p));
        let (x, w, h) = (18.0 + self.shift(8.0), 79.0, 141.0);
        self.b.turned(&tree, x, self.floor - h - 12.0, w, h, WHITE, x + 37.0, self.floor - 12.0, self.wave(0.7, 0.0) * 0.9 + self.v.gust * 0.06);
        self.falling(46, 27.0, 30.0, |s, x, y, i, fade| {
            // Rocks from side to side and turns over on the way down.
            let size = 13.0 + (i % 4) as f32 * 2.5;
            let turn = 0.4 + 0.6 * s.wave(0.8, i as f32 * 1.7).abs();
            let (color, angle) = (pick(&LEAVES, i as usize), s.wave(0.9, i as f32) * 75.0 + i as f32 * 40.0);
            if i % 15 == 4 {
                s.b.blurred(&leaf, x, y, 30.0, color.alpha(0.55 * fade), angle, 2.4);
            } else {
                s.b.sprite(&leaf, x, y, size * turn, size, color.alpha(0.92 * fade), angle);
            }
        });
        self.ground("soil", 40.0, |x| 14.0 + 5.0 * (x / 63.0 + 1.0).sin() + (x / 9.0).sin(), |_, y, top| rgb(0x8A5A34).lerp(rgb(0x452A1C), (y - top) / 28.0));
        for i in 0..70 {
            let x = i as f32 * WIDTH / 69.0;
            // Piled up under the tree.
            let pile = 9.0 + 12.0 * clamp01(1.0 - (x - 56.0).abs() / 70.0) + 5.0 * (x / 60.0).sin().abs();
            self.b.sprite(&leaf, x, self.floor - 9.0 - random(i, 85) * pile, 16.0, 16.0, pick(&LEAVES, (random(i, 86) * 3.99) as usize), random(i, 87) * 360.0);
        }
        let mushroom = art::mushroom(self.p);
        for (x, up, size, angle) in [(320.0, 27.0, 26.0, -5.0), (340.0, 22.0, 19.0, 8.0), (496.0, 26.0, 24.0, 4.0)] {
            self.b.sprite(&mushroom, x, self.floor - up, size, size, WHITE, angle);
        }
    }

    // ---- Halloween

    fn halloween(&mut self) {
        self.stars(40, 2.0);
        // Lightning, rarely and only far away.
        let flash = (self.t % 17.0 - 6.0) * 9.0;
        if (0.0..PI * 2.0).contains(&flash) {
            self.b.light(430.0, self.floor - 150.0, 700.0, rgb(0xB9A4FF).alpha(0.3 * flash.sin().abs() * (1.0 - flash / 6.3)));
        }
        let (mx, my) = (104.0 + self.shift(2.0), self.floor - 88.0);
        self.b.light(mx, my, 190.0, rgb(0xFFB05E).alpha(0.45));
        let moon = art::moon(self.p);
        self.b.sprite(&moon, mx, my, 62.0, 62.0, WHITE, 0.0);
        self.b.haze(370.0, self.floor - 86.0, 420.0, 180.0, rgb(0xC2562E).alpha(0.45));
        self.land(
            "hallofar",
            122.0,
            3.0,
            |x| 58.0 + 12.0 * (x / 71.0).sin() - firs(x, 21.0, 18.0, 46.0, 91),
            |_, y, _| rgb(0x34224E).lerp(rgb(0x4E346C), (y - 20.0) / 90.0),
        );
        self.land(
            "househill",
            82.0,
            5.0,
            |x| 60.0 - 34.0 * (-(x - 450.0) * (x - 450.0) / 9000.0).exp() + 3.0 * (x / 31.0).sin(),
            |_, y, top| rgb(0x32224A).lerp(rgb(0x241736), (y - top) / 60.0),
        );
        let (x, y, k) = (400.0 + self.shift(5.0), self.floor - 130.0, 0.8);
        let house = art::house(self.p);
        self.b.sized(&house, x, y, k, WHITE);
        let flicker = 0.7 + 0.3 * self.wave(4.3, 0.0) * self.wave(1.9, 1.0);
        for (wx, wy, size, on) in [(28.0, 60.0, 54.0, flicker), (59.0, 64.0, 50.0, 1.35 - flicker), (86.0, 84.0, 44.0, flicker)] {
            self.b.light(x + wx * k, y + wy * k, size, rgb(0xFF9A3C).alpha(0.4 * on));
        }
        self.bats();
        self.ghost();
        self.mist(0xB79CE8, 0.3, 58.0);
        let tree = art::bare_tree(self.p);
        self.b.sized(&tree, 20.0 + self.shift(8.0), self.floor - 142.0, 0.56, WHITE);
        self.eyes(140.0, self.floor - 48.0, 0.0);
        self.eyes(250.0, self.floor - 52.0, 1.0);
        self.ground(
            "graveyard",
            40.0,
            |x| 12.0 + 5.0 * (x / 49.0 + 1.0).sin() - 2.5 * (x / 3.3).sin().abs(),
            |_, y, top| rgb(0x2A1B3C).lerp(rgb(0x120B1C), (y - top) / 28.0),
        );
        let grave = art::grave(self.p);
        for (x, up, size, angle) in [(170.0, 33.0, 26.0, -6.0), (206.0, 29.0, 22.0, 5.0), (376.0, 31.0, 24.0, 3.0)] {
            self.b.sprite(&grave, x, self.floor - up, size, size * 1.31, WHITE, angle);
        }
        for (i, (x, size)) in [(286.0, 46.0), (328.0, 34.0), (520.0, 42.0)].into_iter().enumerate() {
            let n = i as f32;
            let y = self.floor - 7.0 - size * 0.46;
            let glow = (0.72 + 0.28 * self.wave(6.0 + n, n * 2.0) * self.wave(2.3, n)).max(self.v.beat);
            let (pumpkin, face) = (art::pumpkin(self.p), art::pumpkin_face(self.p));
            self.b.sprite(&pumpkin, x, y, size, size, WHITE, 0.0);
            self.b.light(x, y + size * 0.1, size * 2.0, rgb(0xFF8A2A).alpha(0.4 * glow));
            self.b.sprite(&face, x, y, size, size, rgb(0x78320A).lerp(rgb(0xFFE678), glow), 0.0);
        }
        self.mist(0x9C7FD0, 0.24, 26.0);
    }

    fn ghost(&mut self) {
        let along = (self.t + 9.0) % 20.0 / 15.0;
        if along >= 1.0 {
            return;
        }
        let (x, y) = (140.0 + along * 240.0 + self.wave(0.8, 0.0) * 8.0, self.floor - 70.0 + self.wave(1.4, 0.0) * 7.0);
        let fade = (along * PI).sin();
        self.b.light(x, y, 80.0, rgb(0xCDBBFF).alpha(0.3 * fade));
        let ghost = art::ghost(self.p);
        self.b.sprite(&ghost, x, y, 34.0, 44.0, WHITE.alpha(0.8 * fade), self.wave(1.1, 0.0) * 6.0);
    }

    fn eyes(&mut self, x: f32, y: f32, index: f32) {
        // Closed for a moment every few seconds, and always looking at the pointer.
        let blink = clamp01(((self.t * 0.23 + index * 0.4) % 1.0 - 0.5).abs() * 26.0);
        let shown = clamp01(self.wave(0.35, index * 3.0) * 3.0 + 1.2);
        let (dx, dy) = (self.v.mouse.0 - x, self.v.mouse.1 - y);
        let far = dx.hypot(dy).max(1.0);
        for side in [-4.5, 4.5] {
            self.b.light(x + side, y, 16.0, rgb(0xD8FF5A).alpha(0.4 * shown));
            self.b.disc(x + side, y, 5.6, 6.2 * blink, rgb(0xE8FF7A).alpha(shown), false);
            self.b.dot(x + side + dx / far * 1.4, y + dy / far * 1.4, 2.2, Color::BLACK.alpha(shown * blink));
        }
    }

    fn bats(&mut self) {
        let bat = art::bat(self.p);
        for i in 0..11 {
            let n = i as f32;
            let size = 18.0 + (i % 3) as f32 * 8.0;
            let span = WIDTH + 60.0;
            let x = (random(i, 95) * span + self.t * (18.0 + n * 4.0)) % span - 30.0 - self.v.gust;
            let y = 36.0 + random(i, 96) * (self.floor - 110.0) + self.wave(1.3, n * 2.0) * 14.0;
            let (x, y) = self.avoid(x, y);
            let flap = 0.45 + 0.55 * self.wave(7.0 + (i % 3) as f32, n).abs();
            self.b.sprite(&bat, x, y, size, size * flap, rgb(0x9C78D8).alpha(0.85), self.wave(1.3, n * 2.0 + 1.5) * 10.0);
        }
    }

    // ---- Forest

    fn forest(&mut self) {
        self.stars(36, 2.0);
        self.b.haze(330.0 + self.shift(1.5), self.floor - 96.0, 520.0, 300.0, rgb(0xB08CFF).alpha(0.4));
        for i in 0..6 {
            // Moonlight through the leaves.
            let glow = 0.1 + 0.05 * self.wave(0.4, i as f32 * 1.3);
            self.b.beam(120.0 + i as f32 * 80.0, -30.0, 66.0 + i as f32 * 3.0, self.floor * 1.1, 46.0, rgb(0xC9B4FF).alpha(glow));
        }
        self.woods("forestfar", 140.0, 54.0, 13.0, 101, 3.0, 0x7E62B4, 0x634A96, 0x4A3678);
        self.mist(0xC4AEF2, 0.28, 74.0);
        self.woods("forestnear", 98.0, 46.0, 19.0, 103, 6.0, 0x4F3C7C, 0x43326C, 0x2A1F48);
        // A gorilla looks out from behind the tree, and ducks when the pointer comes near.
        let (gorilla, trunk, fern) = (art::gorilla(self.p), art::trunk(self.p), art::fern(self.p));
        let near = clamp01(1.4 - (self.v.mouse.0 - 412.0).hypot(self.v.mouse.1 - self.floor + 50.0) / 90.0);
        let peek = clamp01(self.wave(0.45, 0.6) * 2.2 + 0.9) * (1.0 - near);
        self.b.sprite(&gorilla, 446.0 - 38.0 * peek + self.shift(7.0), self.floor - 44.0 - 3.0 * self.wave(1.3, 0.0).abs(), 60.0, 62.0, WHITE, -8.0 * peek);
        for (x, w, h) in [(436.0, 58.0, 190.0), (20.0, 70.0, 230.0), (522.0, 78.0, 260.0)] {
            self.b.sprite(&trunk, x + w / 2.0 - 10.0 + self.shift(8.0), self.floor - h / 2.0, w, h, WHITE, 0.0);
        }
        self.b.turned(&gorilla, 178.0, self.floor - 58.0, 46.0, 48.0, rgb(0xC8B8E8), 200.0, self.floor, self.wave(1.6, 0.0) * 3.0);
        self.ground(
            "forestfloor",
            38.0,
            |x| 14.0 + 4.0 * (x / 53.0).sin() - 4.0 * (x / 3.1).sin().abs() * (0.5 + 0.5 * (x / 8.0).sin()),
            |_, y, top| rgb(0x3E2F63).lerp(rgb(0x1B1430), (y - top) / 26.0),
        );
        for i in 0..8 {
            let x = 20.0 + i as f32 * 74.0 + random(i, 105) * 26.0;
            let size = 0.8 + random(i, 106) * 0.5;
            self.b.turned(&fern, x - 35.0 * size, self.floor - 8.0 - 46.0 * size, 70.0 * size, 46.0 * size, WHITE, x, self.floor - 8.0, self.wave(0.8, i as f32) * 2.5 + self.v.gust * 0.3);
        }
        self.falling(34, -9.0, 26.0, |s, x, y, i, fade| {
            // Fireflies, each blinking at its own pace.
            let on = clamp01(s.wave(1.0 + random(i, 107), i as f32 * 2.0) * 1.4 + 0.3).max(s.v.beat) * fade;
            s.b.light(x, y, 20.0, rgb(0xC8F078).alpha(0.55 * on));
            s.b.spark(x, y, 2.6, rgb(0xEFFFC0).alpha(on));
        });
    }

    // ---- Space

    fn cosmic(&mut self) {
        let nebula = art::nebula(self.p, WIDTH + 40.0);
        let drift = self.wave(0.05, 0.0) * 12.0 + self.shift(4.0);
        self.b.sprite(&nebula, WIDTH / 2.0 + drift, self.floor - 210.0, WIDTH + 40.0, 460.0, WHITE.alpha(0.6), 0.0);
        self.stars(130, 5.0);
        let (x, y) = (452.0 + self.shift(9.0), self.floor - 62.0);
        self.b.light(x, y, 230.0, rgb(0x9A5BFF).alpha(0.3));
        let planet = art::planet(self.p);
        self.b.sprite(&planet, x, y, 150.0, 104.0, WHITE, self.wave(0.15, 0.0) * 3.0);
        // A small moon goes around it.
        let turn = self.t * 0.35;
        let (dx, dy) = (turn.cos() * 100.0, turn.sin() * 26.0);
        if turn.sin() > 0.0 || dx.abs() > 40.0 {
            self.b.dot(x + dx, y + dy, 11.0, rgb(0xB9C4E8));
            self.b.dot(x + dx + 2.0, y + dy + 2.0, 7.5, rgb(0x7A86B4));
        }
        self.b.light(96.0 + self.shift(3.0), self.floor - 46.0, 90.0, rgb(0x5CC8FF).alpha(0.4));
        self.b.dot(96.0 + self.shift(3.0), self.floor - 46.0, 26.0, rgb(0x3D7FC8));
        self.b.dot(92.0 + self.shift(3.0), self.floor - 50.0, 15.0, rgb(0x8AD2F0).alpha(0.6));
        self.falling(30, -6.0, 12.0, |s, x, y, i, fade| {
            let color = pick(&[0x9FB8FF, 0xE09BFF, 0x8FF0FF], i as usize);
            s.b.light(x, y, 9.0 + (i % 3) as f32 * 4.0, color.alpha(0.5 * fade * (0.5 + 0.5 * s.wave(0.9, i as f32))));
        });
    }
}
