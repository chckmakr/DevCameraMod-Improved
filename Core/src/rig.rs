//! Smooths how players move: follow speed, interpolation, extrapolation and exaggeration.
//! C# reads the bones, hands them over and puts the result back.

use crate::math::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// How far a ball rolls from a point before it hits the ground, or a negative number if it doesn't.
pub type GroundCast = extern "system" fn(from: *const Vec3, direction: *const Vec3, distance: f32) -> f32;

/// The names match the settings the mod has always saved.
#[allow(non_snake_case)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RigSettings {
    pub rigLerpingEnabled: bool,
    pub rigSmoothingEnabled: bool,
    pub rigBodySmooth: f32,
    pub rigInterpolation: f32,
    pub rigSlerp: f32,
    pub interpolationOn: bool,
    pub extrapolationOn: bool,
    pub extrapolation: f32,
    pub exaggerationOn: bool,
    pub exaggeration: f32,
    pub moreLerpOptions: bool,
    pub lerpBodyPos: f32,
    pub lerpBodyRot: f32,
    pub lerpHead: f32,
    pub lerpLeftHand: f32,
    pub lerpRightHand: f32,
    pub lerpFingers: f32,
    pub rotationLerp: f32,
    pub interpBody: f32,
    pub interpHead: f32,
    pub interpLeftHand: f32,
    pub interpRightHand: f32,
    pub extrapBody: f32,
    pub extrapHead: f32,
    pub extrapLeftHand: f32,
    pub extrapRightHand: f32,
    pub exagHead: f32,
    pub exagLeftHand: f32,
    pub exagRightHand: f32,
    pub selfRigLerpingEnabled: bool,
    pub selfRigSmoothness: f32,
    pub selfRigInterpolation: f32,
    pub selfInterpolationOn: bool,
    pub selfExtrapolationOn: bool,
    pub selfExtrapolation: f32,
    pub selfExaggerationOn: bool,
    pub selfExaggeration: f32,
}

impl Default for RigSettings {
    fn default() -> Self {
        Self {
            rigLerpingEnabled: false,
            rigSmoothingEnabled: false,
            rigBodySmooth: 1.0,
            rigInterpolation: 0.0,
            rigSlerp: 1.0,
            interpolationOn: true,
            extrapolationOn: true,
            extrapolation: 0.0,
            exaggerationOn: true,
            exaggeration: 0.0,
            moreLerpOptions: false,
            lerpBodyPos: 1.0,
            lerpBodyRot: 1.0,
            lerpHead: 1.0,
            lerpLeftHand: 1.0,
            lerpRightHand: 1.0,
            lerpFingers: 1.0,
            rotationLerp: 1.0,
            interpBody: 1.0,
            interpHead: 1.0,
            interpLeftHand: 1.0,
            interpRightHand: 1.0,
            extrapBody: 1.0,
            extrapHead: 1.0,
            extrapLeftHand: 1.0,
            extrapRightHand: 1.0,
            exagHead: 1.0,
            exagLeftHand: 1.0,
            exagRightHand: 1.0,
            selfRigLerpingEnabled: false,
            selfRigSmoothness: 1.0,
            selfRigInterpolation: 0.0,
            selfInterpolationOn: true,
            selfExtrapolationOn: false,
            selfExtrapolation: 0.0,
            selfExaggerationOn: false,
            selfExaggeration: 0.0,
        }
    }
}

impl RigSettings {
    pub fn clamp(&mut self) {
        for value in [&mut self.rigBodySmooth, &mut self.rigSlerp] {
            *value = finite(*value, 0.1, 5.0, 1.0);
        }
        for value in [
            &mut self.rigInterpolation,
            &mut self.extrapolation,
            &mut self.exaggeration,
            &mut self.selfRigInterpolation,
            &mut self.selfExtrapolation,
            &mut self.selfExaggeration,
        ] {
            *value = finite(*value, 0.0, 1.0, 0.0);
        }
        for value in [
            &mut self.lerpBodyPos,
            &mut self.lerpBodyRot,
            &mut self.lerpHead,
            &mut self.lerpLeftHand,
            &mut self.lerpRightHand,
            &mut self.lerpFingers,
            &mut self.rotationLerp,
        ] {
            *value = finite(*value, 0.05, 4.0, 1.0);
        }
        for value in [
            &mut self.interpBody,
            &mut self.interpHead,
            &mut self.interpLeftHand,
            &mut self.interpRightHand,
            &mut self.extrapBody,
            &mut self.extrapHead,
            &mut self.extrapLeftHand,
            &mut self.extrapRightHand,
            &mut self.exagHead,
            &mut self.exagLeftHand,
            &mut self.exagRightHand,
        ] {
            *value = finite(*value, 0.0, 2.0, 1.0);
        }
        self.selfRigSmoothness = finite(self.selfRigSmoothness, 0.0, 6.0, 1.0);
    }

