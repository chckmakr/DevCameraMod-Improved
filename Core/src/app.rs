//! The mod itself: camera modes, autopilot, hotkeys, leaderboard, timer, time of day and the referee's eyes.
//! The camera moves exactly as it did in the original mod, so its odd-looking formulas are on purpose.

use crate::presence::{self, Presence};
use crate::math::*;
use crate::painter::Painter;
use crate::referee::{Phase, Referee, SavedMatch, Seen, Tone};
use crate::rig::Rigs;
use crate::scenes::{Burst, Kind};
use crate::settings::{self, Settings, merge, write_file};
use crate::theme::{self, AUTO, BAD, GOOD, THEMES, Theme, WARN};
use crate::ui::{Draw, Ui};
use crate::world::*;
use std::collections::HashMap;
use std::path::PathBuf;

const ROUND_LIMIT: f64 = 180.0;
const FLY_ACCELERATION: f32 = 40.0;
const FLY_TURN: f32 = 120.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Regular,
    FirstPerson,
    Enhanced,
    Spectator,
    PlayerFocus,
}

pub const MODES: [Mode; 5] = [Mode::Regular, Mode::FirstPerson, Mode::Enhanced, Mode::Spectator, Mode::PlayerFocus];

/// The parts of the original leaderboard, in the order Native.cs knows them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Watching,
    LeftTeam,
    RightTeam,
    LeftPoints,
    RightPoints,
    Time,
    Lap,
    First,
    Second,
    Code,
    Header,
    WatchedColor,
}

/// The times to pick from, at the hour where the game's lighting is purely that one.
pub const TIMES: [(&str, f32); 6] = [("Night", 0.0), ("Sunrise", 6.25), ("Morning", 10.0), ("Noon", 12.0), ("Afternoon", 15.0), ("Sunset", 18.75)];

/// When each of the game's ten time slots starts: night, sunrise twice, 10am, noon, 3pm, sunset twice and night twice.
const SLOT_HOURS: [f32; 11] = [3.0, 5.5, 7.0, 10.0, 12.0, 15.0, 18.0, 19.5, 21.0, 24.0, 27.0];

/// From an hour to the game's time slot, with how far it is on the way to the next one.
fn time_slot(hour: f32) -> f32 {
    let hour = if hour < SLOT_HOURS[0] { hour + 24.0 } else { hour };
    let at = SLOT_HOURS.iter().rposition(|start| *start <= hour).unwrap_or(0).min(9);
    // Never quite 10, which would be the lightning.
    (at as f32 + (hour - SLOT_HOURS[at]) / (SLOT_HOURS[at + 1] - SLOT_HOURS[at])).clamp(0.0, 9.999)
}
struct Camera {
    clip: f32,
    fov: f32,
    speed_up: f32,
    cooldown: f64,
    pos: Vec3,
    /// Pitch and yaw. The original never rolls.
    angles: [f32; 2],
    rot: Quat,
    shown_pos: Vec3,
    shown_angles: [f32; 2],
    shown_rot: Quat,
    /// C# still has to put the camera back on its parent.
    go_home: bool,
    /// Start from wherever the camera is now.
    resync: bool,
}

pub struct Notice {
    pub text: String,
    pub tone: Tone,
    pub since: f64,
    pub until: f64,
}

pub struct App {
    pub host: Host,
    pub w: World,
    pub s: Settings,
    pub rigs: Rigs,
    pub referee: Referee,
    pub refereeing: bool,
    pub mode: Mode,
    pub first_person: bool,
    pub watched: Option<i32>,
    pub autopilot: bool,
    pub flying: bool,
    pub muted: bool,
    pub board_wanted: bool,
    pub board_ready: bool,
    pub board_on: bool,
    pub mask: i32,
    pub timing: bool,
    pub clock: f64,
    pub lap: f64,
    pub game_version: String,
    /// Things the game changed since the mod was built.
    pub game_changes: usize,
    /// Features a game update broke.
    pub lost: Vec<String>,
    pub presence: Option<Presence>,
    /// When the game was started, for the time Discord counts.
    since: u64,
    /// Seconds per frame, smoothed.
    pub frame_time: f32,
    pub notices: Vec<Notice>,
    pub bursts: Vec<Burst>,
    pub beat_at: f64,
    pub saved_match: Option<SavedMatch>,
    pub presets: [bool; 3],
    pub ui: Ui,
    pub painter: Painter,
    pub draw: Draw,
    pub widths: HashMap<(u64, i32, i32), f32>,
    folder: Option<PathBuf>,
    cam: Camera,
    auto_next: f64,
    auto_at: usize,
    pending_tag: Option<i32>,
    last_colored: HashMap<i32, bool>,
    /// Actor and smoothed frame rate, by player handle.
    hz: HashMap<i32, (i32, f32)>,
    board_next: f64,
    was_in_room: bool,
    saved_changes: u32,
    results_written: bool,
    board: [Option<(String, Color)>; 12],
    queue: Vec<(Do, i32, Color, String)>,
    sent_text: Vec<u16>,
    sent: Vec<Command>,
}

/// A name without anything that would change how the leaderboard draws it.
fn clean(name: &str) -> String {
    let name: String = name.chars().filter(|c| !matches!(c, '<' | '>') && !c.is_control()).collect();
    if name.is_empty() { "Player".into() } else { name }
}

