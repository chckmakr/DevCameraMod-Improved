//! DevImproved. Everything the mod decides and paints happens here. The C# side only loads this library,
//! tells it what the game looks like each frame and does what it answers.

pub mod app;
pub mod art;
pub mod math;
pub mod painter;
pub mod presence;
pub mod raster;
pub mod referee;
#[cfg(test)]
mod referee_tests;
pub mod rig;
pub mod scenes;
pub mod settings;
pub mod tags;
pub mod theme;
pub mod ui;
pub mod world;

use app::App;
use rig::{RemotePose, Sample, SelfPose};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use world::*;

/// Runs one call. An error in here must never take the game down with it.
///
/// # Safety
/// `app` must come from [`di_create`] and not be in use by another call.
unsafe fn call<T>(app: *mut App, fallback: T, work: impl FnOnce(&mut App) -> T) -> T {
    // SAFETY: promised by the caller.
    let Some(app) = (unsafe { app.as_mut() }) else { return fallback };
    catch_unwind(AssertUnwindSafe(|| work(app))).unwrap_or(fallback)
}

unsafe fn text(from: *const u16, len: i32) -> String {
    // SAFETY: the caller passes a valid pointer and length.
    if from.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(from, len.max(0) as usize) }) }
}

#[unsafe(no_mangle)]
pub extern "system" fn di_abi() -> i32 {
    ABI
}

/// Size of a struct on this side, so C# can check that its own layout is the same.
#[unsafe(no_mangle)]
pub extern "system" fn di_size(which: i32) -> i32 {
    let size = match which {
        0 => size_of::<RawPlayer>(),
        1 => size_of::<RawWorld>(),
        2 => size_of::<Host>(),
        3 => size_of::<Command>(),
        4 => size_of::<Output>(),
        5 => size_of::<Step>(),
        6 => size_of::<Item>(),
        7 => size_of::<DrawList>(),
        8 => size_of::<Sample>(),
        9 => size_of::<RemotePose>(),
        10 => size_of::<SelfPose>(),
        _ => 0,
    };
    size as i32
}

/// # Safety
/// `host` must be valid, and the texts must match their lengths.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_create(host: *const Host, folder: *const u16, folder_len: i32, rig: *const u16, rig_len: i32) -> *mut App {
    // SAFETY: promised by the caller.
    let Some(host) = (unsafe { host.as_ref() }) else { return std::ptr::null_mut() };
    // SAFETY: promised by the caller.
    let (folder, rig) = unsafe { (text(folder, folder_len), text(rig, rig_len)) };
    let folder = (!folder.is_empty()).then(|| PathBuf::from(folder));
    catch_unwind(AssertUnwindSafe(|| Box::into_raw(Box::new(App::new(*host, folder, &rig))))).unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `app` must come from [`di_create`] and may not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_destroy(app: *mut App) {
    if !app.is_null() {
        // SAFETY: promised by the caller.
        _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(app) })));
    }
}

/// Once per rendered frame. Returns 0 if something went wrong.
///
/// # Safety
/// All pointers must be valid. The answer stays valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_update(app: *mut App, world: *const RawWorld, out: *mut Output) -> i32 {
    // SAFETY: promised by the caller.
    unsafe {
        call(app, 0, |app| {
            app.w.read(&*world);
            *out = app.update();
            1
        })
    }
}

/// Once per physics step.
///
/// # Safety
/// All pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_step(app: *mut App, world: *const RawWorld, out: *mut Step) -> i32 {
    // SAFETY: promised by the caller.
    unsafe {
        call(app, 0, |app| {
            app.w.read(&*world);
            *out = app.step();
            1
        })
    }
}

/// Lays out the frame. Call after everything has moved.
///
/// # Safety
/// All pointers must be valid. The answer stays valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_draw(app: *mut App, world: *const RawWorld, out: *mut DrawList) -> i32 {
    // SAFETY: promised by the caller.
    unsafe {
        call(app, 0, |app| {
            app.w.read(&*world);
            app.paint();
            let front = &app.painter.front;
            *out = DrawList {
                items: app.draw.items.as_ptr(),
                text: app.draw.text.as_ptr(),
                picture: front.bytes.as_ptr(),
                count: app.draw.items.len() as i32,
                text_len: app.draw.text.len() as i32,
                picture_w: front.w as i32,
                picture_h: front.h as i32,
                picture_version: app.painter.version,
            };
            1
        })
    }
}

/// Fills white RGBA pixels with a rounded box, `radius * 2 + 2` pixels on each side. C# stretches its middle.
///
/// # Safety
/// `pixels` must be large enough.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_rounded(radius: i32, pixels: *mut u8) {
    if pixels.is_null() || radius < 0 {
        return;
    }
    let size = radius as usize * 2 + 2;
    // SAFETY: promised by the caller.
    let pixels = unsafe { std::slice::from_raw_parts_mut(pixels, size * size * 4) };
    let (r, far) = (radius as f32, size as f32 - radius as f32);
    let out = |at: usize| (r - at as f32 - 0.5).max(at as f32 + 0.5 - far).max(0.0);
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let cover = math::clamp01(r - out(i % size).hypot(out(i / size)) + 0.5);
        pixel.copy_from_slice(&[255, 255, 255, (cover * 255.0 + 0.5) as u8]);
    }
}

/// Shows a message that something on the C# side didn't work.
///
/// # Safety
/// `message` must match its length.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_notify(app: *mut App, message: *const u16, len: i32) {
    // SAFETY: promised by the caller.
    unsafe { call(app, (), |app| app.notify(text(message, len), referee::Tone::Warn)) }
}
/// How well the mod fits the running game: its version, how many links to it changed and then the
/// features that broke, one per line.
///
/// # Safety
/// `status` must match its length.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_status(app: *mut App, status: *const u16, len: i32) {
    // SAFETY: promised by the caller.
    unsafe {
        call(app, (), |app| {
            let status = text(status, len);
            let mut lines = status.lines();
            app.game_version = lines.next().unwrap_or_default().into();
            app.game_changes = lines.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            app.lost = lines.filter(|l| !l.is_empty()).map(Into::into).collect();
        })
    }
}

/// A new position of another player arrived over the network.
///
/// # Safety
/// All pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_rig_receive(app: *mut App, rig: i32, owner: i32, sample: *const Sample, now: f64) {
    // SAFETY: promised by the caller.
    unsafe { call(app, (), |app| app.rigs.receive(rig, owner, *sample, now)) }
}

/// Smooths another player. Returns 1 if the pose changed.
///
/// # Safety
/// All pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_rig_remote(app: *mut App, rig: i32, pose: *mut RemotePose, special: i32, now: f64, dt: f32) -> i32 {
    // SAFETY: promised by the caller.
    unsafe { call(app, 0, |app| i32::from(app.rigs.remote(rig, &mut *pose, special != 0, now, dt))) }
}

/// Smooths the caster's own gorilla. Returns 1 if the pose changed.
///
/// # Safety
/// All pointers must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn di_rig_own(app: *mut App, pose: *mut SelfPose, now: f64, dt: f32, frame: i32) -> i32 {
    // SAFETY: promised by the caller.
    unsafe { call(app, 0, |app| i32::from(app.rigs.own(&mut *pose, now, dt, frame))) }
}