    /// The per-part values, or all ones while those options are off.
    fn parts(&self) -> RigSettings {
        if self.moreLerpOptions { self.clone() } else { RigSettings::default() }
    }

    fn follow(&self) -> f32 {
        if self.rigSmoothingEnabled && self.rigLerpingEnabled { self.rigBodySmooth.clamp(0.05, 10.0) } else { 1.0 }
    }
}

fn when(on: bool, value: f32) -> f32 {
    if on { value } else { 0.0 }
}

/// Where a player is: body in the world, the rest relative to the body.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Sample {
    pub time: f64,
    pub body: Vec3,
    pub left: Vec3,
    pub right: Vec3,
    pub body_rot: Quat,
    pub head: Quat,
    pub left_rot: Quat,
    pub right_rot: Quat,
}

/// The poses a player sent, played back a little later so they line up.
struct NetHistory {
    ring: [Sample; 32],
    count: usize,
    next: usize,
    offset: Option<f64>,
    jitter: f64,
    play: Option<(f64, f64)>,
    interval: f32,
    version: i32,
    owner: i32,
}

impl NetHistory {
    fn new() -> Self {
        Self { ring: [Sample::default(); 32], count: 0, next: 0, offset: None, jitter: 0.0, play: None, interval: 0.05, version: 0, owner: i32::MIN }
    }

    fn at(&self, age: usize) -> Sample {
        self.ring[(self.next + 63 - age) % 32]
    }

    fn clear(&mut self) {
        self.count = 0;
        self.next = 0;
        self.offset = None;
        self.play = None;
        self.jitter = 0.0;
        self.version += 1;
    }

    fn add(&mut self, s: Sample, now: f64) {
        if self.count > 0 {
            let last = self.at(0);
            let gap = s.time - last.time;
            if gap > 0.0001 {
                if gap <= 1.0 && (s.body - last.body).length() <= 4.0 {
                    self.interval = lerp(self.interval, (gap as f32).clamp(0.01, 0.25), 0.1);
                } else {
                    self.clear();
                }
            } else if gap > -1.0 {
                return;
            } else {
                self.clear();
            }
        }
        self.ring[self.next] = s;
        self.next = (self.next + 1) % 32;
        self.count = (self.count + 1).min(32);
        let late = now - s.time;
        let offset = match self.offset {
            Some(offset) if late >= offset => offset + (late - offset) * 0.01,
            _ => late,
        };
        self.offset = Some(offset);
        self.jitter += ((late - offset).max(0.0) - self.jitter) * 0.05;
    }

    fn play_clock(&mut self, now: f64) -> f64 {
        let offset = self.offset.unwrap_or(0.0);
        let (mut play, last) = self.play.unwrap_or((offset, now));
        let step = 0.1 * (now - last).clamp(0.0, 0.25);
        let gap = offset - play;
        play = if gap.abs() <= 0.5 { play + gap.clamp(-step, step) } else { offset };
        self.play = Some((play, now));
        now - play
    }

    /// How far to look back (or ahead), and how far ahead a guess may go.
    fn shift(&self, interp: f32, extrap: f32) -> (f64, f32) {
        let interp = interp.clamp(0.0, 2.0);
        let extrap = extrap.clamp(0.0, 2.0);
        let gap = self.interval.clamp(0.02, 0.25);
        let back = gap + 2.0 * self.jitter.min(0.15) as f32 + 0.01;
        let ahead = extrap * 2.0 * gap;
        ((-interp * back + ahead) as f64, ahead + if interp > 0.0 { gap } else { 0.0 })
    }

