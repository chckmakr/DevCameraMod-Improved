//! A small software painter for the scenes behind the menu. It runs on its own thread, so the game only
//! has to show one finished picture instead of hundreds of sprites.
//!
//! Colours are kept multiplied by their opacity, which makes soft edges and layered light come out right.

use crate::math::*;
use std::collections::HashMap;
use std::sync::Arc;

type Px = [f32; 4];

fn premultiply(c: Color) -> Px {
    [c.r * c.a, c.g * c.a, c.b * c.a, c.a]
}

/// A drawing made in code, painted once and reused.
pub struct Picture {
    w: usize,
    h: usize,
    /// Size in 1080p units.
    pub width: f32,
    pub height: f32,
    repeat: bool,
    pixels: Vec<Px>,
}

impl Picture {
    fn texel(&self, x: i32, y: i32) -> Px {
        let x = if self.repeat { x.rem_euclid(self.w as i32) } else { x };
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { [0.0; 4] } else { self.pixels[y as usize * self.w + x as usize] }
    }

    /// The colour at a spot given in pixels, blended from the four around it.
    fn sample(&self, x: f32, y: f32) -> Px {
        let (x, y) = (x - 0.5, y - 0.5);
        let (ix, iy) = (x.floor(), y.floor());
        let (fx, fy) = (x - ix, y - iy);
        let (ix, iy) = (ix as i32, iy as i32);
        let [a, b, c, d] = if ix >= 0 && iy >= 0 && ix + 1 < self.w as i32 && iy + 1 < self.h as i32 {
            let at = iy as usize * self.w + ix as usize;
            [self.pixels[at], self.pixels[at + 1], self.pixels[at + self.w], self.pixels[at + self.w + 1]]
        } else {
            [self.texel(ix, iy), self.texel(ix + 1, iy), self.texel(ix, iy + 1), self.texel(ix + 1, iy + 1)]
        };
        std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            top + (bottom - top) * fy
        })
    }
}

/// Every picture the current scene uses, at the current size.
pub struct Pictures {
    made: HashMap<&'static str, Arc<Picture>>,
    detail: f32,
}

impl Pictures {
    pub fn new() -> Self {
        Self { made: HashMap::new(), detail: 1.0 }
    }

    /// Forgets everything painted for another size or scene.
    pub fn reset(&mut self, detail: f32) {
        self.made.clear();
        self.detail = detail;
    }

    pub fn detail(&self) -> f32 {
        self.detail
    }

    fn make(&mut self, name: &'static str, width: f32, height: f32, repeat: bool, paint: impl FnOnce(usize, usize) -> Vec<Px>) -> Arc<Picture> {
        if let Some(picture) = self.made.get(name) {
            return picture.clone();
        }
        let w = (width * self.detail).ceil().max(1.0) as usize;
        let h = (height * self.detail).ceil().max(1.0) as usize;
        let picture = Arc::new(Picture { w, h, width, height, repeat, pixels: paint(w, h) });
        self.made.insert(name, picture.clone());
        picture
    }

    /// A picture from a function that gives the colour at each spot, with y going down.
    pub fn of(&mut self, name: &'static str, width: f32, height: f32, at: impl Fn(f32, f32) -> Color) -> Arc<Picture> {
        self.sampled(name, width, height, false, at)
    }

    pub fn tile(&mut self, name: &'static str, width: f32, height: f32, at: impl Fn(f32, f32) -> Color) -> Arc<Picture> {
        self.sampled(name, width, height, true, at)
    }

