//! Vectors, rotations and colours that behave like Unity's, so the camera moves exactly as it did in C#.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * clamp01(t)
}

/// How far to move this frame to follow something at a steady rate, whatever the frame rate.
pub fn rate_alpha(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate.max(0.0) * dt).exp()
}

/// `value` within the limits, or `fallback` if it isn't a number.
pub fn finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Vec3 {
    pub const ZERO: Vec3 = v3(0.0, 0.0, 0.0);
    pub const UP: Vec3 = v3(0.0, 1.0, 0.0);
    pub const FORWARD: Vec3 = v3(0.0, 0.0, 1.0);
    pub const RIGHT: Vec3 = v3(1.0, 0.0, 0.0);

    pub fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn distance(self, o: Vec3) -> f32 {
        (self - o).length()
    }

    pub fn normalized(self) -> Vec3 {
        let length = self.length();
        if length > 1e-5 { self * (1.0 / length) } else { Vec3::ZERO }
    }

    pub fn clamped(self, max: f32) -> Vec3 {
        let length = self.length();
        if length > max { self * (max / length) } else { self }
    }

    pub fn lerp(self, to: Vec3, t: f32) -> Vec3 {
        self.lerp_free(to, clamp01(t))
    }

    pub fn lerp_free(self, to: Vec3, t: f32) -> Vec3 {
        self + (to - self) * t
    }

    pub fn towards(self, to: Vec3, step: f32) -> Vec3 {
        let gap = to - self;
        let length = gap.length();
        if length <= step || length == 0.0 { to } else { self + gap * (step / length) }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Vec3) {
        *self = *self + o;
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Vec3;
    fn mul(self, f: f32) -> Vec3 {
        v3(self.x * f, self.y * f, self.z * f)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        self * -1.0
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Quat::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Quat = Quat { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };

    pub fn dot(self, o: Quat) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z + self.w * o.w
    }

    fn mix(self, a: f32, o: Quat, b: f32) -> Quat {
        Quat {
            x: self.x * a + o.x * b,
            y: self.y * a + o.y * b,
            z: self.z * a + o.z * b,
            w: self.w * a + o.w * b,
        }
    }

    fn normalized(self) -> Quat {
        let length = self.dot(self).sqrt();
        if length > 1e-6 { self.mix(1.0 / length, self, 0.0) } else { Quat::IDENTITY }
    }

    pub fn inverse(self) -> Quat {
        Quat { x: -self.x, y: -self.y, z: -self.z, w: self.w }
    }

    pub fn rotate(self, v: Vec3) -> Vec3 {
        let q = v3(self.x, self.y, self.z);
        let t = q.cross(v) * 2.0;
        v + t * self.w + q.cross(t)
    }

    pub fn axis(degrees: f32, axis: Vec3) -> Quat {
        let axis = axis.normalized();
        let (sin, cos) = (degrees.to_radians() * 0.5).sin_cos();
        Quat { x: axis.x * sin, y: axis.y * sin, z: axis.z * sin, w: cos }
    }

    /// Unity's order: around Z first, then X, then Y.
    pub fn euler(x: f32, y: f32, z: f32) -> Quat {
        Quat::axis(y, Vec3::UP) * Quat::axis(x, Vec3::RIGHT) * Quat::axis(z, Vec3::FORWARD)
    }

    pub fn slerp(self, to: Quat, t: f32) -> Quat {
        self.slerp_free(to, clamp01(t))
    }

    pub fn slerp_free(self, to: Quat, t: f32) -> Quat {
        let mut dot = self.dot(to);
        let mut to = to;
        if dot < 0.0 {
            dot = -dot;
            to = to.mix(-1.0, to, 0.0);
        }
        if dot < 0.95 {
            let angle = dot.acos();
            let scale = 1.0 / angle.sin();
            self.mix((angle * (1.0 - t)).sin() * scale, to, (angle * t).sin() * scale)
        } else {
            self.mix(1.0 - t, to, t).normalized()
        }
    }

    /// Degrees between two rotations.
    pub fn angle(self, o: Quat) -> f32 {
        let dot = self.dot(o).abs().min(1.0);
        if dot > 0.999_999 { 0.0 } else { dot.acos().to_degrees() * 2.0 }
    }

    pub fn towards(self, to: Quat, step: f32) -> Quat {
        let angle = self.angle(to);
        if angle == 0.0 { to } else { self.slerp_free(to, (step / angle).min(1.0)) }
    }

    /// Looks along `forward` with the head up.
    pub fn look(forward: Vec3) -> Quat {
        let z = forward.normalized();
        if z == Vec3::ZERO {
            return Quat::IDENTITY;
        }
        let x = Vec3::UP.cross(z).normalized();
        if x == Vec3::ZERO {
            return Quat::axis(if z.y > 0.0 { -90.0 } else { 90.0 }, Vec3::RIGHT);
        }
        let y = z.cross(x);
        let trace = x.x + y.y + z.z;
        let q = if trace > 0.0 {
            let s = (trace + 1.0).sqrt() * 2.0;
            Quat { w: 0.25 * s, x: (y.z - z.y) / s, y: (z.x - x.z) / s, z: (x.y - y.x) / s }
        } else if x.x > y.y && x.x > z.z {
            let s = (1.0 + x.x - y.y - z.z).sqrt() * 2.0;
            Quat { w: (y.z - z.y) / s, x: 0.25 * s, y: (y.x + x.y) / s, z: (z.x + x.z) / s }
        } else if y.y > z.z {
            let s = (1.0 + y.y - x.x - z.z).sqrt() * 2.0;
            Quat { w: (z.x - x.z) / s, x: (y.x + x.y) / s, y: 0.25 * s, z: (z.y + y.z) / s }
        } else {
            let s = (1.0 + z.z - x.x - y.y).sqrt() * 2.0;
            Quat { w: (x.y - y.x) / s, x: (z.x + x.z) / s, y: (z.y + y.z) / s, z: 0.25 * s }
        };
        q.normalized()
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }
}

impl Mul for Quat {
    type Output = Quat;
    fn mul(self, o: Quat) -> Quat {
        Quat {
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y + self.y * o.w + self.z * o.x - self.x * o.z,
            z: self.w * o.z + self.z * o.w + self.x * o.y - self.y * o.x,
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color {
        r: (hex >> 16 & 255) as f32 / 255.0,
        g: (hex >> 8 & 255) as f32 / 255.0,
        b: (hex & 255) as f32 / 255.0,
        a: 1.0,
    }
}

impl Color {
    pub const WHITE: Color = rgb(0xFFFFFF);
    pub const BLACK: Color = rgb(0);
    pub const CLEAR: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Color {
        Color { r, g, b, a }
    }

    /// The same colour with this opacity.
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }

    pub fn fade(self, by: f32) -> Color {
        Color { a: self.a * by, ..self }
    }

    pub fn lerp(self, to: Color, t: f32) -> Color {
        let t = clamp01(t);
        Color {
            r: self.r + (to.r - self.r) * t,
            g: self.g + (to.g - self.g) * t,
            b: self.b + (to.b - self.b) * t,
            a: self.a + (to.a - self.a) * t,
        }
    }

    pub fn luma(self) -> f32 {
        self.r * 0.299 + self.g * 0.587 + self.b * 0.114
    }

    /// Lifts very dark colours, or black players would be unreadable.
    pub fn readable(self) -> Color {
        let brightest = self.r.max(self.g).max(self.b);
        if brightest < 0.6 { self.lerp(Color::WHITE, 0.6 - brightest).alpha(self.a) } else { self }
    }

    pub fn hex(self) -> String {
        let byte = |v: f32| (clamp01(v) * 255.0).round() as u8;
        format!("{:02X}{:02X}{:02X}", byte(self.r), byte(self.g), byte(self.b))
    }
}

/// A steady "random" number from 0 to 1 for a given index.
pub fn random(index: i32, salt: i32) -> f32 {
    let value = (index as f64 * 127.1 + salt as f64 * 311.7).sin() * 43758.5453;
    (value - value.floor()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-4
    }

    #[test]
    fn rotations_match_unity() {
        // Unity's documented conventions: yaw 90 turns forward into right, pitch 90 looks down.
        assert!(near(Quat::euler(0.0, 90.0, 0.0).rotate(Vec3::FORWARD), Vec3::RIGHT));
        assert!(near(Quat::euler(90.0, 0.0, 0.0).rotate(Vec3::FORWARD), -Vec3::UP));
        for forward in [v3(1.0, 0.2, 0.0), v3(-3.0, -1.0, 0.5), v3(0.0, 0.1, -1.0), v3(0.0, 0.0, 4.0), Vec3::UP, -Vec3::UP] {
            let q = Quat::look(forward);
            assert!(near(q.rotate(Vec3::FORWARD), forward.normalized()), "{forward:?} {q:?}");
            assert!((q.dot(q) - 1.0).abs() < 1e-4);
        }
        // The head stays level.
        assert!(Quat::look(v3(1.0, -0.4, 2.0)).rotate(Vec3::RIGHT).y.abs() < 1e-5);
    }

    #[test]
    fn slerp_goes_the_short_way() {
        let a = Quat::euler(0.0, 10.0, 0.0);
        let b = Quat::euler(0.0, 110.0, 0.0);
        assert!((a.slerp(b, 0.5).angle(Quat::euler(0.0, 60.0, 0.0))) < 0.1);
        let flipped = Quat { x: -b.x, y: -b.y, z: -b.z, w: -b.w };
        assert!((a.slerp(flipped, 0.5).angle(Quat::euler(0.0, 60.0, 0.0))) < 0.1);
        assert!((a.towards(b, 30.0).angle(a) - 30.0).abs() < 0.1);
    }
}