    fn sample(&self, t: f64, lead: f32, ground: GroundCast) -> Option<Sample> {
        if self.count == 0 {
            return None;
        }
        let newest = self.at(0);
        if t >= newest.time {
            if self.count < 2 || lead <= 0.0 || t <= newest.time {
                return Some(newest);
            }
            let before = self.at(1);
            let gap = ((newest.time - before.time) as f32).max(0.005);
            let f = 1.0 + ((t - newest.time) as f32).min(lead) / gap;
            return Some(Sample {
                time: t,
                body: stop_at_ground(newest.body, before.body.lerp_free(newest.body, f), ground),
                left: before.left.lerp_free(newest.left, f),
                right: before.right.lerp_free(newest.right, f),
                body_rot: beyond(before.body_rot, newest.body_rot, f, 90.0),
                head: beyond(before.head, newest.head, f, 90.0),
                left_rot: beyond(before.left_rot, newest.left_rot, f, 90.0),
                right_rot: beyond(before.right_rot, newest.right_rot, f, 90.0),
            });
        }
        let Some(i) = (1..self.count).find(|&i| self.at(i).time <= t) else {
            return Some(self.at(self.count - 1));
        };
        let (a, b) = (self.at(i), self.at(i - 1));
        let u = clamp01(((t - a.time) / (b.time - a.time).max(0.0001)) as f32);
        let before = (i + 1 < self.count).then(|| self.at(i + 1));
        let after = (i >= 2).then(|| self.at(i - 2));
        let curve = |get: fn(&Sample) -> Vec3| hermite(before.as_ref(), &a, &b, after.as_ref(), u, get);
        Some(Sample {
            time: t,
            body: between(curve(|s| s.body), a.body, b.body),
            left: curve(|s| s.left),
            right: curve(|s| s.right),
            body_rot: a.body_rot.slerp(b.body_rot, u),
            head: a.head.slerp(b.head, u),
            left_rot: a.left_rot.slerp(b.left_rot, u),
            right_rot: a.right_rot.slerp(b.right_rot, u),
        })
    }
}

/// A smooth curve from a to b that arrives and leaves in the direction of its neighbours.
fn hermite(before: Option<&Sample>, a: &Sample, b: &Sample, after: Option<&Sample>, u: f32, get: fn(&Sample) -> Vec3) -> Vec3 {
    let slope = |x: &Sample, y: &Sample| (get(y) - get(x)) * (1.0 / (y.time - x.time).max(0.0001) as f32);
    let gap = (b.time - a.time).max(0.0001) as f32;
    let start = before.map_or_else(|| slope(a, b), |before| slope(before, b));
    let end = after.map_or_else(|| slope(a, b), |after| slope(a, after));
    let (u2, u3) = (u * u, u * u * u);
    get(a) * (2.0 * u3 - 3.0 * u2 + 1.0) + start * ((u3 - 2.0 * u2 + u) * gap) + get(b) * (3.0 * u2 - 2.0 * u3) + end * ((u3 - u2) * gap)
}

fn between(v: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let limit = |v: f32, a: f32, b: f32| v.clamp(a.min(b), a.max(b));
    v3(limit(v.x, a.x, b.x), limit(v.y, a.y, b.y), limit(v.z, a.z, b.z))
}

fn stop_at_ground(from: Vec3, to: Vec3, ground: GroundCast) -> Vec3 {
    let gap = to - from;
    let length = gap.length();
    if to.y >= from.y || length < 0.005 {
        return to;
    }
    let direction = gap * (1.0 / length);
    let hit = ground(&from, &direction, length + 0.1);
    if hit < 0.0 { to } else { from + direction * (hit - 0.1).max(0.0) }
}

/// Continues a turn past its end, but never by more than `limit` degrees.
fn beyond(a: Quat, b: Quat, f: f32, limit: f32) -> Quat {
    let q = a.slerp_free(b, f);
    if b.angle(q) > limit { b.towards(q, limit) } else { q }
}