    fn sampled(&mut self, name: &'static str, width: f32, height: f32, repeat: bool, at: impl Fn(f32, f32) -> Color) -> Arc<Picture> {
        const SIDE: usize = 3;
        self.make(name, width, height, repeat, |w, h| {
            let mut pixels = vec![[0.0; 4]; w * h];
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let (px, py) = (i % w, i / w);
                for s in 0..SIDE * SIDE {
                    let x = (px as f32 + ((s % SIDE) as f32 + 0.5) / SIDE as f32) / w as f32 * width;
                    let y = (py as f32 + ((s / SIDE) as f32 + 0.5) / SIDE as f32) / h as f32 * height;
                    let color = premultiply(at(x, y));
                    for (sum, part) in pixel.iter_mut().zip(color) {
                        *sum += part / (SIDE * SIDE) as f32;
                    }
                }
            }
            pixels
        })
    }

    /// A white shape described from -1 to 1 in both directions, with y pointing up. Tinted when it is drawn.
    pub fn shape(&mut self, name: &'static str, size: f32, inside: impl Fn(f32, f32) -> bool) -> Arc<Picture> {
        self.of(name, size, size, |x, y| if inside(x / size * 2.0 - 1.0, 1.0 - y / size * 2.0) { Color::WHITE } else { Color::CLEAR })
    }

    /// Everything below a skyline. Works column by column, so even wide ones are quick to paint.
    pub fn land(&mut self, name: &'static str, width: f32, height: f32, top: impl Fn(f32) -> f32, shade: impl Fn(f32, f32, f32) -> Color) -> Arc<Picture> {
        self.make(name, width, height, false, |w, h| {
            let mut pixels = vec![[0.0; 4]; w * h];
            let scale = w as f32 / width;
            for px in 0..w {
                let x = (px as f32 + 0.5) / scale;
                let crest = top(x);
                for py in ((crest * scale) as i32 - 1).max(0) as usize..h {
                    let y = (py as f32 + 0.5) / scale;
                    pixels[py * w + px] = premultiply(shade(x, y, crest).fade(clamp01((y - crest) * scale + 0.5)));
                }
            }
            pixels
        })
    }
}

/// How a picture is placed. `x` and `y` are its middle.
#[derive(Clone, Copy)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Degrees, clockwise.
    pub angle: f32,
}

enum Op {
    Picture { picture: Arc<Picture>, at: Place, tint: Color, light: bool, blur: f32 },
    /// Part of a wide picture, or a repeated small one.
    Strip { picture: Arc<Picture>, x: f32, y: f32, w: f32, h: f32, from: f32, tint: Color },
    Glow { x: f32, y: f32, rx: f32, ry: f32, color: Color, light: bool },
    Disc { x: f32, y: f32, rx: f32, ry: f32, color: Color, light: bool },
    Bar { x: f32, y: f32, w: f32, h: f32, color: Color },
    /// A soft beam from a point, widening as it goes.
    Beam { x: f32, y: f32, angle: f32, length: f32, width: f32, color: Color },
    Sky([Color; 3]),
}

/// What to paint, in order. Positions are in 1080p units from the window's top left corner.
#[derive(Default)]
pub struct Scene {
    ops: Vec<Op>,
}

impl Scene {
    pub fn sky(&mut self, colors: [Color; 3]) {
        self.ops.push(Op::Sky(colors));
    }

    pub fn sprite(&mut self, picture: &Arc<Picture>, x: f32, y: f32, w: f32, h: f32, tint: Color, angle: f32) {
        self.push(picture, Place { x, y, w, h, angle }, tint, false, 0.0);
    }

    /// Out of focus, for things close to the viewer.
    pub fn blurred(&mut self, picture: &Arc<Picture>, x: f32, y: f32, size: f32, tint: Color, angle: f32, blur: f32) {
        self.push(picture, Place { x, y, w: size, h: size, angle }, tint, false, blur);
    }

    /// At its own size, with its top left corner here.
    pub fn still(&mut self, picture: &Arc<Picture>, x: f32, y: f32, tint: Color) {
        self.sized(picture, x, y, 1.0, tint);
    }

    pub fn sized(&mut self, picture: &Arc<Picture>, x: f32, y: f32, scale: f32, tint: Color) {
        let (w, h) = (picture.width * scale, picture.height * scale);
        self.sprite(picture, x + w / 2.0, y + h / 2.0, w, h, tint, 0.0);
    }

    /// Turned around any point, such as the base of a branch. A negative width mirrors it.
    #[allow(clippy::too_many_arguments)]
    pub fn turned(&mut self, picture: &Arc<Picture>, x: f32, y: f32, w: f32, h: f32, tint: Color, px: f32, py: f32, angle: f32) {
        let (sin, cos) = angle.to_radians().sin_cos();
        let (dx, dy) = (x + w / 2.0 - px, y + h / 2.0 - py);
        self.sprite(picture, px + dx * cos - dy * sin, py + dx * sin + dy * cos, w, h, tint, angle);
    }