pub fn shorten(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        return text.into();
    }
    let cut: String = text.chars().take(length.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// The clock as the original leaderboard writes it.
pub fn format_clock(seconds: f64) -> String {
    let hundredths = (seconds.abs() * 100.0) as i64;
    let sign = if seconds < 0.0 && hundredths > 0 { "-" } else { "" };
    let (whole, part) = (hundredths / 100, hundredths % 100);
    if whole >= 60 { format!("{sign}{}:{:02}.{part:02}", whole / 60, whole % 60) } else { format!("{sign}{whole:02}.{part:02}") }
}

impl App {
    pub fn new(host: Host, folder: Option<PathBuf>, rig: &str) -> Self {
        let mut app = Self {
            host,
            w: World::default(),
            s: Settings::default(),
            rigs: Rigs::new(host.ground),
            referee: Referee::new(),
            refereeing: false,
            mode: Mode::Regular,
            first_person: false,
            watched: None,
            autopilot: false,
            flying: false,
            muted: false,
            board_wanted: true,
            board_ready: false,
            board_on: false,
            mask: 0,
            timing: false,
            clock: -10.0,
            lap: -10.0,
            game_version: String::new(),
            game_changes: 0,
            lost: Vec::new(),
            presence: None,
            since: presence::now(),
            frame_time: 1.0 / 60.0,
            notices: Vec::new(),
            bursts: Vec::new(),
            beat_at: -100.0,
            saved_match: None,
            presets: [false; 3],
            ui: Ui::default(),
            painter: Painter::new(),
            draw: Draw::default(),
            widths: HashMap::new(),
            folder,
            cam: Camera {
                clip: 0.03,
                fov: 60.0,
                speed_up: 1.0,
                cooldown: 0.0,
                pos: Vec3::ZERO,
                angles: [0.0; 2],
                rot: Quat::IDENTITY,
                shown_pos: Vec3::ZERO,
                shown_angles: [0.0; 2],
                shown_rot: Quat::IDENTITY,
                go_home: false,
                resync: true,
            },
            auto_next: 0.0,
            auto_at: 0,
            pending_tag: None,
            last_colored: HashMap::new(),
            hz: HashMap::new(),
            board_next: 0.0,
            was_in_room: false,
            saved_changes: 0,
            results_written: false,
            board: Default::default(),
            queue: Vec::new(),
            sent_text: Vec::new(),
            sent: Vec::new(),
        };
        merge(&mut app.rigs.settings, rig);
        app.rigs.settings.clamp();
        app.load("DevImprovedSettings.json");
        app.presets = [1, 2, 3].map(|slot| app.path(&preset_file(slot)).is_some_and(|p| p.exists()));
        app.saved_match = app
            .path("DevImprovedMatch.json")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str::<SavedMatch>(&text).ok())
            .filter(|m| !m.over && !m.turns.is_empty());
        app.notify("DevImproved ready - press F1 for the menu", Tone::Info);
        app
    }

    // ---- Small helpers

    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme_index()]
    }

    fn theme_index(&self) -> usize {
        if self.s.themeIndex == AUTO { theme::for_day(self.w.day) } else { (self.s.themeIndex.max(0) as usize).min(THEMES.len() - 1) }
    }

    pub fn ask(&mut self, what: Do, arg: i32, text: impl Into<String>) {
        self.queue.push((what, arg, Color::CLEAR, text.into()));
    }

    pub fn click(&mut self) {
        self.ask(Do::Sound, 0, "");
    }

    pub fn tap(&mut self) {
        self.ask(Do::Sound, 1, "");
    }

    pub fn notify(&mut self, text: impl Into<String>, tone: Tone) {
        let seconds = match tone {
            Tone::Info => 3.0,
            Tone::Win => 9.0,
            _ => 5.0,
        };
        let text = text.into();
        self.notices.retain(|n| n.text != text);
        // Room for a call and what explains it, but never a wall of text over the match.
        if self.notices.len() == 3 {
            self.notices.remove(0);
        }
        self.notices.push(Notice { text, tone, since: self.w.real, until: self.w.real + seconds });
    }

    pub fn burst(&mut self, kind: Kind, x: f32, y: f32) {
        let at = self.scene_time();
        self.bursts.retain(|b| (0.0..b.life()).contains(&(at - b.at)));
        if self.bursts.len() < 10 {
            self.bursts.push(Burst { kind, x, y, at });
        }
    }

    /// Kept small, because 32 bits can't count smoothly for hours.
    pub fn scene_time(&self) -> f32 {
        (self.w.real % 7200.0) as f32
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        self.folder.as_ref().map(|f| f.join(name))
    }

    fn write(&mut self, name: &str, text: &str) -> bool {
        let Some(path) = self.path(name) else { return false };
        match write_file(&path, text) {
            Ok(()) => true,
            Err(error) => {
                self.ask(Do::Log, 1, format!("Could not save {name}: {error}"));
                false
            }
        }
    }

    fn save(&mut self, name: &str) -> bool {
        serde_json::to_string_pretty(&self.s).is_ok_and(|text| self.write(name, &text))
    }

    fn load(&mut self, name: &str) {
        if let Some(text) = self.path(name).and_then(|p| std::fs::read_to_string(p).ok())
            && !merge(&mut self.s, &text)
        {
            self.ask(Do::Log, 1, format!("{name} is damaged, so it was ignored"));
        }
        self.s.clamp();
    }

    pub fn save_settings(&mut self) {
        let text = if self.save("DevImprovedSettings.json") { "Settings saved" } else { "Could not save settings" };
        self.notify(text, Tone::Info);
    }

    pub fn load_settings(&mut self) {
        self.load("DevImprovedSettings.json");
        self.notify("Settings loaded", Tone::Info);
    }

    pub fn save_preset(&mut self, slot: usize) {
        let saved = self.save(&preset_file(slot));
        self.presets[slot - 1] |= saved;
        self.notify(if saved { format!("Preset {slot} saved") } else { "Could not save preset".into() }, Tone::Info);
    }

    pub fn load_preset(&mut self, slot: usize) {
        self.load(&preset_file(slot));
        self.notify(format!("Preset {slot} loaded"), Tone::Info);
    }

    pub fn save_rig(&mut self) {
        self.rigs.settings.clamp();
        if let Ok(text) = serde_json::to_string(&self.rigs.settings) {
            self.ask(Do::SaveRig, 0, text);
        }
    }

    // ---- Every rendered frame

    pub fn update(&mut self) -> Output {
        self.ui.typed.push_str(&self.w.typed);
        if self.w.is(flag::KEYBOARD) && !self.typing() {
            self.hotkeys();
        }
        let turn = if self.flying && self.w.is(flag::KEYBOARD) && !self.typing() { self.axis(Key::Right, Key::Left) * FLY_TURN * self.w.dt } else { 0.0 };
        self.referee.names = [self.s.leftTeamName.clone(), self.s.rightTeamName.clone()];
        self.referee.rules = self.s.rules();
        if self.refereeing {
            self.referee_tick();
        }
        self.timer_tick();
        self.keep_match();
        self.pass_time();
        // Averaged, or the number would be unreadable.
        if self.w.real_dt > 0.0 {
            self.frame_time = lerp(self.frame_time, self.w.real_dt, rate_alpha(3.0, self.w.real_dt));
        }
        self.room_tick();
        let wanted = self.s.discordStatus && !presence::APP_ID.is_empty();
        if wanted != self.presence.is_some() {
            self.presence = if wanted { Presence::start(self.since) } else { None };
        }
        self.rigs.follow_switches();
        self.notices.retain(|n| self.w.real < n.until);
        self.output(turn)
    }

    pub fn typing(&self) -> bool {
        self.ui.typing()
    }

    fn output(&mut self, turn: f32) -> Output {
        if self.cam.go_home {
            self.cam.go_home = false;
            self.cam.resync = true;
            self.ask(Do::CameraHome, 0, "");
        }
        self.sent_text.clear();
        self.sent.clear();
        let mut ends = Vec::with_capacity(self.queue.len());
        for (_, _, _, text) in &self.queue {
            self.sent_text.extend(text.encode_utf16());
            ends.push(self.sent_text.len());
        }
        let mut from = 0;
        for ((what, arg, color, _), end) in self.queue.drain(..).zip(ends) {
            // Pointers are taken once the text no longer moves.
            let text = self.sent_text[from..end].as_ptr();
            self.sent.push(Command { what: what as i32, arg, color, text, len: (end - from) as i32 });
            from = end;
        }
        let camera = self.mode != Mode::FirstPerson;
        let mut flags = 0;
        for (on, bit) in [
            (self.board_on, out::BOARD),
            (camera, out::CAMERA),
            (self.mode == Mode::Regular, out::VIRTUAL_CAMERA),
            // The camera is off in First Person mode, so hearing from it would be silent.
            (self.s.listener && camera, out::HEAR_CAMERA),
            (self.muted, out::MIC_MUTED),
            (self.flying, out::FLY),
            (self.s.timeOn, out::TIME),
            (self.s.uncapFps, out::UNCAP),
            (self.rigs.settings.rigLerpingEnabled, out::SMOOTH_OTHERS),
            (self.rigs.settings.selfRigLerpingEnabled, out::SMOOTH_SELF),
        ] {
            flags |= if on { bit } else { 0 };
        }
        Output {
            commands: self.sent.as_ptr(),
            count: self.sent.len() as i32,
            flags,
            mask: self.mask,
            turn,
            time: time_slot(self.s.timeHour),
        }
    }

    fn hotkeys(&mut self) {
        let w = |key| self.w.pressed(key);
        let [f1, f2, f3, f4, f5, f6, f7, f8] = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8].map(w);
        let (back, next, mic) = (w(Key::LeftCtrl), w(Key::RightCtrl), w(Key::T));
        if f1 {
            self.ui.toggle(self.w.real);
            self.tap();
        }
        if f2 {
            self.set_first_person(!self.first_person);
            self.tap();
        }
        if back || next {
            let at = MODES.iter().position(|m| *m == self.mode).unwrap_or(0);
            self.set_mode(MODES[if next { (at + 1).min(4) } else { at.saturating_sub(1) }]);
        }
        if f3 {
            self.s.nameTags = !self.s.nameTags;
            self.tap();
        }
        if f4 {
            self.show_board(!self.board_wanted);
            self.tap();
        }
        if f5 {
            self.set_fly(!self.flying);
            self.tap();
        }
        if f6 {
            self.set_autopilot(!self.autopilot);
        }
        if f7 {
            self.s.timeOn = !self.s.timeOn;
            self.tap();
        }
        if f8 {
            self.set_referee(!self.refereeing);
        }
        if self.mode == Mode::PlayerFocus
            && let Some(digit) = self.w.digit()
        {
            self.autopilot = false;
            self.watch(digit);
        }
        if mic {
            self.set_mic(!self.muted);
        }
        if self.board_on {
            self.score_keys();
            self.timer_keys();
        }
    }

    fn score_keys(&mut self) {
        for (key, team, change) in [(Key::F, 0, 1), (Key::G, 0, -1), (Key::H, 1, 1), (Key::J, 1, -1)] {
            if self.w.pressed(key) {
                self.adjust_score(team, change);
                self.click();
            }
        }
    }

    pub fn adjust_score(&mut self, team: usize, change: i32) {
        let score = &mut self.referee.score[team];
        *score = (*score + change).max(0);
    }

    fn timer_keys(&mut self) {
        let [v, b, n, m] = [Key::V, Key::B, Key::N, Key::M].map(|key| self.w.pressed(key));
        if self.refereeing {
            // The referee owns the clock: only starting and replaying a round make sense.
            if v && !self.referee.running() {
                self.force_round();
            }
            if n {
                self.referee.replay();
            }
            return;
        }
        if v {
            self.timing = true;
            self.click();
            self.tap();
        }
        if b {
            self.timing = !self.timing;
            self.click();
        }
        if n {
            self.reset_timer();
            self.click();
        }
        if m {
            self.lap = self.clock;
            self.click();
        }
    }

    pub fn reset_timer(&mut self) {
        self.timing = false;
        self.clock = -10.0;
    }

    pub fn set_mic(&mut self, muted: bool) {
        if self.w.is(flag::MIC_READY) && muted != self.muted {
            self.muted = muted;
            self.click();
        }
    }

    pub fn show_board(&mut self, show: bool) {
        self.board_wanted = show;
        self.board_on = show && self.board_ready;
    }

    pub fn set_first_person(&mut self, on: bool) {
        self.first_person = on;
        self.ask(Do::CameraHome, 0, "");
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.click();
        if mode != Mode::PlayerFocus {
            self.autopilot = false;
        }
        self.change_mode(mode);
    }

    fn change_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.board_on = false;
        self.board_ready = false;
        self.first_person = false;
        self.watched = None;
        self.pending_tag = None;
        self.cam.cooldown = 0.0;
        self.cam.go_home = true;
    }

    pub fn watch(&mut self, index: usize) {
        if !self.w.is(flag::IN_ROOM) {
            self.watched = None;
        } else if let Some(player) = self.w.players.get(index) {
            self.watched = Some(player.handle);
        }
    }

    pub fn set_autopilot(&mut self, on: bool) {
        self.autopilot = on;
        if on {
            self.change_mode(Mode::PlayerFocus);
            self.auto_next = 0.0;
            self.last_colored.clear();
        }
        self.tap();
    }

    pub fn set_autopilot_mode(&mut self, mode: usize) {
        self.s.autopilotMode = mode as i32;
        self.auto_next = 0.0;
    }

    // ---- Timer, leaderboard and room

    /// Keeps counting while the leaderboard is hidden.
    fn timer_tick(&mut self) {
        let limit = if self.refereeing { self.s.refTimeLimit } else { ROUND_LIMIT };
        if self.timing && !self.refereeing {
            self.clock += self.w.dt as f64;
            self.timing = self.clock <= ROUND_LIMIT;
        }
        let gap = self.clock - self.lap;
        let grey = Color::new(0.5, 0.5, 0.5, 1.0);
        let (yellow, cyan, red, green) = (Color::new(1.0, 0.92, 0.016, 1.0), rgb(0x00FFFF), rgb(0xFF0000), rgb(0x00FF00));
        let (time, lap) = if self.clock < 0.0 {
            (grey, red)
        } else if self.clock > limit {
            (cyan, green)
        } else {
            (Color::WHITE, if gap >= 2.0 { green } else if gap >= -2.0 { yellow } else { red })
        };
        self.set_board(Slot::Time, format_clock(self.clock), time);
        self.set_board(Slot::Lap, format_clock(self.lap), lap);
        self.set_board(Slot::LeftTeam, self.s.leftTeamName.clone(), Color::CLEAR);
        self.set_board(Slot::RightTeam, self.s.rightTeamName.clone(), Color::CLEAR);
        self.set_board(Slot::LeftPoints, self.referee.score[0].to_string(), Color::CLEAR);
        self.set_board(Slot::RightPoints, self.referee.score[1].to_string(), Color::CLEAR);
    }

    /// Changes a part of the leaderboard. A clear colour leaves the colour alone.
    fn set_board(&mut self, slot: Slot, text: String, color: Color) {
        let index = slot as usize;
        let (old_text, old_color) = match &self.board[index] {
            Some((text, color)) => (Some(text.as_str()), Some(*color)),
            None => (None, None),
        };
        let (new_text, new_color) = (old_text != Some(text.as_str()), old_color != Some(color));
        if !new_text && !new_color {
            return;
        }
        if new_text && slot != Slot::WatchedColor {
            self.queue.push((Do::BoardText, index as i32, Color::CLEAR, text.clone()));
        }
        if new_color && (color != Color::CLEAR || slot == Slot::WatchedColor) {
            self.queue.push((Do::BoardColor, index as i32, color, String::new()));
        }
        self.board[index] = Some((text, color));
    }

    fn room_tick(&mut self) {
        let in_room = self.w.is(flag::IN_ROOM);
        if in_room {
            if self.w.time >= self.board_next {
                self.board_next = self.w.time + 0.25;
                self.write_board();
                self.update_hz();
            }
        } else if self.was_in_room {
            self.set_board(Slot::First, String::new(), Color::CLEAR);
            self.set_board(Slot::Second, String::new(), Color::CLEAR);
            self.hz.clear();
            self.watched = None;
            self.pending_tag = None;
            self.last_colored.clear();
            self.referee.interrupt();
        }
        self.was_in_room = in_room;
    }

    fn write_board(&mut self) {
        let theme = self.theme();
        // The leaderboard is always dark, so a light theme's colours have to be lifted.
        let accent = if theme.light() { theme.highlight.lerp(Color::WHITE, 0.4) } else { theme.highlight }.hex();
        let plain = if theme.light() { "FFFFFF".into() } else { theme.text.hex() };
        self.set_board(Slot::Code, String::new(), Color::CLEAR);
        let header = if self.mode == Mode::PlayerFocus {
            String::new()
        } else {
            let ping = self.w.ping;
            let color = if ping < 80 { "6BE06B" } else if ping < 150 { "E0C84C" } else { "E06B6B" };
            let bar = "<color=#6E6E7E>|</color>";
            format!(
                "<b><color=#{accent}>SCRIM</color></b>   {bar}   <color=#{accent}>PLAYERS</color> <color=#{plain}>{}</color>   {bar}   <color=#{accent}>PING</color> <color=#{color}>{ping}ms</color>",
                self.w.players.len()
            )
        };
        self.set_board(Slot::Header, header, Color::CLEAR);
        let mut sides = [String::new(), String::new()];
        for (i, player) in self.w.players.iter().enumerate() {
            let name: String = clean(&player.name).to_uppercase().chars().take(14).collect();
            // The number key that selects this player: 1 to 9, then 0.
            let key = if i < 10 { ((i + 1) % 10).to_string() } else { "-".into() };
            let watched = self.watched == Some(player.handle);
            let key_color = if watched { accent.as_str() } else { "A8A8B4" };
            let bad = BAD.hex();
            let name_color = if player.colored { bad.as_str() } else if watched { accent.as_str() } else { "FFFFFF" };
            sides[usize::from(i >= 5)] += &format!("<color=#{key_color}>{key}</color> <color=#{}>//</color> <color=#{name_color}>{name}</color>\n", player.color.readable().hex());
        }
        let [first, second] = sides;
        self.set_board(Slot::First, first, Color::CLEAR);
        self.set_board(Slot::Second, second, Color::CLEAR);
    }

    fn show_watched(&mut self) {
        self.board_ready = true;
        self.board_on = self.board_wanted;
        let Some(player) = self.watched.and_then(|h| self.w.player(h)) else {
            self.set_board(Slot::Watching, String::new(), Color::CLEAR);
            self.set_board(Slot::WatchedColor, String::new(), Color::CLEAR);
            return;
        };
        let (word, color) = if player.colored { ("TAGGER", BAD) } else { ("SURVIVOR", GOOD) };
        let (text, shade) = (format!("{}\n<color=#{}>{word}</color>", clean(&player.name), color.hex()), player.color);
        self.set_board(Slot::Watching, text, Color::CLEAR);
        self.set_board(Slot::WatchedColor, String::new(), shade);
    }

    fn update_hz(&mut self) {
        for player in self.w.players.iter().filter(|p| p.owned) {
            // The game reuses rigs, so start again when a different player owns one.
            let entry = self.hz.entry(player.handle).or_insert((player.actor, 0.0));
            if entry.0 != player.actor {
                *entry = (player.actor, 0.0);
            }
            if player.hz > 0 {
                entry.1 = if entry.1 <= 0.0 { player.hz as f32 } else { lerp(entry.1, player.hz as f32, 0.2) };
            }
        }
    }

    pub fn hz_text(&self, player: &Player) -> String {
        match self.hz.get(&player.handle) {
            Some(&(_, hz)) if hz > 0.0 => format!("{hz:.0} Hz"),
            _ => "-- Hz".into(),
        }
    }

    pub fn platform_text(player: &Player) -> String {
        let name = player.platform.to_uppercase();
        let has = |part: &str| name.contains(part);
        if name.is_empty() {
            "?".into()
        } else if has("STEAM") {
            "Steam".into()
        } else if has("QUEST") || has("ANDROID") {
            "Quest".into()
        } else if has("OCULUS") || has("RIFT") {
            "Meta PC".into()
        } else {
            shorten(&player.platform, 10)
        }
    }

    pub fn display_name(player: &Player) -> String {
        // The game's filtered name when it has one.
        clean(if player.shown.is_empty() { &player.name } else { &player.shown }).to_uppercase()
    }

    // ---- Referee

    pub fn set_referee(&mut self, on: bool) {
        if on == self.refereeing {
            return;
        }
        if !on {
            self.referee.replay();
            self.referee.calls.clear();
        }
        self.refereeing = on;
        self.reset_timer();
        self.lap = -10.0;
        self.notify(if on { "Auto referee on" } else { "Auto referee off" }, Tone::Info);
        self.tap();
    }

    /// Who is tagged, straight from the game mode: player colours only catch up about once a second.
    pub fn seen(&self) -> Vec<Seen> {
        let infection = self.w.is(flag::INFECTION);
        // The user ID stays the same when a player reconnects; the actor number doesn't.
        let id = |p: &Player| if p.id.is_empty() { format!("#{}", p.actor) } else { p.id.clone() };
        self.w
            .players
            .iter()
            .filter(|p| p.owned)
            .map(|p| Seen {
                id: id(p),
                name: clean(&p.name),
                tagged: if infection { p.infected } else { p.colored },
                by: self.w.players.iter().find(|t| t.owned && t.actor == p.by).map(id),
                pos: p.head,
            })
            .collect()
    }

    fn referee_tick(&mut self) {
        let seen = self.seen();
        self.referee.blocker = if !self.w.is(flag::IN_ROOM) {
            Some("Join a room to play a scrim".into())
        } else if !self.w.is(flag::INFECTION) {
            Some("The room needs to be in Infection".into())
        } else if self.w.is(flag::TAG_ONLY) {
            Some(format!("Infection needs at least {} players", self.w.threshold))
        } else {
            None
        };
        // Real time: Unity's own clock is capped, so it would fall behind after a freeze.
        self.referee.tick(self.w.real_dt.max(0.0) as f64, &seen);
        self.clock = self.referee.clock;
        self.timing = self.referee.running();
        self.lap = self.referee.time_to_beat().unwrap_or(-10.0);
        for (text, tone) in std::mem::take(&mut self.referee.calls) {
            match tone {
                Tone::Tick => self.beat_at = self.w.real,
                Tone::Catch => self.burst(Kind::Tag, 280.0, self.ui.height() - 60.0),
                Tone::Point => self.burst(Kind::Point, 280.0, self.ui.height() - 40.0),
                Tone::Win => self.burst(Kind::Win, 280.0, self.ui.height() - 40.0),
                _ => {}
            }
            match tone {
                Tone::Tick | Tone::Catch => self.click(),
                Tone::Go | Tone::Point | Tone::Win => self.tap(),
                _ => {}
            }
            if !text.is_empty() {
                self.ask(Do::Log, 0, format!("Ref: {text}"));
                self.notify(text, tone);
            }
        }
    }

    pub fn force_round(&mut self) {
        if let Err(problem) = self.referee.force_start() {
            self.notify(problem, Tone::Warn);
        }
    }

    /// Writes the match down after every turn, so a crash doesn't lose it.
    fn keep_match(&mut self) {
        if self.referee.changes == self.saved_changes {
            return;
        }
        self.saved_changes = self.referee.changes;
        if self.referee.turns.is_empty() {
            self.results_written = false;
            return;
        }
        self.saved_match = None;
        if let Ok(text) = serde_json::to_string(&self.referee.save()) {
            self.write("DevImprovedMatch.json", &text);
        }
        let over = self.referee.phase == Phase::MatchOver;
        if over && !self.results_written {
            self.write_results();
        }
        self.results_written = over;
    }

    fn write_results(&mut self) {
        let Some(folder) = self.path("DevImproved Results") else { return };
        if std::fs::create_dir_all(&folder).is_err() {
            return;
        }
        let safe = |name: String| name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect::<String>();
        let (day, minute) = (self.w.day, self.w.minute);
        let name = format!(
            "DevImproved Results/{}-{:02}-{:02} {:02}.{:02} {} vs {}.txt",
            day / 10000,
            day / 100 % 100,
            day % 100,
            minute / 100,
            minute % 100,
            safe(self.referee.team_name(0)),
            safe(self.referee.team_name(1))
        );
        let report = self.referee.report().replace('\n', "\r\n");
        self.write(&name, &report);
    }

    pub fn resume_match(&mut self) {
        let Some(saved) = self.saved_match.take() else { return };
        self.referee.restore(saved);
        let [left, right] = self.referee.names.clone();
        (self.s.leftTeamName, self.s.rightTeamName) = (left, right);
        self.s.clamp();
        self.notify("Match resumed", Tone::Info);
    }

    pub fn swap_sides(&mut self) {
        self.referee.swap_sides();
        std::mem::swap(&mut self.s.leftTeamName, &mut self.s.rightTeamName);
    }

    // ---- Time of day

    pub fn set_hour(&mut self, hour: f32) {
        self.s.timeHour = hour;
        self.s.timeOn = true;
    }

    fn pass_time(&mut self) {
        if self.s.timeOn && self.s.timePasses {
            self.s.timeHour = (self.s.timeHour + self.w.dt * 24.0 / self.day_length()) % 24.0;
        }
    }

    /// In seconds. The saved number is one of six phases.
    pub fn day_length(&self) -> f32 {
        self.s.timePhase.max(2.0) * 6.0
    }
    // ---- Moving the caster's gorilla

    pub fn set_fly(&mut self, on: bool) {
        if on == self.flying {
            return;
        }
        // Offline and private rooms only: moving like this in a public lobby would be cheating.
        if on && !self.w.is(flag::CAN_FLY) {
            return self.notify("Gorilla movement only works in private rooms", Tone::Warn);
        }
        self.flying = on;
    }

    fn fly_velocity(&self) -> Vec3 {
        if !self.w.is(flag::KEYBOARD) || self.typing() {
            return Vec3::ZERO;
        }
        let ahead = v3(self.axis(Key::D, Key::A), 0.0, self.axis(Key::W, Key::S));
        let mut way = Quat::euler(0.0, self.w.view_yaw, 0.0).rotate(ahead);
        way.y = self.axis(Key::E, Key::Q);
        way.clamped(1.0) * (self.s.flySpeed * if self.w.held(Key::Shift) { 2.0 } else { 1.0 })
    }

    // ---- Every physics step

    fn axis(&self, plus: Key, minus: Key) -> f32 {
        f32::from(self.w.held(plus)) - f32::from(self.w.held(minus))
    }

    /// Camera keys. They are ignored while typing or while they are moving the gorilla.
    fn camera_axis(&self, plus: Key, minus: Key) -> f32 {
        if self.typing() || self.flying { 0.0 } else { self.axis(plus, minus) }
    }

    pub fn step(&mut self) -> Step {
        if self.watched.is_some_and(|h| self.w.player(h).is_none()) {
            self.watched = None;
        }
        let mut step = Step { parent: parent::KEEP, moved: 0, local: 0, flying: 0, pos: Vec3::ZERO, rot: Quat::IDENTITY, near: 0.0, fov: 0.0, velocity: Vec3::ZERO };
        self.lens();
        // Wait until C# has put the camera back, or it would start from the wrong place.
        if self.w.is(flag::KEYBOARD) && !self.cam.go_home {
            if self.cam.resync {
                self.cam.resync = false;
                self.cam.pos = self.w.cam;
                self.cam.shown_pos = self.w.cam;
                self.cam.angles = [self.w.cam_euler.x, self.w.cam_euler.y];
                self.cam.shown_angles = self.cam.angles;
            }
            match self.mode {
                Mode::Spectator => self.spectate(&mut step),
                Mode::Enhanced => {
                    self.move_offset();
                    if let Some(own) = self.w.own.clone() {
                        self.follow(&mut step, Some(&own));
                    }
                }
                Mode::PlayerFocus => {
                    self.focus(&mut step);
                    self.move_offset();
                }
                _ => {}
            }
        }
        step.near = self.cam.clip;
        step.fov = self.cam.fov;
        if self.flying {
            if !self.w.is(flag::CAN_FLY) {
                self.set_fly(false);
                self.notify("Gorilla movement turned off: this is a public room", Tone::Warn);
            } else if self.w.is(flag::BODY) {
                // Speed, not teleporting: the game's own collision still stops the gorilla at walls.
                step.flying = 1;
                step.velocity = self.w.velocity.towards(self.fly_velocity(), FLY_ACCELERATION * self.w.dt);
            }
        }
        step
    }

    fn lens(&mut self) {
        let in_room = self.w.is(flag::IN_ROOM);
        let own = self.w.own.as_ref().map_or(1.0, |p| p.scale);
        let watched = self.watched.and_then(|h| self.w.player(h)).map(|p| p.scale);
        let (clip, fov) = (self.s.clipPlane, self.s.fov);
        if let Some(scale) = watched {
            let to = match self.mode {
                Mode::Enhanced if in_room => clip * own,
                Mode::PlayerFocus => clip * scale,
                Mode::Regular => 0.01,
                _ => clip,
            };
            self.cam.clip = lerp(self.cam.clip, to, 0.075);
        }
        let to = match (self.mode, watched) {
            (Mode::Enhanced, _) if in_room => fov * own,
            (Mode::PlayerFocus, Some(scale)) => fov * scale,
            (Mode::Regular, _) => 60.0,
            _ => fov,
        };
        self.cam.fov = lerp(self.cam.fov, to, 0.075);
    }

    fn move_offset(&mut self) {
        let by = self.s.currentSpeed * self.cam.speed_up * 0.015 / self.w.dt.max(1e-4) * 0.005;
        let mut forward = self.camera_axis(Key::W, Key::S);
        let mut right = -self.camera_axis(Key::A, Key::D);
        let mut up = self.camera_axis(Key::E, Key::Q);
        if self.w.is(flag::PAD) {
            forward += self.w.pad[1];
            right -= self.w.pad[0];
            up -= self.axis(Key::PadLeft, Key::PadRight);
        }
        self.s.forward += forward * by;
        self.s.right += right * by;
        self.s.up += up * by;
    }

    fn spectate(&mut self, step: &mut Step) {
        self.cam.speed_up = if self.w.held(Key::Shift) { 3.0 } else { 1.0 };
        let speed = self.s.currentSpeed * self.cam.speed_up * 0.015;
        let mut ahead = self.camera_axis(Key::W, Key::S);
        let mut side = self.camera_axis(Key::D, Key::A);
        let mut up = self.camera_axis(Key::Q, Key::E);
        let mut pitch = self.camera_axis(Key::Down, Key::Up);
        let mut yaw = self.camera_axis(Key::Right, Key::Left);
        if self.w.is(flag::PAD) {
            let [x, y, turn_x, turn_y] = self.w.pad;
            ahead += y;
            side += x;
            up += self.axis(Key::PadLeft, Key::PadRight);
            pitch -= turn_y;
            yaw += turn_x;
        }
        self.cam.pos += self.w.cam_rot.rotate(v3(side, up, ahead)) * speed;
        let (move_by, turn_by) = self.pace();
        let c = &mut self.cam;
        c.shown_pos = c.shown_pos.lerp(c.pos, move_by);
        for (i, turn) in [pitch, yaw].into_iter().enumerate() {
            c.angles[i] += turn * speed * 8.5;
            c.shown_angles[i] = lerp(c.shown_angles[i], c.angles[i], turn_by);
        }
        step.moved = 1;
        step.pos = c.shown_pos;
        step.rot = Quat::euler(c.shown_angles[0], c.shown_angles[1], 0.0);
    }

    /// How far the camera and its rotation go towards their target in one step.
    fn pace(&self) -> (f32, f32) {
        (self.s.cameraLerp - self.w.dt, self.s.quatLerp - self.w.dt)
    }

    fn follow(&mut self, step: &mut Step, player: Option<&Player>) {
        if self.w.time >= self.cam.cooldown {
            self.cam.cooldown = self.w.time + 0.025;
            step.parent = parent::HOME;
            if let Some(p) = player {
                let offset = v3(self.s.right, self.s.up, self.s.forward);
                let (base, turn) = if self.s.tracker { (p.head, p.head_rot) } else { (p.body, p.body_rot) };
                self.cam.pos = base + turn.rotate(offset);
                self.cam.rot = Quat::look(p.head - self.cam.pos);
            }
        }
        let (move_by, turn_by) = self.pace();
        let c = &mut self.cam;
        c.shown_pos = c.shown_pos.lerp(c.pos, move_by);
        c.shown_rot = c.shown_rot.slerp(c.rot, turn_by);
        step.moved = 1;
        step.pos = c.shown_pos;
        step.rot = c.shown_rot;
    }

    fn focus(&mut self, step: &mut Step) {
        self.autopilot_tick();
        self.show_watched();
        let player = self.watched.and_then(|h| self.w.player(h)).cloned();
        if !self.first_person {
            return self.follow(step, player.as_ref());
        }
        // Nobody to look through: stay where the camera is.
        let Some(p) = player else {
            step.parent = parent::HOME;
            step.moved = 1;
            step.pos = self.w.cam;
            step.rot = self.w.cam_rot;
            return;
        };
        let back = p.head_rot.inverse();
        let pos = back.rotate(self.w.cam - p.head) * (1.0 / p.head_scale.abs().max(1e-4));
        step.parent = p.handle;
        step.moved = 1;
        step.local = 1;
        step.pos = pos.lerp(v3(0.0, 0.12, 0.0), self.s.cameraLerp);
        step.rot = (back * self.w.cam_rot).slerp(Quat::IDENTITY, self.s.quatLerp);
    }

    // ---- Autopilot

    fn autopilot_tick(&mut self) {
        if !self.autopilot || !self.w.is(flag::IN_ROOM) || self.w.players.is_empty() {
            return;
        }
        let ready = self.w.time >= self.auto_next;
        if self.s.autopilotMode == 0 {
            self.follow_new_tags();
        }
        // With one runner left in a scrim, that is the one everybody wants to see.
        let last = self.last_runner().filter(|_| self.s.autopilotMode < 2 && self.pending_tag.is_none());
        if let Some(last) = last {
            if ready {
                self.watched = Some(last);
            }
        } else if self.s.autopilotMode == 1 && ready {
            self.auto_next = self.w.time + self.s.autoDwell.max(0.5) as f64;
            self.watched = self.busiest_runner().or(self.watched);
        } else if self.s.autopilotMode == 2 && ready {
            self.auto_next = self.w.time + self.s.autoDwell.max(0.5) as f64;
            let count = self.w.players.len();
            for _ in 0..count {
                self.auto_at = (self.auto_at + 1) % count;
                if !self.w.players[self.auto_at].local {
                    self.watched = Some(self.w.players[self.auto_at].handle);
                    break;
                }
            }
        }
        if self.watched.is_none() {
            self.watched = self.w.players.iter().find(|p| !p.local).map(|p| p.handle);
        }
    }

    fn last_runner(&self) -> Option<i32> {
        let id = self.referee.last_runner().filter(|_| self.refereeing)?;
        self.w.players.iter().find(|p| p.id == id || (p.id.is_empty() && id == format!("#{}", p.actor))).map(|p| p.handle)
    }

    fn follow_new_tags(&mut self) {
        for player in self.w.players.iter().filter(|p| !p.local) {
            if self.last_colored.insert(player.handle, player.colored) == Some(false) && player.colored {
                // Remembered, or a tag during the waiting time would be missed.
                self.pending_tag = Some(player.handle);
            }
        }
        if self.w.time >= self.auto_next
            && let Some(tagged) = self.pending_tag.take()
            && self.w.player(tagged).is_some()
        {
            self.watched = Some(tagged);
            self.auto_next = self.w.time + (self.s.autoDwell * 0.25).max(0.4) as f64;
        }
    }

    /// The runner with the most taggers close by, and the closest one if that is a tie.
    fn busiest_runner(&self) -> Option<i32> {
        let mut best = None;
        for runner in self.w.players.iter().filter(|p| !p.local && !p.colored) {
            let (mut count, mut nearest) = (0, f32::MAX);
            for tagger in self.w.players.iter().filter(|p| !p.local && p.colored) {
                let far = runner.head.distance(tagger.head);
                if far <= self.s.autoRadius {
                    count += 1;
                    nearest = nearest.min(far);
                }
            }
            if count > 0 && best.is_none_or(|(c, n, _)| count > c || (count == c && nearest < n)) {
                best = Some((count, nearest, runner.handle));
            }
        }
        best.map(|(_, _, handle)| handle)
    }

    // ---- Small overlays

    /// Colour for the clock in the menu.
    pub fn clock_color(&self) -> Color {
        let theme = self.theme();
        let limit = if self.refereeing { self.s.refTimeLimit } else { ROUND_LIMIT };
        if self.clock < 0.0 { theme.muted } else if self.clock > limit { theme.ink(GOOD) } else { theme.text }
    }

    pub fn tone_color(&self, tone: Tone) -> Color {
        match tone {
            Tone::Info | Tone::Tick => self.theme().accent,
            Tone::Go | Tone::Point | Tone::Win => GOOD,
            Tone::Catch => BAD,
            Tone::Warn => WARN,
        }
    }
}

pub fn reset_offset(s: &mut Settings) {
    (s.forward, s.right, s.up) = (settings::FORWARD, settings::RIGHT, settings::UP);
}

fn preset_file(slot: usize) -> String {
    format!("DevImprovedCast_{slot}.json")
}

#[cfg(test)]
mod time_tests {
    use super::*;

    #[test]
    fn hours_match_the_games_slots() {
        // Each pick shows one lighting only: a whole slot, or halfway between two that look the same.
        let slots = TIMES.map(|(_, hour)| time_slot(hour));
        assert_eq!(slots, [9.0, 1.5, 3.0, 4.0, 5.0, 6.5]);
        assert_eq!(time_slot(0.0), time_slot(24.0));
    }

    #[test]
    fn a_day_never_jumps() {
        let mut last = time_slot(3.0);
        for i in 1..2400 {
            let slot = time_slot((3.0 + i as f32 * 0.01) % 24.0);
            assert!(slot >= last && slot - last < 0.02 && slot < 10.0, "{i}: {last} to {slot}");
            last = slot;
        }
        assert!(last > 9.9);
    }
}