/// Another player's bones. In: how the game posed them. Out: how to show them.
#[repr(C)]
pub struct RemotePose {
    /// Body in the world, hands and head relative to it, as they are now.
    pub now: Sample,
    /// The last pose that arrived, for when there is no history yet.
    pub sent: Sample,
    pub head_offset: Vec3,
    pub scale_factor: f32,
    pub size: f32,
    pub lerp_body: f32,
    pub lerp_fingers: f32,
    pub head_pos: Vec3,
    pub fingers: *mut Quat,
    pub finger_count: i32,
}

#[derive(Default)]
struct Remote {
    ready: bool,
    version: i32,
    pose: Sample,
    anchor: Sample,
    fingers: Vec<Quat>,
    seen: f64,
}

/// The caster's own bones, all in the world.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct SelfPose {
    pub pos: [Vec3; 4], // body, head, left, right
    pub rot: [Quat; 4],
}

#[derive(Clone, Copy, Default)]
struct Momentum {
    pos: Vec3,
    rot: Quat,
    velocity: Vec3,
    spin: Vec3,
}

struct SelfState {
    ready: bool,
    shown: SelfPose,
    sampled: SelfPose,
    next_sample: f64,
    history: Vec<(f64, SelfPose)>,
    interval: f32,
    momentum: [Momentum; 4],
    frame: i32,
    slow: Option<([Vec3; 2], [Quat; 3])>,
}

pub struct Rigs {
    pub settings: RigSettings,
    histories: HashMap<i32, NetHistory>,
    remotes: HashMap<i32, Remote>,
    me: SelfState,
    was_on: bool,
    self_was_on: bool,
    ground: GroundCast,
}

impl Rigs {
    pub fn new(ground: GroundCast) -> Self {
        let me = SelfState {
            ready: false,
            shown: SelfPose::default(),
            sampled: SelfPose::default(),
            next_sample: 0.0,
            history: Vec::new(),
            interval: 0.1,
            momentum: [Momentum::default(); 4],
            frame: -2,
            slow: None,
        };
        Self { settings: RigSettings::default(), histories: HashMap::new(), remotes: HashMap::new(), me, was_on: false, self_was_on: false, ground }
    }

    /// Forgets old poses when smoothing is switched, so it never starts from somewhere stale.
    pub fn follow_switches(&mut self) {
        if self.settings.rigLerpingEnabled != self.was_on {
            self.was_on = self.settings.rigLerpingEnabled;
            self.remotes.clear();
            self.histories.clear();
        }
        if self.settings.selfRigLerpingEnabled != self.self_was_on {
            self.self_was_on = self.settings.selfRigLerpingEnabled;
            self.me.ready = false;
        }
    }

    /// Stores a pose as it arrives from the network.
    pub fn receive(&mut self, rig: i32, owner: i32, mut sample: Sample, now: f64) {
        if !self.settings.rigLerpingEnabled {
            return;
        }
        if sample.time <= 0.0 {
            sample.time = now;
        }
        let history = self.histories.entry(rig).or_insert_with(NetHistory::new);
        if history.owner != owner {
            history.owner = owner;
            history.clear();
        }
        history.add(sample, now);
    }

