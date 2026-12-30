//! Paints the menu's scene on its own thread, so the game never waits for it.

use crate::math::Color;
use crate::raster::{Canvas, Frame, Pictures, Scene};
use crate::scenes::{self, View, WIDTH};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

/// Room around the window for its shadow and for things that stick out.
pub const MARGIN: f32 = 22.0;
pub const RADIUS: f32 = 16.0;

pub struct Job {
    pub view: View,
    pub scale: f32,
    pub border: Color,
}

#[derive(Default)]
pub struct Painting {
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    pub bytes: Vec<u8>,
}

pub struct Painter {
    jobs: Option<Sender<(Job, Vec<u8>)>>,
    done: Receiver<Painting>,
    thread: Option<JoinHandle<()>>,
    waiting: bool,
    spare: Vec<u8>,
    pub front: Painting,
    pub version: i32,
}

impl Painter {
    pub fn new() -> Self {
        let (jobs, todo) = channel();
        let (finished, done) = channel();
        let thread = std::thread::Builder::new().name("DevImproved scenery".into()).spawn(move || work(&todo, &finished)).ok();
        Self { jobs: thread.is_some().then_some(jobs), done, thread, waiting: false, spare: Vec::new(), front: Painting::default(), version: 0 }
    }

    /// Takes the finished picture, if there is one.
    pub fn collect(&mut self) {
        if let Ok(painting) = self.done.try_recv() {
            self.take(painting);
        }
    }

    /// For tests: waits until the picture is there.
    pub fn wait(&mut self) {
        if self.waiting && let Ok(painting) = self.done.recv() {
            self.take(painting);
        }
    }

    fn take(&mut self, painting: Painting) {
        self.spare = std::mem::replace(&mut self.front, painting).bytes;
        self.version = self.version.wrapping_add(1);
        self.waiting = false;
    }

    pub fn idle(&self) -> bool {
        !self.waiting && self.jobs.is_some()
    }

    pub fn ask(&mut self, job: Job) {
        if self.waiting {
            return;
        }
        if let Some(jobs) = &self.jobs {
            self.waiting = jobs.send((job, std::mem::take(&mut self.spare))).is_ok();
            if !self.waiting {
                // The thread is gone, so the menu goes on without a scene.
                self.jobs = None;
            }
        }
    }
}

impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            _ = thread.join();
        }
    }
}

fn work(todo: &Receiver<(Job, Vec<u8>)>, finished: &Sender<Painting>) {
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 4).clamp(1, 3));
    let (mut pictures, mut canvas) = (Pictures::new(), Canvas::new());
    let mut last = None;
    while let Ok((job, spare)) = todo.recv() {
        let kind = (job.view.season, job.scale.to_bits(), job.view.glass[2].to_bits());
        if last != Some(kind) {
            last = Some(kind);
            pictures.reset(job.scale);
        }
        let frame = Frame { scale: job.scale, margin: MARGIN, width: WIDTH, height: job.view.height, radius: RADIUS, glass: Some(job.view.sheet()), border: job.border };
        let (mut back, mut front) = (Scene::default(), Scene::default());
        scenes::paint(&mut pictures, &job.view, &mut back, &mut front);
        canvas.bytes = spare;
        canvas.render(&frame, &back, &front, 1.0, threads);
        let (w, h) = frame.size();
        if finished.send(Painting { w, h, scale: job.scale, bytes: std::mem::take(&mut canvas.bytes) }).is_err() {
            return;
        }
    }
}
