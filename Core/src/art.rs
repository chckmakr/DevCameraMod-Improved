//! Every shape used in the scenes. All drawn in code, so there are no image files.

use crate::math::*;
use crate::raster::{Picture, Pictures};
use std::f32::consts::PI;
use std::sync::Arc;

type Pic = Arc<Picture>;
const CLEAR: Color = Color::CLEAR;

fn oval(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> bool {
    let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
    dx * dx + dy * dy <= 1.0
}

fn boxed(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32) -> bool {
    x >= left && x < right && y >= top && y < bottom
}

/// A line that can be thicker at one end than at the other.
#[allow(clippy::too_many_arguments)]
fn line(x: f32, y: f32, x1: f32, y1: f32, x2: f32, y2: f32, from: f32, to: f32) -> bool {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let t = clamp01(((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy));
    let (ox, oy) = (x - x1 - dx * t, y - y1 - dy * t);
    let half = from + (to - from) * t;
    ox * ox + oy * oy <= half * half
}

fn in_polygon(points: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut last = points[points.len() - 1];
    for &(xi, yi) in points {
        let (xj, yj) = last;
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        last = (xi, yi);
    }
    inside
}

/// Folds an angle into one slice of a shape that repeats around its middle.
fn fold(angle: f32, sector: f32) -> f32 {
    angle - (angle / sector).round() * sector
}

// ---- Shared

pub fn star(p: &mut Pictures) -> Pic {
    p.shape("star", 26.0, |x, y| {
        let sector = PI * 2.0 / 5.0;
        let angle = fold(x.atan2(y), sector).abs();
        let r = x.hypot(y);
        // The edge runs from the point at (0, 1) to the notch between two points.
        let (nx, ny) = (0.42 * (sector / 2.0).sin(), 0.42 * (sector / 2.0).cos());
        nx * (r * angle.cos() - 1.0) - (ny - 1.0) * r * angle.sin() <= 0.0
    })
}

pub fn cloud(p: &mut Pictures) -> Pic {
    p.of("cloud", 100.0, 38.0, |x, y| {
        let inside = y < 34.0 && (oval(x, y, 22.0, 25.0, 18.0, 11.0) || oval(x, y, 43.0, 18.0, 19.0, 17.0) || oval(x, y, 65.0, 22.0, 16.0, 14.0) || oval(x, y, 81.0, 27.0, 15.0, 9.0));
        if inside { Color::WHITE.alpha(1.0 - 0.55 * y / 34.0) } else { CLEAR }
    })
}

// ---- Top edge

/// How far the garland hangs down at a spot along the window.
pub fn cord_height(x: f32, width: f32) -> f32 {
    let t = x / width * 5.0 % 1.0;
    4.0 + 36.0 * t * (1.0 - t)
}

pub fn cord(p: &mut Pictures, width: f32) -> Pic {
    p.of("cord", width, 16.0, |x, y| if x > 3.0 && x < width - 3.0 && (y - cord_height(x, width)).abs() < 0.75 { Color::WHITE } else { CLEAR })
}

/// Snow lying on an edge. Used on the window and on the glass.
fn snow_ledge(p: &mut Pictures, name: &'static str, width: f32) -> Pic {
    p.of(name, width, 20.0, |x, y| {
        let edge = x.min(width - x);
        let round = if edge < 9.0 { 1.0 - (1.0 - (9.0 - edge) * (9.0 - edge) / 81.0).max(0.0).sqrt() } else { 0.0 };
        let top = 3.5 + 2.0 * (x / 37.0).sin() + 1.2 * (x / 13.0 + 1.0).sin() + round * 6.0;
        let under = 11.5 + 2.4 * (x / 21.0 + 2.0).sin() + 1.8 * (x / 8.3).sin() - round * 4.0;
        if y > top && y < under { Color::WHITE.lerp(rgb(0xB8D4E4), clamp01((y - top) / (under - top) * 1.4 - 0.5)) } else { CLEAR }
    })
}

pub fn snow_cap(p: &mut Pictures, width: f32) -> Pic {
    snow_ledge(p, "snowcap", width)
}

pub fn snow_shelf(p: &mut Pictures, width: f32) -> Pic {
    snow_ledge(p, "snowshelf", width)
}

pub fn icicles(p: &mut Pictures, width: f32) -> Pic {
    p.of("icicles", width, 30.0, |x, y| {
        if x < 12.0 || x > width - 12.0 {
            return CLEAR;
        }
        let index = (x / 13.0) as i32;
        let length = 7.0 + random(index, 12) * 20.0;
        let half = 3.8 * (1.0 - y / length);
        let off = x - (index as f32 + 0.5) * 13.0;
        if half > 0.0 && off.abs() < half { rgb(0xF2FAFF).lerp(rgb(0x8FC4E8), 0.5 + off / (half * 2.0)) } else { CLEAR }
    })
}

/// Frost ferns growing in from a corner.
pub fn frost_corner(p: &mut Pictures) -> Pic {
    p.of("frost", 120.0, 120.0, |x, y| {
        let r = x.hypot(y);
        let angle = y.atan2(x);
        let stem = fold(angle, PI / 14.0).abs() * r;
        let feather = ((r * 0.55 + stem * 1.3) % 5.0 - 2.5).abs();
        let reach = 74.0 + 34.0 * (angle * 7.0).sin().abs() + 8.0 * (angle * 23.0).sin();
        let solid = if stem < 0.8 || (feather < 0.55 && stem < 6.0) { 0.75 } else { 0.18 };
        Color::WHITE.alpha(solid * clamp01((reach - r) / 46.0))
    })
}

pub fn bulb(p: &mut Pictures) -> Pic {
    p.shape("bulb", 14.0, |x, y| {
        let t = (1.0 - y) / 2.0; // 0 at the socket, 1 at the tip
        t > 0.2 && x.abs() < 0.62 * (PI * ((t - 0.2) / 0.8).powf(0.75)).sin().max(0.0).sqrt()
    })
}

pub fn socket(p: &mut Pictures) -> Pic {
    p.shape("socket", 14.0, |x, y| y > 0.5 && x.abs() < 0.3)
}

pub fn pennant(p: &mut Pictures) -> Pic {
    p.shape("pennant", 16.0, |x, y| x.abs() < (y + 1.0) * 0.42)
}

pub fn web(p: &mut Pictures) -> Pic {
    p.of("web", 72.0, 72.0, |x, y| {
        // Centred on the top right corner.
        let dx = 72.0 - x;
        let r = dx.hypot(y);
        let angle = y.atan2(dx) / (PI / 2.0) * 4.0;
        let between = angle - angle.floor();
        let thread = between.min(1.0 - between) / 4.0 * (PI / 2.0) * r;
        let ring = r + 9.0 * between * (1.0 - between) * r / 40.0;
        let near = fold(ring, 13.0).abs();
        if r < 70.0 && r > 3.0 && (thread < 0.5 || (near < 0.5 && ring > 10.0 && ring < 68.0)) { Color::WHITE } else { CLEAR }
    })
}

// ---- Christmas and winter

pub fn flake(p: &mut Pictures) -> Pic {
    let barb = |x: f32, y: f32| {
        let t = x * 0.5 + y * 0.866;
        t > 0.0 && t < 0.27 && (x * 0.866 - y * 0.5).abs() < 0.06
    };
    p.shape("flake", 16.0, move |x, y| {
        let angle = fold(y.atan2(x), PI / 3.0);
        let r = x.hypot(y);
        let (along, across) = (r * angle.cos(), (r * angle.sin()).abs());
        (along <= 0.96 && across < 0.075) || barb(along - 0.36, across) || barb(along - 0.64, across)
    })
}

/// Top, height and half width of each row of branches, from the top down.
pub const BOUGHS: [[f32; 3]; 5] = [[8.0, 48.0, 23.0], [32.0, 56.0, 33.0], [64.0, 60.0, 43.0], [100.0, 62.0, 52.0], [136.0, 60.0, 60.0]];

/// A big fir with snow on its branches.
pub fn big_pine(p: &mut Pictures) -> Pic {
    p.of("bigpine", 128.0, 212.0, |x, y| {
        let dx = x - 64.0;
        for (i, [top, height, half]) in BOUGHS.into_iter().enumerate() {
            let i = i as f32;
            let t = (y - top) / height;
            if !(0.0..=1.1).contains(&t) || dx.abs() > half * (0.06 + 0.94 * t.powf(1.15)) {
                continue;
            }
            let edge = top + height - 5.0 * (x / 6.5 + i).sin().abs() + 5.0 * (dx / half) * (dx / half) - 3.0;
            if y > edge {
                continue;
            }
            if edge - y < 4.0 + 2.5 * (x / 4.3 + i * 2.0).sin() {
                return rgb(0xF4FAFC).lerp(rgb(0xB9D2DC), 0.5 + dx / half * 0.5);
            }
            // Dark under the row above, lighter towards the tips and on the left.
            return rgb(0x123C2B).lerp(rgb(0x2F7D55), t * 0.9 - dx / half * 0.22 + 0.05 * (x * 1.7 + y * 0.6).sin());
        }
        if boxed(x, y, 57.0, 186.0, 71.0, 212.0) { rgb(0x6B4730).lerp(rgb(0x3D2719), (x - 57.0) / 14.0) } else { CLEAR }
    })
}

pub fn presents(p: &mut Pictures) -> Pic {
    let gift = |x: f32, y: f32, paper: Color, ribbon: Color| {
        if x.abs() < 2.4 {
            ribbon
        } else if y < 6.0 {
            paper.lerp(Color::WHITE, 0.16)
        } else if y < 7.4 {
            paper.lerp(Color::BLACK, 0.35)
        } else {
            paper.lerp(Color::BLACK, 0.08 + clamp01(x / 60.0))
        }
    };
    let bow = |x: f32, y: f32| oval(x.abs(), y, 5.0, -3.4, 5.0, 3.2) && !oval(x.abs(), y, 5.4, -3.4, 2.2, 1.1);
    p.of("presents", 62.0, 38.0, move |x, y| {
        if boxed(x, y, 2.0, 14.0, 32.0, 38.0) {
            gift(x - 17.0, y - 14.0, rgb(0xC9343C), rgb(0xFFD678))
        } else if boxed(x, y, 34.0, 20.0, 60.0, 38.0) {
            gift(x - 47.0, y - 20.0, rgb(0x3F7FD0), rgb(0xF4F7F2))
        } else if bow(x - 17.0, y - 14.0) {
            rgb(0xFFD678)
        } else if bow(x - 47.0, y - 20.0) {
            rgb(0xF4F7F2)
        } else {
            CLEAR
        }
    })
}

/// Snowy cabin. The light from its windows is drawn separately so it can flicker.
pub fn cabin(p: &mut Pictures) -> Pic {
    p.of("cabin", 78.0, 62.0, |x, y| {
        let roof = 14.0 + (x - 39.0).abs() * 0.62;
        if y > roof - 5.0 - (x / 5.0).sin() && y < roof + 1.5 && x > 3.0 && x < 75.0 {
            return Color::WHITE.lerp(rgb(0xBCD3DF), x / 78.0);
        }
        if y >= roof && y < roof + 5.0 && x > 4.0 && x < 74.0 {
            return rgb(0x4A2E22);
        }
        if boxed(x, y, 55.0, 6.0, 64.0, 26.0) && y < roof {
            return if y < 9.0 { Color::WHITE } else { rgb(0x7A4A3B) };
        }
        if y < roof || !boxed(x, y, 11.0, 14.0, 67.0, 62.0) {
            return CLEAR;
        }
        if boxed(x, y, 33.0, 40.0, 45.0, 62.0) {
            return if oval(x, y, 42.5, 51.0, 1.2, 1.2) { rgb(0xFFD678) } else { rgb(0x8E2A2E) };
        }
        let window = (x - 22.0).abs().min((x - 56.0).abs());
        if window < 6.5 && y > 37.0 && y < 51.0 {
            let frame = !(0.6..=5.0).contains(&window) || !(38.5..=49.5).contains(&y) || (y - 44.0).abs() < 0.6;
            return if frame { rgb(0x4A2E22) } else { rgb(0xFFCF70) };
        }
        if y % 6.0 < 1.0 { rgb(0x54342A) } else { rgb(0x8A5A41).lerp(rgb(0x6A4231), (x - 11.0) / 56.0) }
    })
}

/// Three reindeer pulling a sleigh to the right.
pub fn sleigh(p: &mut Pictures) -> Pic {
    p.of("sleigh", 150.0, 32.0, |x, y| {
        let deer = (0..3).any(|i| {
            let d = x - 52.0 - i as f32 * 30.0;
            d > -6.0
                && d < 28.0
                && (oval(d, y, 8.0, 16.0, 7.5, 3.8)
                    || line(d, y, 13.0, 14.0, 17.0, 7.0, 2.0, 1.4)
                    || oval(d, y, 19.5, 7.0, 3.4, 1.9)
                    || line(d, y, 17.0, 5.0, 14.0, 0.5, 0.7, 0.5)
                    || line(d, y, 15.5, 3.0, 18.5, 0.5, 0.5, 0.5)
                    || line(d, y, 3.0, 18.0, -2.0, 25.0, 1.2, 0.7)
                    || line(d, y, 5.0, 18.0, 3.0, 27.0, 1.2, 0.7)
                    || line(d, y, 12.0, 18.0, 17.0, 25.0, 1.2, 0.7)
                    || line(d, y, 13.0, 17.0, 20.0, 21.0, 1.2, 0.7))
        });
        let sleigh = line(x, y, 34.0, 14.0, 122.0, 14.0, 0.45, 0.45)
            || (oval(x, y, 21.0, 15.0, 15.0, 9.0) && y > 14.0)
            || line(x, y, 8.0, 17.0, 5.0, 6.0, 2.4, 1.2)
            || line(x, y, 3.0, 28.0, 36.0, 28.0, 0.9, 0.9)
            || line(x, y, 36.0, 28.0, 40.0, 23.0, 0.9, 0.7)
            || line(x, y, 13.0, 23.0, 13.0, 28.0, 0.7, 0.7)
            || line(x, y, 29.0, 23.0, 29.0, 28.0, 0.7, 0.7)
            || oval(x, y, 12.0, 10.0, 6.0, 6.5)
            || oval(x, y, 24.0, 11.0, 4.5, 5.0)
            || oval(x, y, 25.0, 5.5, 2.6, 2.6)
            || line(x, y, 25.0, 3.5, 20.0, 1.0, 2.2, 0.7);
        if deer || sleigh { Color::WHITE } else { CLEAR }
    })
}

pub fn snowman(p: &mut Pictures) -> Pic {
    p.of("snowman", 56.0, 72.0, |x, y| {
        let coal = rgb(0x26313F);
        if boxed(x, y, 20.0, 0.0, 37.0, 11.0) || boxed(x, y, 15.0, 10.0, 42.0, 13.0) {
            return if y > 7.0 && y < 10.0 { rgb(0xD0414A) } else { coal };
        }
        if line(x, y, 28.0, 21.0, 38.0, 23.0, 1.7, 0.4) {
            return rgb(0xF08A3C);
        }
        if oval(x, y, 24.5, 18.0, 1.3, 1.5) || oval(x, y, 32.0, 18.0, 1.3, 1.5) || oval(x, y, 28.5, 38.0, 1.2, 1.2) || oval(x, y, 28.5, 44.0, 1.2, 1.2) {
            return coal;
        }
        if line(x, y, 19.0, 28.0, 37.0, 28.0, 2.4, 2.4) || line(x, y, 35.0, 29.0, 38.0, 41.0, 2.4, 2.6) {
            return if (x + y) % 6.0 < 2.0 { rgb(0xF2F2F2) } else { rgb(0xD0414A) };
        }
        for (cy, rx, ry) in [(20.0, 10.0, 9.5), (38.0, 13.5, 12.5), (59.0, 18.0, 15.0)] {
            if oval(x, y, 28.0, cy, rx, ry) {
                return rgb(0xFDFEFF).lerp(rgb(0xA9C6E0), 0.3 + (x - 28.0) / rx * 0.6);
            }
        }
        let arms = line(x, y, 16.0, 36.0, 3.0, 27.0, 1.1, 0.7) || line(x, y, 7.0, 30.0, 3.0, 32.0, 0.7, 0.5) || line(x, y, 40.0, 36.0, 53.0, 28.0, 1.1, 0.7) || line(x, y, 49.0, 31.0, 53.0, 33.0, 0.7, 0.5);
        if arms { rgb(0x5A4034) } else { CLEAR }
    })
}

// ---- Spring and Easter

/// A leafy tree made of round clumps: x, y, radius and brightness each.
fn leafy_tree(p: &mut Pictures, name: &'static str, seed: i32, light: Color, middle: Color, dark: Color, bark: Color) -> Pic {
    let clumps: Vec<[f32; 4]> = (0..34)
        .map(|i| {
            let angle = i as f32 * 2.4;
            let far = ((i as f32 + 0.5) / 34.0).sqrt();
            [66.0 + angle.cos() * 46.0 * far, 62.0 + angle.sin() * 42.0 * far, 13.0 + random(i, seed) * 7.0, random(i, seed + 1)]
        })
        .collect();
    p.of(name, 132.0, 236.0, move |x, y| {
        if y < 126.0 {
            for (i, &[cx, cy, r, shade]) in clumps.iter().enumerate() {
                let (dx, dy) = (x - cx, y - cy);
                let far = dx.hypot(dy);
                if far > r + 1.3 {
                    continue;
                }
                // The wavy edge only has to be worked out close to it.
                if far < r - 1.3 || far < r + (dy.atan2(dx) * 7.0 + i as f32 * 4.0).sin() * 1.3 {
                    let lit = clamp01(0.55 - (dx + dy * 1.4) / r * 0.3 - (cy - 62.0) / 130.0 + (shade - 0.5) * 0.35);
                    return if lit < 0.5 { dark.lerp(middle, lit * 2.0) } else { middle.lerp(light, lit * 2.0 - 1.0) };
                }
            }
        }
        let wood = line(x, y, 62.0, 236.0, 68.0, 120.0, 9.0, 5.0)
            || line(x, y, 67.0, 150.0, 36.0, 92.0, 4.0, 2.0)
            || line(x, y, 68.0, 135.0, 98.0, 88.0, 4.0, 2.0)
            || line(x, y, 62.0, 230.0, 46.0, 236.0, 6.0, 2.0)
            || line(x, y, 62.0, 230.0, 80.0, 236.0, 6.0, 2.0);
        if wood { bark.lerp(Color::BLACK, (x - 58.0) / 34.0 + 0.06 * (y * 0.9 + x).sin()) } else { CLEAR }
    })
}

pub fn blossom_tree(p: &mut Pictures) -> Pic {
    leafy_tree(p, "blossom", 3, rgb(0xFFE6EE), rgb(0xF7AFC8), rgb(0xDB7FA3), rgb(0x8A6152))
}

pub fn maple_tree(p: &mut Pictures) -> Pic {
    leafy_tree(p, "maple", 8, rgb(0xFFC24D), rgb(0xE8762E), rgb(0xA93A25), rgb(0x5E3F2D))
}

pub fn petal(p: &mut Pictures) -> Pic {
    p.shape("petal", 12.0, |x, y| {
        let t = (y + 1.0) / 2.0;
        x.abs() < 0.62 * (PI * t.powf(1.5)).sin() && !(t > 0.86 && x.abs() < (t - 0.86) * 1.2)
    })
}

pub fn flower(p: &mut Pictures) -> Pic {
    p.shape("flower", 15.0, |x, y| x.hypot(y) < 0.5 + 0.46 * (x.atan2(y) * 2.5).cos().abs())
}

pub fn tulip(p: &mut Pictures) -> Pic {
    p.shape("tulip", 15.0, |x, y| y > -0.9 && y < 0.85 - 0.42 * ((x + 0.31) * 5.0).sin().abs() && x.abs() < 0.62 * clamp01((y + 0.95) * 1.3).sqrt())
}

pub fn butterfly(p: &mut Pictures) -> Pic {
    p.of("butterfly", 20.0, 18.0, |x, y| {
        let ax = (x - 10.0).abs();
        if oval(ax, y, 0.0, 9.0, 0.9, 5.0) || line(ax, y, 0.0, 5.0, 2.5, 1.0, 0.35, 0.35) {
            rgb(0x4A3B4A)
        } else if oval(ax, y, 5.4, 6.0, 4.4, 4.6) || oval(ax, y, 4.4, 12.4, 3.2, 3.8) {
            if oval(ax, y, 5.8, 5.6, 1.6, 1.8) { Color::WHITE.alpha(0.9) } else { rgb(0xEDEDED) }
        } else {
            CLEAR
        }
    })
}

pub fn bunny(p: &mut Pictures) -> Pic {
    p.of("bunny", 42.0, 40.0, |x, y| {
        if oval(x, y, 33.0, 20.0, 1.1, 1.4) {
            return rgb(0x3A2B3C);
        }
        if oval(x, y, 38.4, 22.6, 1.2, 0.9) || line(x, y, 27.0, 14.0, 23.5, 4.0, 1.1, 1.0) || line(x, y, 31.0, 13.0, 30.5, 3.0, 1.1, 1.0) {
            return rgb(0xF2A0B8);
        }
        let body = oval(x, y, 18.0, 29.0, 13.0, 10.0)
            || oval(x, y, 31.5, 21.0, 7.5, 6.6)
            || oval(x, y, 4.5, 27.0, 4.0, 4.0)
            || oval(x, y, 13.0, 36.5, 8.0, 3.0)
            || oval(x, y, 29.0, 37.0, 4.5, 2.4)
            || line(x, y, 28.0, 30.0, 29.0, 36.0, 3.0, 2.4)
            || line(x, y, 28.0, 17.0, 23.0, 3.5, 2.5, 2.2)
            || line(x, y, 31.0, 16.0, 30.5, 2.5, 2.5, 2.2);
        if body { Color::WHITE.lerp(rgb(0xC9BCDD), (y - 14.0) / 30.0) } else { CLEAR }
    })
}

pub fn egg(p: &mut Pictures, kind: usize) -> Pic {
    const COLORS: [[u32; 3]; 3] = [[0xF5B6D7, 0xFFF4FA, 0xB07BE0], [0x8EDCC0, 0xFFF7D6, 0x4FA9C9], [0xFFD98A, 0xFFFFFF, 0xF08FA8]];
    p.of(["egg0", "egg1", "egg2"][kind], 22.0, 28.0, move |x, y| {
        let dy = (y - 16.0) / if y < 16.0 { 15.5 } else { 11.5 };
        let dx = (x - 11.0) / 10.5;
        if dx * dx + dy * dy > 1.0 {
            return CLEAR;
        }
        let zigzag = (x % 5.0 - 2.5).abs();
        let part = match kind {
            0 if (y - 14.0 - zigzag).abs() < 1.6 => 2,
            0 if (y - 20.0).abs() < 1.3 || (y - 9.0).abs() < 1.3 => 1,
            1 if (y / 5.0) as i32 % 2 == 0 => 1,
            1 if y % 10.0 > 6.5 && y % 10.0 < 8.5 => 2,
            2 if oval((x + ((y / 7.0) as i32 % 2) as f32 * 3.5) % 7.0, y % 7.0, 3.5, 3.5, 1.8, 1.8) => 2,
            _ => 0,
        };
        rgb(COLORS[kind][part]).lerp(rgb(0x4B3670), (dx + dy) * 0.22)
    })
}

// ---- Summer

pub fn palm(p: &mut Pictures) -> Pic {
    p.of("palm", 96.0, 230.0, |x, y| {
        let t = y / 230.0;
        let centre = 62.0 - 34.0 * t * t;
        let half = 4.0 + 4.5 * t;
        if (x - centre).abs() > half {
            return CLEAR;
        }
        let across = (x - centre) / half;
        let ring = (y + across * across * 3.0) % 9.0;
        rgb(if ring < 2.0 { 0x6E4A34 } else { 0xB98A5C }).lerp(rgb(0x4B2F28), across * 0.5 + 0.3)
    })
}

pub fn frond(p: &mut Pictures) -> Pic {
    p.of("frond", 84.0, 56.0, |x, y| {
        let t = x / 84.0;
        let spine = 26.0 - 58.0 * t * (1.0 - t) + 14.0 * t * t;
        let leaf = 21.0 * (PI * clamp01(t * 0.92 + 0.08)).sin().max(0.0).powf(0.7) * (0.62 + 0.38 * (x % 5.0) / 5.0);
        if (y - spine).abs() < 1.1 {
            rgb(0x9CCB6A)
        } else if y > spine - leaf * 0.25 && y < spine + leaf {
            rgb(0x55A85B).lerp(rgb(0x1E5B4C), (y - spine) / 20.0 + 0.1)
        } else {
            CLEAR
        }
    })
}

pub fn coconut(p: &mut Pictures) -> Pic {
    p.of("coconut", 11.0, 11.0, |x, y| if oval(x, y, 5.5, 5.5, 5.2, 5.2) { rgb(0x9A6A45).lerp(rgb(0x4A2E22), (x + y) / 20.0) } else { CLEAR })
}

pub fn wave(p: &mut Pictures) -> Pic {
    p.tile("wave", 58.0, 10.0, |x, y| {
        let crest = 4.0 + 3.0 * (x / 58.0 * 2.0 * PI).sin();
        if y < crest { CLEAR } else if y < crest + 1.5 { Color::WHITE } else { rgb(0xD1D1D1) }
    })
}

pub fn boat(p: &mut Pictures) -> Pic {
    p.of("boat", 48.0, 54.0, |x, y| {
        if y > 42.0 && y < 52.0 && x > 5.0 + (y - 42.0) * 0.8 && x < 45.0 - (y - 42.0) * 0.9 {
            rgb(if y < 44.5 { 0xFFFFFF } else { 0xD9534A })
        } else if boxed(x, y, 23.4, 2.0, 25.0, 42.0) {
            rgb(0x5B3B30)
        } else if x > 26.0 && y < 39.0 && y > 5.0 + (x - 26.0) * 2.0 {
            rgb(0xFFFDF4).lerp(rgb(0xFFD9A8), (x - 26.0) / 18.0)
        } else if x < 22.4 && y < 39.0 && y > 10.0 + (22.4 - x) * 2.3 {
            rgb(0xFFE7C4)
        } else {
            CLEAR
        }
    })
}

pub fn crab(p: &mut Pictures) -> Pic {
    p.of("crab", 34.0, 22.0, |x, y| {
        let ax = (x - 17.0).abs();
        if oval(ax, y, 3.2, 5.0, 1.0, 1.0) {
            return rgb(0x2B1B1B);
        }
        if oval(ax, y, 3.2, 5.0, 1.9, 2.0) {
            return Color::WHITE;
        }
        let body = oval(ax, y, 0.0, 13.0, 9.0, 6.0)
            || line(ax, y, 3.0, 6.0, 3.0, 10.0, 0.7, 0.7)
            || line(ax, y, 7.0, 11.0, 12.5, 7.0, 1.1, 1.1)
            || (oval(ax, y, 13.2, 4.6, 3.3, 3.4) && (ax - 13.4).abs() >= (4.0 - y) * 0.45)
            || line(ax, y, 7.0, 15.0, 12.0, 20.0, 0.9, 0.6)
            || line(ax, y, 5.0, 16.0, 8.0, 21.0, 0.9, 0.6)
            || line(ax, y, 8.0, 13.0, 14.0, 16.0, 0.9, 0.6);
        if body { rgb(0xFF8A66).lerp(rgb(0xC9403C), (y - 5.0) / 14.0) } else { CLEAR }
    })
}

pub fn dolphin(p: &mut Pictures) -> Pic {
    p.of("dolphin", 60.0, 30.0, |x, y| {
        let t = (x - 6.0) / 48.0;
        let spine = 17.0 - 9.0 * (PI * clamp01(t)).sin();
        let half = 6.4 * (PI * clamp01(t * 0.9 + 0.06)).sin().max(0.0).powf(0.75);
        let body = (0.0..=1.0).contains(&t) && (y - spine).abs() < half;
        let fin = line(x, y, 28.0, 9.0, 24.0, 1.0, 3.4, 0.4) || line(x, y, 35.0, 12.0, 31.0, 21.0, 2.4, 0.5);
        let tail = line(x, y, 8.0, 16.0, 1.0, 11.0, 1.8, 0.6) || line(x, y, 8.0, 16.0, 2.0, 22.0, 1.8, 0.6);
        let nose = line(x, y, 50.0, 14.0, 58.0, 17.0, 2.0, 0.9);
        if oval(x, y, 48.0, 12.0, 0.9, 0.9) {
            rgb(0x122532)
        } else if body || fin || tail || nose {
            if body && y > spine + half * 0.35 { rgb(0xCFE3EA) } else { rgb(0x6C95AC).lerp(rgb(0x3C6078), (y - 4.0) / 18.0) }
        } else {
            CLEAR
        }
    })
}

/// A bird far away, seen from the front.
pub fn bird(p: &mut Pictures) -> Pic {
    p.shape("bird", 20.0, |x, y| {
        let ax = x.abs();
        let wing = 0.42 * ((ax * 1.15).min(1.0) * PI).sin() - 0.1;
        (y - wing).abs() < 0.13 * (1.05 - ax)
    })
}

// ---- Autumn

pub fn leaf(p: &mut Pictures) -> Pic {
    p.shape("leaf", 18.0, |x, y| {
        if y < -0.6 {
            return x.abs() < 0.06; // stem
        }
        let t = (y + 0.6) / 1.6;
        let tooth = 0.07 * (t * PI * 5.0).sin().abs();
        x.abs() < 0.58 * (PI * t.powf(0.8)).sin().max(0.0).powf(0.9) - tooth && !(x.abs() < 0.035 && t < 0.75)
    })
}

pub fn mushroom(p: &mut Pictures) -> Pic {
    p.of("mushroom", 26.0, 26.0, |x, y| {
        if y < 13.0 && oval(x, y, 13.0, 13.0, 12.0, 11.5) {
            let spot = oval(x, y, 9.0, 7.0, 2.0, 1.7) || oval(x, y, 16.0, 5.0, 1.7, 1.4) || oval(x, y, 20.0, 10.0, 1.7, 1.5) || oval(x, y, 13.0, 10.6, 1.5, 1.2);
            return if spot { rgb(0xFFF1DC) } else { rgb(0xE8543B).lerp(rgb(0x9C2A24), x / 26.0) };
        }
        if y >= 12.0 && (x - 13.0).abs() < 3.0 + (y - 12.0) * 0.12 { rgb(0xFFF1DC).lerp(rgb(0xC9A98C), (x - 9.0) / 9.0) } else { CLEAR }
    })
}

// ---- Halloween

pub fn moon(p: &mut Pictures) -> Pic {
    p.of("moon", 92.0, 92.0, |x, y| {
        let r = (x - 46.0).hypot(y - 46.0) / 45.0;
        if r > 1.0 {
            return CLEAR;
        }
        let crater = oval(x, y, 30.0, 34.0, 9.0, 8.0) || oval(x, y, 58.0, 26.0, 6.0, 5.0) || oval(x, y, 62.0, 56.0, 11.0, 10.0) || oval(x, y, 36.0, 64.0, 6.0, 5.5) || oval(x, y, 20.0, 53.0, 4.0, 4.0);
        rgb(if crater { 0xEBCB8E } else { 0xFFF0C4 }).lerp(rgb(0xE59A5A), r * r * r * 0.55)
    })
}

/// The branches of the bare tree, grown from a fixed seed.
fn branches() -> Vec<[f32; 6]> {
    #[allow(clippy::too_many_arguments)]
    fn grow(all: &mut Vec<[f32; 6]>, x: f32, y: f32, angle: f32, length: f32, thick: f32, depth: i32, id: i32) {
        let turn = angle + (random(id, 21) - 0.5) * 16.0;
        let (sin, cos) = turn.to_radians().sin_cos();
        let (x2, y2, end) = (x + cos * length, y + sin * length, thick * 0.66);
        all.push([x, y, x2, y2, thick, end]);
        if depth < 5 {
            let spread = 24.0 + random(id, 22) * 16.0;
            grow(all, x2, y2, turn - spread, length * (0.68 + random(id, 23) * 0.12), end, depth + 1, id * 2);
            grow(all, x2, y2, turn + spread, length * (0.66 + random(id, 24) * 0.12), end, depth + 1, id * 2 + 1);
        }
    }
    let mut all = Vec::new();
    grow(&mut all, 62.0, 236.0, -86.0, 62.0, 9.5, 0, 1);
    // Squeeze it sideways so no twig is cut off by the picture's edge.
    let widest = all.iter().map(|b| (b[2] - 62.0).abs() / 58.0).fold(1.0, f32::max);
    for branch in &mut all {
        branch[0] = 62.0 + (branch[0] - 62.0) / widest;
        branch[2] = 62.0 + (branch[2] - 62.0) / widest;
    }
    all.push([62.0, 226.0, 40.0, 236.0, 6.0, 1.5]);
    all.push([62.0, 226.0, 86.0, 236.0, 6.0, 1.5]);
    all
}

pub fn bare_tree(p: &mut Pictures) -> Pic {
    let branches = branches();
    p.of("baretree", 132.0, 236.0, move |x, y| {
        let hit = branches.iter().any(|&[x1, y1, x2, y2, from, to]| {
            x >= x1.min(x2) - from && x <= x1.max(x2) + from && y >= y1.min(y2) - from && y <= y1.max(y2) + from && line(x, y, x1, y1, x2, y2, from, to)
        });
        if hit { rgb(0x1A1026).lerp(rgb(0x0C0714), (x - 40.0) / 60.0) } else { CLEAR }
    })
}

pub fn house(p: &mut Pictures) -> Pic {
    p.of("house", 104.0, 112.0, |x, y| {
        let roof = rgb(0x120B1D);
        // Three pointed roofs: the tall tower, the middle and the right wing.
        if (y < 34.0 && (x - 28.0).abs() < (y - 2.0) * 0.5)
            || (y > 30.0 && y < 56.0 && (x - 58.0).abs() < (y - 30.0) * 0.95 + 1.0 && x > 38.0)
            || (y > 48.0 && y < 68.0 && (x - 86.0).abs() < (y - 48.0) * 0.8)
            || boxed(x, y, 70.0, 34.0, 76.0, 50.0)
        {
            return roof;
        }
        let lit = oval(x, y, 28.0, 44.0, 3.6, 5.5)
            || boxed(x, y, 23.0, 66.0, 33.0, 80.0)
            || boxed(x, y, 50.0, 60.0, 57.0, 72.0)
            || boxed(x, y, 61.0, 60.0, 68.0, 72.0)
            || oval(x, y, 58.0, 47.0, 3.0, 3.0)
            || boxed(x, y, 82.0, 78.0, 91.0, 91.0);
        if lit {
            let bar = (x - 28.0).abs() < 0.6 || (x - 86.5).abs() < 0.6 || (y - 73.0).abs() < 0.6 || (y - 66.0).abs() < 0.6 || (y - 84.0).abs() < 0.6;
            return if bar { roof } else { rgb(0xFFB347) };
        }
        if y > 90.0 && (oval(x, y, 59.0, 97.0, 7.0, 8.0) || boxed(x, y, 52.0, 97.0, 66.0, 112.0)) {
            return rgb(0x0D0716);
        }
        if boxed(x, y, 16.0, 34.0, 40.0, 112.0) || boxed(x, y, 40.0, 54.0, 76.0, 112.0) || boxed(x, y, 74.0, 66.0, 98.0, 112.0) {
            rgb(0x2B1D3F).lerp(rgb(0x1A1129), x / 104.0)
        } else {
            CLEAR
        }
    })
}

pub fn bat(p: &mut Pictures) -> Pic {
    const OUTLINE: [(f32, f32); 13] = [
        (0.0, 0.14),
        (0.07, 0.34),
        (0.12, 0.2),
        (0.18, 0.12),
        (0.42, 0.42),
        (0.98, 0.36),
        (0.86, 0.1),
        (0.8, -0.16),
        (0.62, -0.02),
        (0.48, -0.24),
        (0.32, -0.08),
        (0.14, -0.24),
        (0.0, -0.42),
    ];
    p.shape("bat", 30.0, |x, y| in_polygon(&OUTLINE, x.abs(), y))
}

pub fn pumpkin(p: &mut Pictures) -> Pic {
    p.of("pumpkin", 48.0, 48.0, |px, py| {
        let (x, y) = (px / 24.0 - 1.0, 1.0 - py / 24.0);
        if y > 0.42 && y < 0.88 && (x - (y - 0.44) * 0.3).abs() < 0.11 {
            return rgb(0x6E9A42);
        }
        // The middle segment is in front of the ones beside it.
        for (centre, rx, ry) in [(0.0, 0.36, 0.74), (-0.42, 0.54, 0.68), (0.42, 0.54, 0.68)] {
            let r = ((x - centre) / rx).powi(2) + ((y + 0.2) / ry).powi(2);
            if r <= 1.0 {
                return rgb(0xF58A2E).lerp(rgb(0x9A3D12), r * 0.55 + x * 0.25 - y * 0.2);
            }
        }
        CLEAR
    })
}

pub fn pumpkin_face(p: &mut Pictures) -> Pic {
    p.shape("face", 48.0, |x, y| {
        let ax = x.abs();
        let eye = y > -0.08 && y < 0.24 && (ax - 0.36).abs() < (0.24 - y) * 0.6;
        let smile = -0.42 + x * x * 0.5;
        let mouth = ax < 0.6 && y < smile + 0.13 && y > smile - 0.13 + ax * 0.2;
        eye || (mouth && !((ax - 0.2).abs() < 0.07 && y > smile))
    })
}

pub fn grave(p: &mut Pictures) -> Pic {
    p.of("grave", 26.0, 34.0, |x, y| {
        if !(oval(x, y, 13.0, 13.0, 11.0, 12.0) || boxed(x, y, 2.0, 13.0, 24.0, 34.0)) {
            return CLEAR;
        }
        let cross = boxed(x, y, 11.8, 7.0, 14.2, 20.0) || boxed(x, y, 8.0, 10.5, 18.0, 12.8);
        if cross { rgb(0x352A49) } else { rgb(0x8578A3).lerp(rgb(0x4B3E66), x / 26.0) }
    })
}

pub fn ghost(p: &mut Pictures) -> Pic {
    p.of("ghost", 34.0, 44.0, |x, y| {
        if oval(x, y, 12.5, 15.0, 2.1, 3.0) || oval(x, y, 21.5, 15.0, 2.1, 3.0) || oval(x, y, 17.0, 23.0, 2.4, 3.2) {
            return rgb(0x2A1D40);
        }
        let inside = oval(x, y, 17.0, 16.0, 13.0, 15.0) || (y > 16.0 && y < 39.0 + 3.0 * (x * 0.72).sin() && (x - 17.0).abs() < 13.0 + (y - 16.0) * 0.09);
        if inside { Color::WHITE.lerp(rgb(0xA99AD6).alpha(0.55), y / 44.0) } else { CLEAR }
    })
}

// ---- Forest and space

/// A gorilla looking out from between the trees.
pub fn gorilla(p: &mut Pictures) -> Pic {
    p.of("gorilla", 60.0, 62.0, |x, y| {
        let ax = (x - 30.0).abs();
        let skin = rgb(0x7E6A8E);
        if oval(ax, y, 4.6, 17.0, 1.5, 1.9) {
            return rgb(0x120C1C);
        }
        if oval(ax, y, 1.7, 23.2, 0.9, 0.7) {
            return rgb(0x3A2E48);
        }
        if (oval(ax, y, 4.4, 16.5, 5.0, 5.2) || oval(ax, y, 0.0, 25.0, 8.0, 6.4)) && !(y > 27.0 && y < 28.0 && ax < 4.6) {
            return skin.lerp(Color::BLACK, 0.12 + (y - 10.0) / 60.0);
        }
        if oval(ax, y, 13.0, 17.0, 2.6, 3.4) {
            return skin.lerp(Color::BLACK, 0.35);
        }
        let fur = oval(ax, y, 0.0, 17.0, 13.5, 14.5) || oval(ax, y, 0.0, 47.0, 17.0, 17.0) || line(ax, y, 13.0, 38.0, 24.0, 58.0, 6.6, 5.2);
        if fur { rgb(0x4A3A5C).lerp(rgb(0x1E1629), y / 62.0 + ax * 0.012) } else { CLEAR }
    })
}

pub fn trunk(p: &mut Pictures) -> Pic {
    p.of("trunk", 70.0, 260.0, |x, y| {
        let sway = 4.0 * (y / 60.0).sin();
        let flare = ((y - 200.0) / 60.0).max(0.0).powi(2) * 15.0;
        let half = 15.0 + 1.5 * (y / 11.0).sin() + flare;
        let across = (x - 35.0 - sway) / half;
        if across.abs() > 1.0 {
            return CLEAR;
        }
        let bark = 0.12 * ((x * 0.9 + 3.0 * (y / 17.0).sin()).sin() * (y / 9.0 + x).sin());
        rgb(0x5A4676).lerp(rgb(0x1B142A), 0.45 + across * 0.42 + bark)
    })
}

pub fn fern(p: &mut Pictures) -> Pic {
    p.of("fern", 70.0, 46.0, |x, y| {
        for i in 0..7 {
            let lean = (i as f32 - 3.0) / 3.0;
            let t = (46.0 - y) / (42.0 - 12.0 * lean.abs());
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let spine = 35.0 + lean * (14.0 * t + 20.0 * t * t);
            let half = 5.0 * (1.0 - t) * (0.45 + 0.55 * ((t * 40.0) % 1.0)) + 0.5;
            if (x - spine).abs() < half {
                return rgb(0x5E4C8E).lerp(rgb(0x2B2146), 1.0 - t + 0.15 * lean);
            }
        }
        CLEAR
    })
}

pub fn planet(p: &mut Pictures) -> Pic {
    p.of("planet", 130.0, 90.0, |x, y| {
        let (dx, dy) = (x - 65.0, y - 45.0);
        // The ring is a flat circle seen from the side, slightly tilted.
        let (rx, ry) = (dx * 0.97 + dy * 0.24, (dy * 0.97 - dx * 0.24) * 3.4);
        let ring = rx.hypot(ry);
        let ball = dx.hypot(dy) / 31.0;
        let front = dy * 0.97 - dx * 0.24 > 0.0;
        if (39.0..62.0).contains(&ring) && (front || ball > 1.0) {
            let gap = if (50.0..52.0).contains(&ring) { 0.1 } else { 0.55 + 0.35 * (ring * 0.9).sin().abs() };
            return rgb(0xE8C6FF).lerp(rgb(0x7FA2FF), (ring - 39.0) / 23.0).alpha(gap);
        }
        if ball > 1.0 {
            return CLEAR;
        }
        let bands = 0.5 + 0.5 * (dy * 0.33 + (dx * 0.07).sin() * 1.4 + dx * 0.08).sin();
        let light = clamp01(0.62 - (dx + dy) / 62.0);
        rgb(0x8A3FD0).lerp(rgb(0xF08AC8), bands).lerp(rgb(0x120A2C), 1.0 - light)
    })
}

/// Clouds of gas between the stars.
pub fn nebula(p: &mut Pictures, width: f32) -> Pic {
    p.of("nebula", width / 4.0, 110.0, move |x, y| {
        let (x, y) = (x * 4.0, y * 4.0);
        let swirl = |x: f32, y: f32| {
            let (mut sum, mut size, mut power) = (0.0, 90.0, 0.5);
            for i in 0..4 {
                let k = i as f32 * 1.7;
                sum += power * ((x / size + (y / size * 1.3 + k).sin() * 1.2 + k).sin() * (y / size - (x / size * 0.9 - k).cos() + k).cos() * 0.5 + 0.5);
                size *= 0.55;
                power *= 0.5;
            }
            sum
        };
        let a = clamp01(swirl(x, y) * 2.4 - 0.95);
        let b = clamp01(swirl(x + 300.0, y + 120.0) * 2.2 - 0.9);
        let edge = clamp01(y / 90.0) * clamp01((440.0 - y) / 130.0);
        rgb(0x6A2BD9).lerp(rgb(0x1FA6E0), b).lerp(rgb(0xF25FB0), a * b).alpha((a * 0.6 + b * 0.4) * edge)
    })
}