    /// Works out how to show another player. False leaves them as the game posed them.
    pub fn remote(&mut self, rig: i32, io: &mut RemotePose, special: bool, now: f64, dt: f32) -> bool {
        self.follow_switches();
        if !self.was_on {
            return false;
        }
        if self.remotes.len() > 32 {
            self.remotes.retain(|_, r| now - r.seen < 5.0);
            let remotes = &self.remotes;
            self.histories.retain(|rig, _| remotes.contains_key(rig));
        }
        let state = self.remotes.entry(rig).or_default();
        state.seen = now;
        // Riding a rope or being held: the game drives the pose, so leave it alone.
        if special {
            state.ready = false;
            return false;
        }
        let s = &self.settings;
        let part = s.parts();
        let dt = dt.clamp(0.0001, 0.1);
        let interp = when(s.interpolationOn, clamp01(s.rigInterpolation));
        let extrap = when(s.extrapolationOn, s.extrapolation);
        let ground = self.ground;

        let mut version = -1;
        let mut target = None;
        if let Some(history) = self.histories.get_mut(&rig) {
            version = history.version;
            let clock = history.play_clock(now);
            let look = |i: f32, e: f32| {
                let (shift, lead) = history.shift(interp * i, extrap * e);
                history.sample(clock + shift, lead, ground)
            };
            target = look(part.interpBody, part.extrapBody);
            if let (Some(target), true) = (&mut target, s.moreLerpOptions) {
                if let Some(other) = look(part.interpHead, part.extrapHead) {
                    target.head = other.head;
                }
                if let Some(other) = look(part.interpLeftHand, part.extrapLeftHand) {
                    (target.left, target.left_rot) = (other.left, other.left_rot);
                }
                if let Some(other) = look(part.interpRightHand, part.extrapRightHand) {
                    (target.right, target.right_rot) = (other.right, other.right_rot);
                }
            }
        }
        let mut target = target.unwrap_or(io.sent);
        let now_pose = io.now;
        if !target.body.is_finite() || target.body.distance(now_pose.body) > 20.0 {
            target.body = now_pose.body;
        }
        let vec = |v: Vec3, or: Vec3| if v.is_finite() { v } else { or };
        let rot = |q: Quat, or: Quat| if q.is_finite() { q } else { or };
        target.left = vec(target.left, now_pose.left);
        target.right = vec(target.right, now_pose.right);
        target.body_rot = rot(target.body_rot, now_pose.body_rot);
        target.head = rot(target.head, now_pose.head);
        target.left_rot = rot(target.left_rot, now_pose.left_rot);
        target.right_rot = rot(target.right_rot, now_pose.right_rot);

        let p = &mut state.pose;
        if state.ready && version == state.version && p.body.distance(target.body) <= 4.0 {
            let follow = (io.lerp_body * s.follow()).clamp(0.01, 0.99);
            let slow = -(1.0 - (follow * 0.66).clamp(0.01, 0.99)).ln() * 90.0;
            let fast = -(1.0 - follow).ln() * 90.0;
            let turn = part.rotationLerp * s.rigSlerp;
            p.body = p.body.lerp(target.body, rate_alpha(slow * part.lerpBodyPos, dt));
            p.body_rot = p.body_rot.slerp(target.body_rot, rate_alpha(fast * part.lerpBodyRot * turn, dt));
            p.head = p.head.slerp(target.head, rate_alpha(fast * part.lerpHead * turn, dt));
            p.left = p.left.lerp(target.left, rate_alpha(fast * part.lerpLeftHand, dt));
            p.right = p.right.lerp(target.right, rate_alpha(fast * part.lerpRightHand, dt));
            p.left_rot = p.left_rot.slerp(target.left_rot, rate_alpha(fast * part.lerpLeftHand * turn, dt));
            p.right_rot = p.right_rot.slerp(target.right_rot, rate_alpha(fast * part.lerpRightHand * turn, dt));
        } else {
            state.ready = true;
            state.version = version;
            *p = target;
            state.anchor = target;
        }

        // A slow copy of the pose. Moving away from it is what gets exaggerated.
        let t = rate_alpha(7.0, dt);
        let a = &mut state.anchor;
        a.left = a.left.lerp(p.left, t);
        a.right = a.right.lerp(p.right, t);
        a.head = a.head.slerp(p.head, t);
        a.left_rot = a.left_rot.slerp(p.left_rot, t);
        a.right_rot = a.right_rot.slerp(p.right_rot, t);

        let mut out = *p;
        let more = when(s.exaggerationOn, s.exaggeration) * 1.5;
        if more > 0.00075 {
            let reach = 0.6 / io.size.abs().max(0.0001);
            let (l, r) = (more * part.exagLeftHand, more * part.exagRightHand);
            out.left += ((p.left - a.left) * l).clamped(reach);
            out.right += ((p.right - a.right) * r).clamped(reach);
            out.head = beyond(a.head, p.head, 1.0 + more * part.exagHead, 60.0);
            out.left_rot = beyond(a.left_rot, p.left_rot, 1.0 + l, 60.0);
            out.right_rot = beyond(a.right_rot, p.right_rot, 1.0 + r, 60.0);
        }
        io.now = out;
        io.head_pos = p.body_rot.rotate(-io.head_offset) * io.scale_factor;

        if !io.fingers.is_null() && io.finger_count > 0 {
            // SAFETY: C# passes an array of this length that lives for the whole call.
            let fingers = unsafe { std::slice::from_raw_parts_mut(io.fingers, io.finger_count as usize) };
            let follow = (if io.lerp_fingers > 0.0 { io.lerp_fingers } else { io.lerp_body }).clamp(0.01, 0.99);
            let t = rate_alpha(-(1.0 - follow).ln() * 90.0 * part.lerpFingers * part.rotationLerp * s.rigSlerp, dt);
            if state.fingers.len() == fingers.len() && t < 0.999 {
                for (finger, shown) in fingers.iter_mut().zip(&mut state.fingers) {
                    *shown = shown.slerp(*finger, t);
                    *finger = *shown;
                }
            } else {
                state.fingers = fingers.to_vec();
            }
        }
        true
    }