    fn push(&mut self, picture: &Arc<Picture>, at: Place, tint: Color, light: bool, blur: f32) {
        if tint.a > 0.004 {
            self.ops.push(Op::Picture { picture: picture.clone(), at, tint, light, blur });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn strip(&mut self, picture: &Arc<Picture>, x: f32, y: f32, w: f32, h: f32, from: f32, tint: Color) {
        self.ops.push(Op::Strip { picture: picture.clone(), x, y, w, h, from, tint });
    }

    /// Light that adds to what is behind it.
    pub fn light(&mut self, x: f32, y: f32, size: f32, color: Color) {
        self.glow(x, y, size, size, color, true);
    }

    pub fn glow_tall(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.glow(x, y, w, h, color, true);
    }

    pub fn haze(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.glow(x, y, w, h, color, false);
    }

    fn glow(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, light: bool) {
        if color.a > 0.004 && w > 0.0 && h > 0.0 {
            self.ops.push(Op::Glow { x, y, rx: w / 2.0, ry: h / 2.0, color, light });
        }
    }

    pub fn dot(&mut self, x: f32, y: f32, size: f32, color: Color) {
        self.disc(x, y, size, size, color, false);
    }

    pub fn spark(&mut self, x: f32, y: f32, size: f32, color: Color) {
        self.disc(x, y, size, size, color, true);
    }

    pub fn disc(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, light: bool) {
        if color.a > 0.004 {
            self.ops.push(Op::Disc { x, y, rx: w / 2.0, ry: h / 2.0, color, light });
        }
    }

    pub fn bar(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.ops.push(Op::Bar { x, y, w, h, color });
    }

    pub fn beam(&mut self, x: f32, y: f32, angle: f32, length: f32, width: f32, color: Color) {
        self.ops.push(Op::Beam { x, y, angle, length, width, color });
    }
}

/// The frosted sheet the controls sit on.
#[derive(Clone, Copy, Default)]
pub struct Glass {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub color: Color,
    pub edge: Color,
}

/// Size and place of the window inside the picture.
#[derive(Clone, Copy)]
pub struct Frame {
    pub scale: f32,
    /// Room around the window for its shadow and for things that stick out.
    pub margin: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub glass: Option<Glass>,
    pub border: Color,
}

impl Frame {
    pub fn size(&self) -> (usize, usize) {
        let px = |v: f32| ((v + self.margin * 2.0) * self.scale).round().max(1.0) as usize;
        (px(self.width), px(self.height))
    }
}

pub struct Canvas {
    pixels: Vec<Px>,
    blur: Vec<Px>,
    swap: Vec<Px>,
    pub bytes: Vec<u8>,
}

/// A few rows of the picture, so several threads can each paint their own.
struct Band<'a> {
    w: usize,
    from: usize,
    rows: &'a mut [Px],
    scale: f32,
    margin: f32,
    /// Height of the window in 1080p units.
    window: f32,
}

/// How much of a pixel lies inside a box with round corners.
fn rounded(x: f32, y: f32, left: f32, top: f32, w: f32, h: f32, radius: f32) -> f32 {
    let dx = (left + radius - x).max(x - (left + w - radius)).max(0.0);
    let dy = (top + radius - y).max(y - (top + h - radius)).max(0.0);
    clamp01(radius - (dx * dx + dy * dy).sqrt() + 0.5)
}

impl Band<'_> {
    /// Calls `each` for the pixels in a box, with their middle in pixels.
    fn each(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, mut each: impl FnMut(f32, f32, &mut Px)) {
        let height = self.rows.len() / self.w;
        let y0 = (y0.floor().max(0.0) as usize).max(self.from);
        let y1 = (y1.ceil().max(0.0) as usize).min(self.from + height);
        let x0 = x0.floor().max(0.0) as usize;
        let x1 = (x1.ceil().max(0.0) as usize).min(self.w);
        if x0 >= x1 {
            return;
        }
        for y in y0..y1 {
            let row = (y - self.from) * self.w;
            for (i, px) in self.rows[row + x0..row + x1].iter_mut().enumerate() {
                each((x0 + i) as f32 + 0.5, y as f32 + 0.5, px);
            }
        }
    }

