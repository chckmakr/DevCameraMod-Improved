//! What C# hands over each frame, and what it gets back. The layouts match Native.cs.

use crate::math::*;
use crate::rig::GroundCast;

/// Goes up whenever a layout or function changes, so mismatched files refuse to load together.
pub const ABI: i32 = 5;

pub mod flag {
    pub const IN_ROOM: u32 = 1;
    /// Offline or in a private room.
    pub const CAN_FLY: u32 = 1 << 1;
    pub const INFECTION: u32 = 1 << 2;
    /// Too few players for Infection, so only one can be tagged.
    pub const TAG_ONLY: u32 = 1 << 3;
    pub const MIC_READY: u32 = 1 << 4;
    pub const MIC_ELSEWHERE: u32 = 1 << 5;
    pub const KEYBOARD: u32 = 1 << 6;
    pub const PAD: u32 = 1 << 7;
    pub const CAMERA: u32 = 1 << 8;
    /// The gorilla's body can be moved right now.
    pub const BODY: u32 = 1 << 9;
    /// A VR headset is running, which sets its own frame rate.
    pub const HEADSET: u32 = 1 << 10;
}

pub mod player {
    pub const LOCAL: u32 = 1;
    pub const COLORED: u32 = 1 << 1;
    pub const INFECTED: u32 = 1 << 2;
    pub const OWNED: u32 = 1 << 3;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Key {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    LeftCtrl,
    RightCtrl,
    /// 1 to 9 and then 0 follow each other.
    Digit1,
    F = 20,
    G,
    H,
    J,
    V,
    B,
    N,
    M,
    T,
    W,
    A,
    S,
    D,
    Q,
    E,
    Left,
    Right,
    Up,
    Down,
    Shift,
    Backspace,
    Enter,
    Escape,
    Mouse,
    PadLeft,
    PadRight,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawText {
    pub at: i32,
    pub len: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawPlayer {
    pub handle: i32,
    pub actor: i32,
    /// Actor number of whoever tagged them last, or -1.
    pub by: i32,
    pub flags: u32,
    pub hz: i32,
    pub color: Color,
    pub head: Vec3,
    pub head_rot: Quat,
    pub body: Vec3,
    pub body_rot: Quat,
    pub scale: f32,
    pub head_scale: f32,
    pub name: RawText,
    pub shown: RawText,
    pub id: RawText,
    pub platform: RawText,
}

#[repr(C)]
pub struct RawWorld {
    pub time: f64,
    pub real: f64,
    pub held: u64,
    pub pressed: u64,
    pub players: *const RawPlayer,
    /// The caster's own player, or null.
    pub own: *const RawPlayer,
    pub pool: *const u16,
    pub player_count: i32,
    pub pool_len: i32,
    pub typed: RawText,
    pub flags: u32,
    pub frame: i32,
    pub dt: f32,
    pub real_dt: f32,
    pub screen: [f32; 2],
    pub mouse: [f32; 2],
    pub scroll: f32,
    pub pad: [f32; 4],
    pub ping: i32,
    pub threshold: i32,
    /// 0 idle, 1 joining, 2 busy.
    pub joining: i32,
    /// Like 20261227 and 2130.
    pub day: i32,
    pub minute: i32,
    /// Which fonts are loaded.
    pub fonts: i32,
    pub cam: Vec3,
    pub cam_rot: Quat,
    pub cam_euler: Vec3,
    pub near: f32,
    pub fov: f32,
    /// World to clip space, column by column.
    pub matrix: [f32; 16],
    pub view_yaw: f32,
    pub velocity: Vec3,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    pub ground: GroundCast,
    /// 1 when a wall is between two points.
    pub blocked: extern "system" fn(*const Vec3, *const Vec3) -> i32,
    /// Width in pixels of text in a font.
    pub measure: extern "system" fn(*const u16, i32, i32, f32) -> f32,
    /// Copies the clipboard into a buffer and returns how much was written.
    pub clipboard: extern "system" fn(*mut u16, i32) -> i32,
}

#[derive(Clone, Debug, Default)]
pub struct Player {
    pub handle: i32,
    pub actor: i32,
    pub by: i32,
    pub local: bool,
    pub owned: bool,
    /// Tagged going by their colour, which the game updates about once a second.
    pub colored: bool,
    pub infected: bool,
    pub hz: i32,
    pub color: Color,
    pub head: Vec3,
    pub head_rot: Quat,
    pub body: Vec3,
    pub body_rot: Quat,
    pub scale: f32,
    pub head_scale: f32,
    pub name: String,
    pub shown: String,
    pub id: String,
    pub platform: String,
}

#[derive(Clone, Default)]
pub struct World {
    pub time: f64,
    pub real: f64,
    pub held: u64,
    pub pressed: u64,
    pub flags: u32,
    pub frame: i32,
    pub dt: f32,
    pub real_dt: f32,
    pub screen: [f32; 2],
    pub mouse: [f32; 2],
    pub scroll: f32,
    pub pad: [f32; 4],
    pub ping: i32,
    pub threshold: i32,
    pub joining: i32,
    pub day: i32,
    pub minute: i32,
    pub fonts: i32,
    pub cam: Vec3,
    pub cam_rot: Quat,
    pub cam_euler: Vec3,
    pub near: f32,
    pub fov: f32,
    pub matrix: [f32; 16],
    pub view_yaw: f32,
    pub velocity: Vec3,
    pub players: Vec<Player>,
    pub own: Option<Player>,
    pub typed: String,
}

impl World {
    pub fn is(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    pub fn held(&self, key: Key) -> bool {
        self.held >> key as u32 & 1 != 0
    }

    pub fn pressed(&self, key: Key) -> bool {
        self.pressed >> key as u32 & 1 != 0
    }

    /// Which number key went down, counting 1 as 0 and 0 as 9.
    pub fn digit(&self) -> Option<usize> {
        (0..10).find(|i| self.pressed >> (Key::Digit1 as u32 + i) & 1 != 0).map(|i| i as usize)
    }

    pub fn player(&self, handle: i32) -> Option<&Player> {
        self.players.iter().find(|p| p.handle == handle)
    }

    /// Where a point is on the desktop view, from 0 to 1 with y going down, and how far away.
    pub fn project(&self, p: Vec3) -> (f32, f32, f32) {
        let m = &self.matrix;
        let row = |r: usize| m[r] * p.x + m[r + 4] * p.y + m[r + 8] * p.z + m[r + 12];
        let depth = row(3);
        let half = 0.5 / if depth.abs() < 1e-6 { 1e-6 } else { depth };
        (0.5 + row(0) * half, 0.5 - row(1) * half, depth)
    }

    /// # Safety
    /// The pointers in `raw` must be valid for the lengths next to them.
    pub unsafe fn read(&mut self, raw: &RawWorld) {
        // SAFETY: promised by the caller.
        let pool = if raw.pool.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(raw.pool, raw.pool_len.max(0) as usize) } };
        let text = |t: RawText| pool.get(t.at.max(0) as usize..(t.at + t.len).max(0) as usize).map(String::from_utf16_lossy).unwrap_or_default();
        let read = |p: &RawPlayer| Player {
            handle: p.handle,
            actor: p.actor,
            by: p.by,
            local: p.flags & player::LOCAL != 0,
            owned: p.flags & player::OWNED != 0,
            colored: p.flags & player::COLORED != 0,
            infected: p.flags & player::INFECTED != 0,
            hz: p.hz,
            color: p.color.alpha(1.0),
            head: p.head,
            head_rot: p.head_rot,
            body: p.body,
            body_rot: p.body_rot,
            scale: p.scale,
            head_scale: p.head_scale,
            name: text(p.name),
            shown: text(p.shown),
            id: text(p.id),
            platform: text(p.platform),
        };
        self.players.clear();
        if !raw.players.is_null() {
            // SAFETY: promised by the caller.
            self.players.extend(unsafe { std::slice::from_raw_parts(raw.players, raw.player_count.max(0) as usize) }.iter().map(read));
        }
        // SAFETY: promised by the caller.
        self.own = unsafe { raw.own.as_ref() }.map(read);
        self.typed = text(raw.typed);
        self.time = raw.time;
        self.real = raw.real;
        self.held = raw.held;
        self.pressed = raw.pressed;
        self.flags = raw.flags;
        self.frame = raw.frame;
        self.dt = raw.dt;
        self.real_dt = raw.real_dt;
        self.screen = raw.screen;
        self.mouse = raw.mouse;
        self.scroll = raw.scroll;
        self.pad = raw.pad;
        self.ping = raw.ping;
        self.threshold = raw.threshold;
        self.joining = raw.joining;
        self.day = raw.day;
        self.minute = raw.minute;
        self.fonts = raw.fonts;
        self.cam = raw.cam;
        self.cam_rot = raw.cam_rot;
        self.cam_euler = raw.cam_euler;
        self.near = raw.near;
        self.fov = raw.fov;
        self.matrix = raw.matrix;
        self.view_yaw = raw.view_yaw;
        self.velocity = raw.velocity;
    }
}

// ---- What goes back

pub mod out {
    pub const BOARD: u32 = 1;
    pub const CAMERA: u32 = 1 << 1;
    pub const VIRTUAL_CAMERA: u32 = 1 << 2;
    pub const HEAR_CAMERA: u32 = 1 << 3;
    pub const MIC_MUTED: u32 = 1 << 4;
    pub const FLY: u32 = 1 << 5;
    pub const TIME: u32 = 1 << 6;
    pub const SMOOTH_OTHERS: u32 = 1 << 7;
    pub const SMOOTH_SELF: u32 = 1 << 8;
    pub const UNCAP: u32 = 1 << 9;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Do {
    /// 0 for a click, 1 for the typing sound.
    Sound,
    /// Text for one part of the leaderboard.
    BoardText,
    BoardColor,
    /// Puts the camera back on its own parent and keeps the game from kicking for being idle.
    CameraHome,
    Join,
    Leave,
    Copy,
    Log,
    SaveRig,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub what: i32,
    pub arg: i32,
    pub color: Color,
    pub text: *const u16,
    pub len: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Output {
    pub commands: *const Command,
    pub count: i32,
    pub flags: u32,
    /// Which layers the camera shows: 0 like the headset, 1 like the desktop view.
    pub mask: i32,
    pub turn: f32,
    /// The game's time slot, 0 to 10, when TIME is on.
    pub time: f32,
}

pub mod parent {
    pub const HOME: i32 = i32::MIN;
    pub const KEEP: i32 = i32::MIN + 1;
}

/// What the camera and the gorilla do in one physics step.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// A player's handle, or one of [`parent`].
    pub parent: i32,
    pub moved: i32,
    /// The pose is relative to the parent.
    pub local: i32,
    pub flying: i32,
    pub pos: Vec3,
    pub rot: Quat,
    pub near: f32,
    pub fov: f32,
    pub velocity: Vec3,
}

pub mod item {
    pub const FILL: i32 = 0;
    pub const TEXT: i32 = 1;
    pub const PICTURE: i32 = 2;
    pub const CLIP: i32 = 3;
    pub const UNCLIP: i32 = 4;
}

/// One thing to draw, in pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub hash: u64,
    pub kind: i32,
    /// Font, then 16 for bold, then the side times 32: left, middle or right.
    pub style: i32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Corner radius or text size.
    pub size: f32,
    pub color: Color,
    pub text: i32,
    pub len: i32,
}

#[repr(C)]
pub struct DrawList {
    pub items: *const Item,
    pub text: *const u16,
    pub picture: *const u8,
    pub count: i32,
    pub text_len: i32,
    pub picture_w: i32,
    pub picture_h: i32,
    /// Changes when there is a new picture to upload.
    pub picture_version: i32,
}