    /// The same for the caster's own gorilla.
    pub fn own(&mut self, io: &mut SelfPose, now: f64, dt: f32, frame: i32) -> bool {
        self.follow_switches();
        if !self.self_was_on {
            return false;
        }
        let s = &self.settings;
        let me = &mut self.me;
        if !me.ready {
            *me = SelfState { ready: true, shown: *io, sampled: *io, next_sample: 0.0, history: Vec::new(), interval: 0.1, momentum: me.momentum, frame: -2, slow: None };
        }
        let part = s.parts();
        let smooth = s.selfRigSmoothness.clamp(0.0, 6.0);
        let over = clamp01((smooth - 1.0) / 5.0);
        let mut fresh = smooth <= 1.0;
        let mut target = *io;
        if smooth > 1.0 {
            if now >= me.next_sample {
                me.next_sample = now + lerp(0.008, 0.05, over) as f64;
                me.sampled = *io;
                fresh = true;
            }
            target = me.sampled;
        }
        let interp = when(s.selfInterpolationOn, clamp01(s.selfRigInterpolation));
        if interp <= 0.0 {
            me.history.clear();
        } else {
            if fresh {
                me.remember(now, target);
            }
            let back = (interp * me.interval.clamp(0.005, 0.1) * 1.25) as f64;
            for (i, amount) in [part.interpBody, part.interpHead, part.interpLeftHand, part.interpRightHand].into_iter().enumerate() {
                if let Some((pos, rot)) = me.recall(now - back * amount as f64, i) {
                    (target.pos[i], target.rot[i]) = (pos, rot);
                }
            }
        }

        let unbroken = frame == me.frame + 1 && dt > 0.0 && dt <= 0.25;
        me.frame = frame;
        let lead = when(s.selfExtrapolationOn, s.selfExtrapolation) * 0.12;
        let body = target.pos[0];
        for (i, amount) in [part.extrapBody, part.extrapHead, part.extrapLeftHand, part.extrapRightHand].into_iter().enumerate() {
            me.momentum[i].carry(&mut target.pos[i], &mut target.rot[i], !unbroken, dt, lead * amount);
        }
        let stopped = stop_at_ground(body, target.pos[0], self.ground);
        let push = stopped - target.pos[0];
        target.pos[0] = stopped;
        target.pos[1] += push;

        let alpha = if smooth <= 1.0 { 1.0 - (-lerp(0.4, 10.0, smooth) * dt).exp() } else { lerp(0.6, 1.0, over) };
        let turn = part.rotationLerp * s.rigSlerp;
        for (i, (pos, rot)) in [(part.lerpBodyPos, part.lerpBodyRot), (part.lerpHead, part.lerpHead), (part.lerpLeftHand, part.lerpLeftHand), (part.lerpRightHand, part.lerpRightHand)]
            .into_iter()
            .enumerate()
        {
            me.shown.pos[i] = me.shown.pos[i].lerp(target.pos[i], part_alpha(alpha, pos));
            me.shown.rot[i] = me.shown.rot[i].slerp(target.rot[i], part_alpha(alpha, rot * turn));
        }
        *io = me.shown;
        let more = when(s.selfExaggerationOn, s.selfExaggeration) * 1.5;
        me.exaggerate(io, more, &part, !unbroken, dt);
        true
    }
}