    fn paint(&mut self, op: &Op) {
        let s = self.scale;
        let m = self.margin * s;
        let over = |px: &mut Px, c: Px| {
            let keep = 1.0 - c[3];
            for i in 0..4 {
                px[i] = c[i] + px[i] * keep;
            }
        };
        let add = |px: &mut Px, c: Px, by: f32| {
            for i in 0..3 {
                px[i] += c[i] * by;
            }
        };
        match op {
            Op::Sky(colors) => {
                for (i, row) in self.rows.chunks_exact_mut(self.w).enumerate() {
                    let down = clamp01(((self.from + i) as f32 + 0.5 - m) / (self.window * s));
                    let color = if down < 0.55 { colors[0].lerp(colors[1], down / 0.55) } else { colors[1].lerp(colors[2], (down - 0.55) / 0.4) };
                    row.fill(premultiply(color));
                }
            }
            Op::Picture { picture, at, tint, light, blur } => {
                let (cx, cy) = (at.x * s + m, at.y * s + m);
                let (sin, cos) = at.angle.to_radians().sin_cos();
                let (hw, hh) = (at.w.abs() * s / 2.0 + 1.0 + blur * s, at.h.abs() * s / 2.0 + 1.0 + blur * s);
                let (bw, bh) = ((cos * hw).abs() + (sin * hh).abs(), (sin * hw).abs() + (cos * hh).abs());
                let (kx, ky) = (picture.w as f32 / (at.w * s), picture.h as f32 / (at.h * s));
                let (mx, my) = (picture.w as f32 / 2.0, picture.h as f32 / 2.0);
                let tint = premultiply(*tint);
                let spread = [blur * s * kx * 0.5, blur * s * ky * 0.5];
                self.each(cx - bw, cy - bh, cx + bw, cy + bh, |x, y, px| {
                    let (dx, dy) = (x - cx, y - cy);
                    let (u, v) = (mx + (dx * cos + dy * sin) * kx, my + (dy * cos - dx * sin) * ky);
                    let c = if *blur > 0.0 {
                        let mut sum = [0.0; 4];
                        for (ox, oy) in [(-1.0, -1.0), (1.0, -1.0), (0.0, 0.0), (-1.0, 1.0), (1.0, 1.0), (0.0, -1.5), (0.0, 1.5), (-1.5, 0.0), (1.5, 0.0)] {
                            let part = picture.sample(u + ox * spread[0], v + oy * spread[1]);
                            for i in 0..4 {
                                sum[i] += part[i] / 9.0;
                            }
                        }
                        sum
                    } else {
                        picture.sample(u, v)
                    };
                    if c[3] <= 0.0 {
                        return;
                    }
                    let c = [c[0] * tint[0], c[1] * tint[1], c[2] * tint[2], c[3] * tint[3]];
                    if *light { add(px, c, 1.0) } else { over(px, c) }
                });
            }
            Op::Strip { picture, x, y, w, h, from, tint } => {
                let (left, top) = (x * s + m, y * s + m);
                let (kx, ky) = (picture.w as f32 / (picture.width * s), picture.h as f32 / (h * s));
                let tint = premultiply(*tint);
                self.each(left, top, left + w * s, top + h * s, |x, y, px| {
                    let c = picture.sample((x - left + from * s) * kx, (y - top) * ky);
                    if c[3] > 0.0 {
                        over(px, [c[0] * tint[0], c[1] * tint[1], c[2] * tint[2], c[3] * tint[3]]);
                    }
                });
            }
            Op::Glow { x, y, rx, ry, color, light } => {
                let (cx, cy, rx, ry) = (x * s + m, y * s + m, rx * s, ry * s);
                let color = premultiply(*color);
                self.each(cx - rx, cy - ry, cx + rx, cy + ry, |x, y, px| {
                    let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
                    let far = dx * dx + dy * dy;
                    if far >= 1.0 {
                        return;
                    }
                    let a = 1.0 - far.sqrt();
                    let a = a * a * (3.0 - 2.0 * a);
                    if *light { add(px, color, a) } else { over(px, color.map(|c| c * a)) }
                });
            }
            Op::Disc { x, y, rx, ry, color, light } => {
                let (cx, cy, rx, ry) = (x * s + m, y * s + m, (rx * s).max(0.5), (ry * s).max(0.5));
                let color = premultiply(*color);
                let small = rx.min(ry);
                self.each(cx - rx - 1.0, cy - ry - 1.0, cx + rx + 1.0, cy + ry + 1.0, |x, y, px| {
                    let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
                    let a = clamp01((1.0 - (dx * dx + dy * dy).sqrt()) * small + 0.5);
                    if a > 0.0 {
                        if *light { add(px, color, a) } else { over(px, color.map(|c| c * a)) }
                    }
                });
            }
            Op::Bar { x, y, w, h, color } => {
                let (l, t, r, b) = (x * s + m, y * s + m, (x + w) * s + m, (y + h) * s + m);
                let color = premultiply(*color);
                self.each(l, t, r, b, |x, y, px| {
                    let a = clamp01(x + 0.5 - l) * clamp01(r - x + 0.5) * clamp01(y + 0.5 - t) * clamp01(b - y + 0.5);
                    over(px, color.map(|c| c * a));
                });
            }
            Op::Beam { x, y, angle, length, width, color } => {
                let (cx, cy, length, width) = (x * s + m, y * s + m, length * s, width * s);
                let (sin, cos) = angle.to_radians().sin_cos();
                let color = premultiply(*color);
                let (ex, ey) = (cx + cos * length, cy + sin * length);
                self.each(cx.min(ex) - width, cy.min(ey) - width, cx.max(ex) + width, cy.max(ey) + width, |x, y, px| {
                    let (dx, dy) = (x - cx, y - cy);
                    let along = (dx * cos + dy * sin) / length;
                    if along <= 0.0 || along >= 1.0 {
                        return;
                    }
                    let across = (dy * cos - dx * sin).abs() / (width * (0.25 + 0.75 * along));
                    if across < 1.0 {
                        add(px, color, (1.0 - across * across) * (1.0 - along) * (along * 6.0).min(1.0));
                    }
                });
            }
        }
    }
}


impl Canvas {
    pub fn new() -> Self {
        Self { pixels: Vec::new(), blur: Vec::new(), swap: Vec::new(), bytes: Vec::new() }
    }

    /// Splits the picture into bands and paints them side by side.
    fn bands(&mut self, frame: &Frame, threads: usize, paint: impl Fn(&mut Band) + Sync) {
        let (w, h) = frame.size();
        let rows = h.div_ceil(threads.max(1));
        std::thread::scope(|scope| {
            for (i, chunk) in self.pixels.chunks_mut(rows * w).enumerate() {
                let mut band = Band { w, from: i * rows, rows: chunk, scale: frame.scale, margin: frame.margin, window: frame.height };
                let paint = &paint;
                if i + 1 == threads { paint(&mut band) } else { scope.spawn(move || paint(&mut band)); }
            }
        });
    }

    /// Paints the scene inside the window, the glass over it, and `front` on top of everything.
    pub fn render(&mut self, frame: &Frame, scene: &Scene, front: &Scene, opacity: f32, threads: usize) {
        let (w, h) = frame.size();
        self.pixels.resize(w * h, [0.0; 4]);
        let s = frame.scale;
        let m = frame.margin * s;
        let (ww, wh, radius) = (frame.width * s, frame.height * s, frame.radius * s);
        self.bands(frame, threads, |band| {
            for op in &scene.ops {
                band.paint(op);
            }
        });
        if let Some(glass) = frame.glass {
            self.frost(frame, &glass, threads);
        }
        let border = premultiply(frame.border);
        self.bands(frame, threads, |band| {
            let (w, from) = (band.w, band.from);
            for (i, px) in band.rows.iter_mut().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5, (from + i / w) as f32 + 0.5);
                // Only the edge needs work.
                if x > m + radius && x < m + ww - radius && y > m + 2.0 && y < m + wh - 2.0 {
                    continue;
                }
                let inside = rounded(x, y, m, m, ww, wh, radius);
                let inner = rounded(x, y, m + 1.0, m + 1.0, ww - 2.0, wh - 2.0, radius - 1.0);
                let line = (inside - inner).max(0.0) * border[3];
                // A soft shadow, a little lower than the window.
                let (dx, dy) = ((m + radius - x).max(x - (m + ww - radius)).max(0.0), (m + radius + 5.0 * s - y).max(y - (m + wh - radius + 5.0 * s)).max(0.0));
                let far = clamp01(((dx * dx + dy * dy).sqrt() - radius) / (m * 0.75).max(1.0));
                let shadow = (1.0 - far) * (1.0 - far) * 0.38 * (1.0 - inside);
                for c in 0..3 {
                    px[c] = (px[c] * (1.0 - line) + frame.border_color(c) * line) * inside;
                }
                px[3] = inside + shadow;
            }
            for op in &front.ops {
                band.paint(op);
            }
        });
        self.pack(w, h, opacity);
    }

    /// Blurs what is behind the glass, then lays its colour over it.
    fn frost(&mut self, frame: &Frame, glass: &Glass, threads: usize) {
        const STEP: usize = 4;
        let (w, h) = frame.size();
        let (bw, bh) = (w.div_ceil(STEP), h.div_ceil(STEP));
        self.blur.clear();
        self.blur.resize(bw * bh, [0.0; 4]);
        self.swap.resize(bw * bh, [0.0; 4]);
        for y in 0..bh {
            for x in 0..bw {
                let mut sum = [0.0; 4];
                for (ox, oy) in [(0, 0), (2, 0), (0, 2), (2, 2)] {
                    let px = self.pixels[(y * STEP + oy).min(h - 1) * w + (x * STEP + ox).min(w - 1)];
                    for c in 0..4 {
                        sum[c] += px[c] * 0.25;
                    }
                }
                self.blur[y * bw + x] = sum;
            }
        }
        let radius = (2.2 * frame.scale).round().max(1.0) as i32;
        for _ in 0..2 {
            box_blur(&self.blur, &mut self.swap, bw, bh, radius, 1, 0);
            box_blur(&self.swap, &mut self.blur, bw, bh, radius, 0, 1);
        }
        let blur = std::mem::take(&mut self.blur);
        let s = frame.scale;
        let m = frame.margin * s;
        let (x, y, gw, gh, r) = (glass.x * s + m, glass.y * s + m, glass.w * s, glass.h * s, glass.radius * s);
        let (tint, edge) = (glass.color, glass.edge);
        self.bands(frame, threads, |band| {
            band.each(x - 1.0, y - 1.0, x + gw + 1.0, y + gh + 1.0, |px, py, out| {
                let inside = rounded(px, py, x, y, gw, gh, r);
                if inside <= 0.0 {
                    return;
                }
                let line = inside - rounded(px, py, x + 1.0, y + 1.0, gw - 2.0, gh - 2.0, r - 1.0);
                // Blend between the blurred spots.
                let (u, v) = ((px / STEP as f32 - 0.5).clamp(0.0, bw as f32 - 1.001), (py / STEP as f32 - 0.5).clamp(0.0, bh as f32 - 1.001));
                let (iu, iv) = (u as usize, v as usize);
                let (fu, fv) = (u - iu as f32, v - iv as f32);
                let at = |x: usize, y: usize| blur[y.min(bh - 1) * bw + x.min(bw - 1)];
                let (a, b, c, d) = (at(iu, iv), at(iu + 1, iv), at(iu, iv + 1), at(iu + 1, iv + 1));
                let tints = [tint.r, tint.g, tint.b];
                let edges = [edge.r, edge.g, edge.b];
                // The rim catches the light, most of all along the top.
                let shine = line * edge.a * (1.0 - 0.7 * clamp01((py - y) / gh));
                for i in 0..3 {
                    let behind = (a[i] * (1.0 - fu) + b[i] * fu) * (1.0 - fv) + (c[i] * (1.0 - fu) + d[i] * fu) * fv;
                    let glass = behind + (tints[i] - behind) * tint.a;
                    let glass = glass + (edges[i] - glass) * shine;
                    out[i] += (glass - out[i]) * inside;
                }
            });
        });
        self.blur = blur;
    }

    /// Turns the picture into bytes the way a texture wants them: bottom row first, opacity not multiplied in.
    fn pack(&mut self, w: usize, h: usize, opacity: f32) {
        self.bytes.resize(w * h * 4, 0);
        for (y, row) in self.bytes.chunks_exact_mut(w * 4).enumerate() {
            let from = &self.pixels[(h - 1 - y) * w..][..w];
            for (x, (out, px)) in row.chunks_exact_mut(4).zip(from).enumerate() {
                // A little noise hides the steps in smooth skies.
                let noise = ((x * 113 + y * 71 + x * y * 17) % 64) as f32 / 64.0;
                let a = clamp01(px[3]);
                let undo = if a > 0.003 { 255.0 / a } else { 0.0 };
                for i in 0..3 {
                    out[i] = (px[i] * undo + noise).clamp(0.0, 255.0) as u8;
                }
                out[3] = (a * opacity * 255.0 + 0.5) as u8;
            }
        }
    }
}

impl Frame {
    fn border_color(&self, channel: usize) -> f32 {
        [self.border.r, self.border.g, self.border.b][channel]
    }
}

fn box_blur(from: &[Px], to: &mut [Px], w: usize, h: usize, radius: i32, dx: i32, dy: i32) {
    let share = 1.0 / (radius * 2 + 1) as f32;
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0; 4];
            for k in -radius..=radius {
                let sx = (x as i32 + dx * k).clamp(0, w as i32 - 1) as usize;
                let sy = (y as i32 + dy * k).clamp(0, h as i32 - 1) as usize;
                let px = from[sy * w + sx];
                for c in 0..4 {
                    sum[c] += px[c] * share;
                }
            }
            to[y * w + x] = sum;
        }
    }
}