fn part_alpha(alpha: f32, amount: f32) -> f32 {
    let alpha = clamp01(alpha);
    if alpha >= 0.9999 { 1.0 } else { 1.0 - (1.0 - alpha).powf(amount.max(0.01)) }
}

impl SelfState {
    fn remember(&mut self, now: f64, pose: SelfPose) {
        if let Some(&(last, _)) = self.history.last() {
            let gap = (now - last) as f32;
            if gap <= 0.0005 {
                return;
            }
            if gap < 0.5 {
                self.interval = lerp(self.interval, gap, 0.2);
            }
        }
        if self.history.len() == 16 {
            self.history.remove(0);
        }
        self.history.push((now, pose));
    }

    fn recall(&self, time: f64, part: usize) -> Option<(Vec3, Quat)> {
        let of = |pose: &SelfPose| (pose.pos[part], pose.rot[part]);
        let after = self.history.iter().rposition(|&(at, _)| at <= time);
        match after {
            None => self.history.first().map(|(_, pose)| of(pose)),
            Some(i) if i + 1 == self.history.len() => Some(of(&self.history[i].1)),
            Some(i) => {
                let ((from, a), (to, b)) = (&self.history[i], &self.history[i + 1]);
                if a.pos[0].distance(b.pos[0]) > 4.0 {
                    return Some(of(b));
                }
                let t = ((time - from) / (to - from).max(0.0001)) as f32;
                Some((a.pos[part].lerp(b.pos[part], t), a.rot[part].slerp(b.rot[part], t)))
            }
        }
    }

    fn exaggerate(&mut self, io: &mut SelfPose, more: f32, part: &RigSettings, fresh: bool, dt: f32) {
        let (body, turn) = (io.pos[0], io.rot[0]);
        let back = turn.inverse();
        let mut hands = [back.rotate(io.pos[2] - body), back.rotate(io.pos[3] - body)];
        let mut rots = [back * io.rot[1], back * io.rot[2], back * io.rot[3]];
        let t = rate_alpha(7.0, dt.clamp(0.0001, 0.1));
        let (mut slow_hands, mut slow_rots) = self.slow.filter(|_| !fresh).unwrap_or((hands, rots));
        for (slow, hand) in slow_hands.iter_mut().zip(hands) {
            *slow = slow.lerp(hand, t);
        }
        for (slow, rot) in slow_rots.iter_mut().zip(rots) {
            *slow = slow.slerp(rot, t);
        }
        self.slow = Some((slow_hands, slow_rots));
        if more <= 0.0005 {
            return;
        }
        let amounts = [more * part.exagLeftHand, more * part.exagRightHand];
        for i in 0..2 {
            hands[i] += ((hands[i] - slow_hands[i]) * amounts[i]).clamped(0.6);
            io.pos[i + 2] = body + turn.rotate(hands[i]);
        }
        for (i, amount) in [more * part.exagHead, amounts[0], amounts[1]].into_iter().enumerate() {
            rots[i] = beyond(slow_rots[i], rots[i], 1.0 + amount, 60.0);
            io.rot[i + 1] = turn * rots[i];
        }
    }
}

impl Momentum {
    /// Follows the speed of a part and moves it ahead by `lead` seconds.
    fn carry(&mut self, pos: &mut Vec3, rot: &mut Quat, fresh: bool, dt: f32, lead: f32) {
        if fresh {
            *self = Momentum { pos: *pos, rot: *rot, ..Momentum::default() };
            return;
        }
        let t = rate_alpha(12.0, dt);
        self.velocity = self.velocity.lerp((*pos - self.pos) * (1.0 / dt), t);
        let mut change = *rot * self.rot.inverse();
        if change.w < 0.0 {
            change = Quat { x: -change.x, y: -change.y, z: -change.z, w: -change.w };
        }
        let angle = 2.0 * change.w.min(1.0).acos();
        let axis = v3(change.x, change.y, change.z).normalized();
        let spin = if angle > 2e-5 && axis.is_finite() { axis * (angle / dt) } else { Vec3::ZERO };
        self.spin = self.spin.lerp(spin, t);
        self.pos = *pos;
        self.rot = *rot;
        if lead > 0.0 {
            *pos += (self.velocity * lead).clamped(1.0);
            let degrees = (self.spin.length() * lead).to_degrees().min(45.0);
            if degrees > 0.01 {
                *rot = Quat::axis(degrees, self.spin) * *rot;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    extern "system" fn no_ground(_: *const Vec3, _: *const Vec3, _: f32) -> f32 {
        -1.0
    }

    /// Follows a player who runs at 5 m/s and sends 10 poses a second.
    fn run(settings: RigSettings) -> Vec<f32> {
        let mut rigs = Rigs::new(no_ground);
        rigs.settings = RigSettings { rigLerpingEnabled: true, rigSmoothingEnabled: true, ..settings };
        let mut shown = Vec::new();
        for frame in 0..720 {
            let now = 100.0 + frame as f64 / 72.0;
            let truth = |t: f64| Sample { time: t, body: v3(((t - 100.0) * 5.0) as f32, 0.0, 0.0), ..Sample::default() };
            if frame % 7 == 0 {
                rigs.receive(1, 5, truth(now), now + 0.03);
            }
            let mut io = RemotePose {
                now: truth(now),
                sent: truth(now),
                head_offset: Vec3::ZERO,
                scale_factor: 1.0,
                size: 1.0,
                lerp_body: 0.155,
                lerp_fingers: 0.155,
                head_pos: Vec3::ZERO,
                fingers: std::ptr::null_mut(),
                finger_count: 0,
            };
            assert!(rigs.remote(1, &mut io, false, now + 0.03, 1.0 / 72.0));
            shown.push(io.now.body.x - truth(now).body.x);
        }
        shown
    }

    #[test]
    fn follows_smoothly() {
        for settings in [RigSettings::default(), RigSettings { rigInterpolation: 1.0, ..RigSettings::default() }, RigSettings { extrapolation: 1.0, ..RigSettings::default() }] {
            let gap = run(settings.clone());
            assert!(gap.iter().all(|g| g.is_finite() && g.abs() < 2.5), "{settings:?} {:?}", gap.last());
        }
        // Interpolation shows an even motion: the distance to the real spot hardly changes.
        let spread = |gap: Vec<f32>| {
            let end = &gap[400..];
            end.iter().cloned().fold(f32::MIN, f32::max) - end.iter().cloned().fold(f32::MAX, f32::min)
        };
        let even = spread(run(RigSettings { rigInterpolation: 1.0, ..RigSettings::default() }));
        let plain = spread(run(RigSettings::default()));
        assert!(even < 0.05 && even < plain, "{even} {plain}");
    }

    #[test]
    fn own_rig_settles_on_the_real_pose() {
        let mut rigs = Rigs::new(no_ground);
        rigs.settings = RigSettings { selfRigLerpingEnabled: true, selfExtrapolationOn: true, selfExtrapolation: 1.0, selfExaggerationOn: true, selfExaggeration: 1.0, selfRigInterpolation: 1.0, ..RigSettings::default() };
        let mut io = SelfPose::default();
        for frame in 0..600 {
            io = SelfPose { pos: [v3(1.0, 2.0, 3.0), v3(1.0, 2.5, 3.0), v3(0.5, 2.0, 3.0), v3(1.5, 2.0, 3.0)], rot: [Quat::euler(0.0, 40.0, 0.0); 4] };
            if frame < 100 {
                io.pos.iter_mut().for_each(|p| p.x += frame as f32 * 0.05);
            }
            assert!(rigs.own(&mut io, frame as f64 / 72.0, 1.0 / 72.0, frame));
            assert!(io.pos.iter().all(|p| p.is_finite()));
        }
        assert!(io.pos[2].distance(v3(0.5, 2.0, 3.0)) < 0.01, "{:?}", io.pos);
    }

    #[test]
    fn reads_the_settings_the_old_version_saved() {
        let old = r#"{"rigLerpingEnabled":true,"rigBodySmooth":2.5,"somethingElse":1}"#;
        let settings: RigSettings = serde_json::from_str(old).unwrap();
        assert!(settings.rigLerpingEnabled && settings.rigBodySmooth == 2.5 && settings.interpolationOn);
    }
}
