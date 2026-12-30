//! Runs a scrim. Each set, both teams take a turn tagging the other, and the faster team gets the point.
//!
//! It only knows what [`Seen`] tells it, so every rule can be tested without the game.

use crate::math::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// A rig can vanish for a moment while the game reloads it.
const LEAVE_GRACE: f64 = 1.5;
/// Players only become untagged when the game restarts; wait a little in case it is a glitch.
const UNTAG_GRACE: f64 = 0.5;
const READY_HOLD: f64 = 1.0;
/// Tags reach this PC in network updates, so times this close can't be told apart.
const CLOSE_CALL: f64 = 0.25;
/// Taggers may still shuffle into place at the start of the countdown.
const SETTLE: f64 = 2.0;
const FALSE_START: f32 = 3.0;
/// The game itself refuses tags from further away than this.
const TAG_REACH: f32 = 6.0;
const JUMP: f32 = 8.0;
const TRAIL: f64 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Setup,
    Countdown,
    Live,
    MatchOver,
}

/// What the referee sees of one player this frame.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub id: String,
    pub name: String,
    pub tagged: bool,
    /// Who the game says tagged them last.
    pub by: Option<String>,
    pub pos: Vec3,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub team: usize,
    #[serde(skip)]
    pub tagged: bool,
    /// Out of the room for longer than the grace time.
    #[serde(skip)]
    pub left: bool,
    /// Caught this round. Stays set until the next round.
    #[serde(skip)]
    pub caught: bool,
    #[serde(skip)]
    missing: f64,
    #[serde(skip)]
    untagged: f64,
    #[serde(skip)]
    trail: VecDeque<(f64, Vec3)>,
    #[serde(skip)]
    post: Option<Vec3>,
    #[serde(skip)]
    called: bool,
    #[serde(skip)]
    jumped: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Catch {
    pub runner: String,
    pub runner_name: String,
    /// Empty when nobody did it, such as falling into a hazard or leaving.
    pub tagger: String,
    pub tagger_name: String,
    pub at: f64,
}

/// One team's go at tagging the other.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Turn {
    pub team: usize,
    pub time: f64,
    pub caught: usize,
    pub runners: usize,
    pub catches: Vec<Catch>,
    /// Runners who were never caught, as id and name.
    pub survivors: Vec<(String, String)>,
    /// Things the caster may want to check in the replay.
    pub notes: Vec<String>,
    /// How long the frame took in which the turn ended.
    doubt: f64,
    /// Set on the second turn of a set when the caster changed the result.
    ruling: Option<i32>,
}

impl Turn {
    pub fn cleared(&self) -> bool {
        self.caught >= self.runners
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stat {
    pub id: String,
    pub name: String,
    pub team: usize,
    pub tags: usize,
    /// Seconds stayed untagged, over all rounds as a runner.
    pub survived: f64,
    pub runs: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Info,
    Tick,
    Go,
    Catch,
    Point,
    Win,
    Warn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum FalseStart {
    Ignore,
    #[default]
    Warn,
    Replay,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub head_start: f64,
    pub time_limit: f64,
    /// Points to win, or the number of sets when the total time decides.
    pub first_to: i32,
    pub total_time: bool,
    pub auto_start: bool,
    /// Replay the round when someone leaves, instead of counting a runner as caught.
    pub replay_on_leave: bool,
    pub false_start: FalseStart,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            head_start: 10.0,
            time_limit: 180.0,
            first_to: 5,
            total_time: false,
            auto_start: true,
            replay_on_leave: true,
            false_start: FalseStart::Warn,
        }
    }
}

/// What is written to disk after every turn, so a crash doesn't lose the match.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedMatch {
    pub names: [String; 2],
    pub score: [i32; 2],
    pub members: Vec<Member>,
    pub turns: Vec<Turn>,
    pub over: bool,
}

pub struct Referee {
    pub rules: Rules,
    pub names: [String; 2],
    pub score: [i32; 2],
    pub members: Vec<Member>,
    pub turns: Vec<Turn>,
    pub phase: Phase,
    pub clock: f64,
    pub tagging: usize,
    /// Why the game itself isn't ready for a round.
    pub blocker: Option<String>,
    /// Announcements since they were last taken.
    pub calls: Vec<(String, Tone)>,
    /// The round being played.
    pub live: Turn,
    /// Goes up whenever the saved match is out of date.
    pub changes: u32,
    others: usize,
    need_restart: bool,
    ready: f64,
    ready_team: Option<usize>,
    now: f64,
}

pub fn format_time(seconds: f64) -> String {
    let hundredths = (seconds * 100.0 + 1e-6) as i64;
    let whole = hundredths / 100;
    let part = hundredths % 100;
    if whole >= 60 { format!("{}:{:02}.{part:02}", whole / 60, whole % 60) } else { format!("{whole}.{part:02}") }
}

/// The faster team, or whoever caught more if neither caught everyone. -1 for a draw.
fn faster(first: &Turn, second: &Turn) -> i32 {
    use std::cmp::Ordering::*;
    let better = match (first.cleared(), second.cleared()) {
        (true, true) => second.time.partial_cmp(&first.time).unwrap_or(Equal),
        (true, false) => Greater,
        (false, true) => Less,
        _ => first.caught.cmp(&second.caught),
    };
    match better {
        Greater => first.team as i32,
        Less => second.team as i32,
        Equal => -1,
    }
}

fn winner(set: &[Turn]) -> i32 {
    set[1].ruling.unwrap_or_else(|| faster(&set[0], &set[1]))
}

fn close(set: &[Turn]) -> bool {
    set[0].cleared()
        && set[1].caught >= set[1].runners
        && (set[0].time - set[1].time).abs() < CLOSE_CALL.max(set[0].doubt + set[1].doubt)
}

impl Default for Referee {
    fn default() -> Self {
        Self::new()
    }
}

impl Referee {
    pub fn new() -> Self {
        Self {
            rules: Rules::default(),
            names: ["left".into(), "right".into()],
            score: [0, 0],
            members: Vec::new(),
            turns: Vec::new(),
            phase: Phase::Setup,
            clock: -10.0,
            tagging: 0,
            blocker: None,
            calls: Vec::new(),
            live: Turn::default(),
            changes: 0,
            others: 0,
            need_restart: false,
            ready: 0.0,
            ready_team: None,
            now: 0.0,
        }
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Countdown | Phase::Live)
    }

    pub fn can_undo(&self) -> bool {
        !self.running() && !self.turns.is_empty()
    }

    /// The first turn of the set being played, if it is done.
    pub fn first(&self) -> Option<&Turn> {
        if self.turns.len() % 2 == 1 { self.turns.last() } else { None }
    }

    pub fn time_to_beat(&self) -> Option<f64> {
        self.first().map(|turn| turn.time)
    }

    fn sets(&self) -> impl Iterator<Item = &[Turn]> {
        self.turns.chunks_exact(2)
    }

    pub fn set_count(&self) -> usize {
        self.turns.len() / 2
    }

    pub fn team_name(&self, team: usize) -> String {
        let name = self.names[team].trim();
        if name.is_empty() { ["LEFT", "RIGHT"][team].into() } else { name.to_uppercase() }
    }

    pub fn team_of(&self, id: &str) -> Option<usize> {
        self.members.iter().find(|m| m.id == id).map(|m| m.team)
    }

    fn team(&self, team: usize) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(move |m| m.team == team)
    }

    fn present(&self, team: usize) -> bool {
        self.team(team).any(|m| !m.left)
    }

    /// The only runner still untagged in a live round with more than one runner.
    pub fn last_runner(&self) -> Option<&str> {
        if self.phase != Phase::Live || self.team(1 - self.tagging).count() < 2 {
            return None;
        }
        let mut free = self.team(1 - self.tagging).filter(|m| !m.caught);
        let last = free.next()?;
        if free.next().is_some() { None } else { Some(&last.id) }
    }

    fn call(&mut self, text: impl Into<String>, tone: Tone) {
        self.calls.push((text.into(), tone));
    }

    fn note(&mut self, text: String) {
        if !self.live.notes.contains(&text) {
            self.live.notes.push(text);
        }
    }

    // ---- What the caster can do

    /// Puts a player on a team, or takes them off with `None`.
    pub fn assign(&mut self, player: &Seen, team: Option<usize>) {
        if self.running() {
            return;
        }
        self.members.retain(|m| m.id != player.id);
        if let Some(team) = team {
            self.members.push(Member {
                id: player.id.clone(),
                name: player.name.clone(),
                team,
                tagged: player.tagged,
                ..Member::default()
            });
        }
        self.changes += 1;
    }

    /// Everyone tagged goes on one team and everyone else on the other.
    pub fn assign_by_tags(&mut self, players: &[Seen], tagged_team: usize) -> bool {
        let tagged = players.iter().filter(|p| p.tagged).count();
        if self.running() || tagged == 0 || tagged == players.len() {
            return false;
        }
        self.members.clear();
        for player in players {
            self.assign(player, Some(if player.tagged { tagged_team } else { 1 - tagged_team }));
        }
        true
    }

    pub fn clear_teams(&mut self) {
        if !self.running() {
            self.members.clear();
            self.changes += 1;
        }
    }

    pub fn swap_sides(&mut self) {
        self.names.swap(0, 1);
        self.score.swap(0, 1);
        for member in &mut self.members {
            member.team = 1 - member.team;
        }
        for turn in self.turns.iter_mut().chain([&mut self.live]) {
            turn.team = 1 - turn.team;
            turn.ruling = turn.ruling.map(|team| if team < 0 { team } else { 1 - team });
        }
        self.tagging = 1 - self.tagging;
        self.ready_team = None;
        self.changes += 1;
    }

    pub fn new_match(&mut self) {
        let restart = self.running() || self.need_restart;
        self.score = [0, 0];
        self.turns.clear();
        self.back_to_setup(restart, false);
        self.changes += 1;
    }

    /// Throws out the round being played.
    pub fn replay(&mut self) {
        if self.running() {
            self.void("called by the ref", true);
        }
    }

    /// For when the caster leaves the room.
    pub fn interrupt(&mut self) {
        if self.running() {
            self.void("you left the room", false);
        }
    }

    /// Takes back the last finished turn, with its point if it ended the set.
    pub fn undo(&mut self) {
        if !self.can_undo() {
            return;
        }
        if self.turns.len() % 2 == 0 {
            self.add_point(winner(&self.turns[self.turns.len() - 2..]), -1);
        }
        self.turns.pop();
        self.back_to_setup(self.need_restart, false);
        self.call("Last result taken back", Tone::Info);
        self.changes += 1;
    }

    /// Gives the last finished set to another team, or makes it a draw with -1.
    pub fn overrule(&mut self, team: i32) {
        let count = self.turns.len();
        if self.running() || count < 2 || count % 2 == 1 {
            return;
        }
        self.add_point(winner(&self.turns[count - 2..]), -1);
        self.turns[count - 1].ruling = Some(team);
        self.add_point(team, 1);
        self.changes += 1;
        self.phase = Phase::Setup;
        let call = if team < 0 { "The ref made it a draw".into() } else { format!("The ref gives the point to {}", self.team_name(team as usize)) };
        self.call(call, Tone::Info);
        self.check_match_end();
    }

    fn add_point(&mut self, team: i32, points: i32) {
        if team >= 0 {
            let score = &mut self.score[team as usize];
            *score = (*score + points).max(0);
        }
    }

    /// Starts the countdown without waiting for everyone. The error says what stops it.
    pub fn force_start(&mut self) -> Result<(), &'static str> {
        if self.running() {
            return Err("A round is already running");
        }
        if self.phase == Phase::MatchOver {
            return Err("The match is over. Start a new match first");
        }
        if !self.present(0) || !self.present(1) {
            return Err("Put players on both teams first");
        }
        let tagged = |team: usize| self.team(team).any(|m| m.tagged);
        let team = match self.first() {
            Some(first) => 1 - first.team,
            None if tagged(0) => 0,
            None => 1,
        };
        if !tagged(team) {
            return Err("Nobody on the tagging team is tagged");
        }
        if tagged(1 - team) {
            return Err("A runner is already tagged");
        }
        self.start(team);
        Ok(())
    }

    // ---- Every frame

    pub fn tick(&mut self, delta: f64, players: &[Seen]) {
        self.now += delta;
        let restarted = self.observe(delta.min(0.1), players);
        self.need_restart &= !restarted;
        match self.phase {
            Phase::Setup => self.setup_tick(delta),
            Phase::Countdown => self.countdown_tick(delta, restarted),
            Phase::Live => self.live_tick(delta, restarted, players),
            Phase::MatchOver => {}
        }
    }

    /// Updates the roster. True when a tagged player became untagged, which means the game restarted.
    fn observe(&mut self, delta: f64, players: &[Seen]) -> bool {
        let mut restarted = false;
        let live = self.phase == Phase::Live;
        let now = self.now;
        let mut jumps = Vec::new();
        for member in &mut self.members {
            let Some(player) = players.iter().find(|p| p.id == member.id) else {
                member.missing += delta;
                member.trail.clear();
                if member.missing >= LEAVE_GRACE {
                    member.left = true;
                    member.tagged = false;
                }
                continue;
            };
            member.missing = 0.0;
            member.left = false;
            if member.name != player.name {
                member.name.clone_from(&player.name);
            }
            if let Some(&(at, last)) = member.trail.back() {
                let moved = last.distance(player.pos);
                if live && !member.jumped && moved > JUMP && now - at < 0.2 {
                    member.jumped = true;
                    jumps.push(format!("{} jumped {moved:.0} m at once (lag or teleport)", member.name));
                }
            }
            member.trail.push_back((now, player.pos));
            while member.trail.front().is_some_and(|&(at, _)| now - at > TRAIL) {
                member.trail.pop_front();
            }
            if player.tagged {
                member.tagged = true;
                member.untagged = 0.0;
            } else if member.tagged {
                member.untagged += delta;
                if member.untagged >= UNTAG_GRACE {
                    member.tagged = false;
                    restarted = true;
                }
            }
        }
        for jump in jumps {
            self.note(jump);
        }
        self.others = players.iter().filter(|p| self.team_of(&p.id).is_none()).count();
        restarted
    }

    fn setup_tick(&mut self, delta: f64) {
        let idle = self.need_restart || !self.rules.auto_start || self.blocker.is_some();
        let team = if idle { None } else { self.who_is_ready() };
        if team.is_none() || team != self.ready_team {
            self.ready_team = team;
            self.ready = 0.0;
            return;
        }
        self.ready += delta;
        if self.ready >= READY_HOLD {
            if let Some(team) = team {
                self.start(team);
            }
        }
    }

    /// The team that is fully tagged while the other is fully untagged.
    fn who_is_ready(&self) -> Option<usize> {
        if !self.present(0) || !self.present(1) || self.members.iter().any(|m| m.left) {
            return None;
        }
        (0..2).find(|&team| {
            self.first().is_none_or(|first| first.team != team) && self.members.iter().all(|m| m.tagged == (m.team == team))
        })
    }

    fn start(&mut self, team: usize) {
        self.tagging = team;
        self.clock = -self.rules.head_start;
        self.phase = Phase::Countdown;
        self.live = Turn { team, ..Turn::default() };
        for member in &mut self.members {
            member.caught = false;
            member.called = false;
            member.jumped = false;
            member.post = None;
        }
        let order = match self.first() {
            None => "first".into(),
            Some(first) => format!("second, {}", self.target(first)),
        };
        self.call(format!("{} tag {order}", self.team_name(team)), Tone::Info);
    }

    fn target(&self, turn: &Turn) -> String {
        if turn.cleared() || self.rules.total_time { format!("{} to beat", format_time(turn.time)) } else { format!("{} caught to beat", turn.caught) }
    }

    fn countdown_tick(&mut self, delta: f64, restarted: bool) {
        if restarted {
            return self.void("the game restarted", false);
        }
        if self.check_leavers() {
            return;
        }
        let early = self.team(1 - self.tagging).find(|m| m.tagged).map(|m| format!("early tag on {}", m.name));
        if let Some(reason) = early {
            return self.void(&reason, true);
        }
        let before = self.clock;
        self.clock += delta;
        if self.clock >= 0.0 {
            self.phase = Phase::Live;
            self.call("GO!", Tone::Go);
            return;
        }
        if self.clock > -3.0 && before.floor() < self.clock.floor() {
            self.call("", Tone::Tick);
        }
        self.check_false_starts();
    }

    fn check_false_starts(&mut self) {
        if self.rules.false_start == FalseStart::Ignore || self.clock < SETTLE - self.rules.head_start {
            return;
        }
        let tagging = self.tagging;
        let mut early = Vec::new();
        for member in self.members.iter_mut().filter(|m| m.team == tagging && !m.left && !m.called) {
            let Some(&(_, pos)) = member.trail.back() else { continue };
            let post = *member.post.get_or_insert(pos);
            let moved = post.distance(pos);
            if moved > FALSE_START {
                member.called = true;
                early.push(format!("{} moved {moved:.0} m before GO", member.name));
            }
        }
        if early.is_empty() {
            return;
        }
        if self.rules.false_start == FalseStart::Replay {
            return self.void(&early[0], true);
        }
        for line in early {
            self.call(format!("False start: {line}"), Tone::Warn);
            self.note(line);
        }
    }

    fn live_tick(&mut self, delta: f64, restarted: bool, players: &[Seen]) {
        let before = self.clock;
        self.clock += delta;
        if restarted {
            return self.void("the game restarted", false);
        }
        if self.check_leavers() {
            return;
        }
        if delta > 0.5 {
            self.note(format!("Your game froze for {delta:.1}s at {}", format_time(self.clock)));
        }
        for i in 0..self.members.len() {
            let member = &self.members[i];
            if member.team != self.tagging && member.tagged && !member.caught {
                self.caught(i, players);
            }
        }
        let runners = self.team(1 - self.tagging).count();
        let caught = self.team(1 - self.tagging).filter(|m| m.caught).count();
        let cleared = caught >= runners;
        for warning in [30.0, 10.0] {
            let at = self.rules.time_limit - warning;
            if !cleared && at > 0.0 && before < at && self.clock >= at {
                self.call(format!("{warning:.0} seconds left"), Tone::Tick);
            }
        }
        let time_up = self.clock >= self.rules.time_limit;
        // Once the second team is too slow, or already did better, the point is decided.
        let decided = !self.rules.total_time
            && self.first().is_some_and(|first| if first.cleared() { self.clock > first.time } else { caught > first.caught });
        if cleared || time_up || decided {
            self.clock = self.clock.min(self.rules.time_limit);
            self.live.time = self.clock;
            self.live.caught = caught;
            self.live.runners = runners;
            self.live.doubt = delta;
            self.live.survivors = self.team(1 - self.tagging).filter(|m| !m.caught).map(|m| (m.id.clone(), m.name.clone())).collect();
            self.finish();
        }
    }

    /// Writes down a catch: when, by whom, and anything odd about it.
    fn caught(&mut self, index: usize, players: &[Seen]) {
        self.members[index].caught = true;
        let runner = &self.members[index];
        let by = players.iter().find(|p| p.id == runner.id).and_then(|p| p.by.clone()).unwrap_or_default();
        let mut catch = Catch { runner: runner.id.clone(), runner_name: runner.name.clone(), at: self.clock, ..Catch::default() };
        let mut odd = None;
        if by == runner.id {
            odd = Some(format!("{} was tagged by the map, not by a player", runner.name));
        } else if let Some(tagger) = self.members.iter().find(|m| m.id == by) {
            catch.tagger = by;
            catch.tagger_name = tagger.name.clone();
            if tagger.team == runner.team {
                odd = Some(format!("{} was tagged by their own teammate {}", runner.name, tagger.name));
            } else if let Some(gap) = closest(&runner.trail, &tagger.trail).filter(|&gap| gap > TAG_REACH) {
                odd = Some(format!("{} tagged {} from {gap:.0} m away", tagger.name, runner.name));
            }
        } else if let Some(other) = players.iter().find(|p| p.id == by) {
            catch.tagger_name = other.name.clone();
            odd = Some(format!("{} was tagged by {}, who isn't on a team", runner.name, other.name));
        }
        let left = self.team(1 - self.tagging).filter(|m| !m.caught).count();
        let mut text = if catch.tagger_name.is_empty() {
            format!("{} caught", catch.runner_name)
        } else {
            format!("{} caught {}", catch.tagger_name, catch.runner_name)
        };
        if left == 1 {
            text += ", one left";
        }
        self.live.catches.push(catch);
        if left > 0 {
            self.call(text, Tone::Catch);
        }
        if let Some(odd) = odd {
            let line = format!("{odd} ({})", format_time(self.clock));
            self.call(format!("Check: {odd}"), Tone::Warn);
            self.note(line);
        }
    }

    /// Handles players who left during a round. True if the round was thrown out.
    fn check_leavers(&mut self) -> bool {
        for i in 0..self.members.len() {
            let member = &self.members[i];
            if !member.left || member.caught {
                continue;
            }
            let name = member.name.clone();
            if self.rules.replay_on_leave || !self.present(member.team) {
                self.void(&format!("{name} left"), true);
                return true;
            }
            if member.team != self.tagging && self.phase == Phase::Live {
                let catch = Catch { runner: member.id.clone(), runner_name: name.clone(), at: self.clock, ..Catch::default() };
                self.members[i].caught = true;
                self.live.catches.push(catch);
                self.note(format!("{name} left and counted as caught"));
                self.call(format!("{name} left and counts as caught"), Tone::Warn);
            }
        }
        false
    }

    fn finish(&mut self) {
        let turn = std::mem::take(&mut self.live);
        let team = self.team_name(turn.team);
        let other = self.team_name(1 - turn.team);
        let first = self.turns.len() % 2 == 0;
        self.changes += 1;
        if first {
            let text = if turn.cleared() {
                format!("{team} caught everyone in {}. {other} tag next", format_time(turn.time))
            } else {
                format!("Time! {team} caught {} of {}. {other} tag next", turn.caught, turn.runners)
            };
            self.turns.push(turn);
            self.back_to_setup(true, true);
            self.call(text, Tone::Point);
            return;
        }
        self.turns.push(turn);
        let set = &self.turns[self.turns.len() - 2..];
        let (won, close) = (winner(set), close(set));
        self.add_point(won, 1);
        self.back_to_setup(true, true);
        if self.check_match_end() {
            return;
        }
        if won < 0 {
            self.call("Draw, no point. Play the set again", Tone::Info);
        } else {
            let close = if close { ". Close call, check the replay" } else { "" };
            self.call(format!("Point to {}{close}", self.team_name(won as usize)), Tone::Point);
        }
    }

    /// Total tagging time of each team. A turn without everyone caught counts as the full limit.
    pub fn totals(&self) -> [f64; 2] {
        let mut totals = [0.0; 2];
        for turn in self.sets().flatten() {
            totals[turn.team] += if turn.cleared() { turn.time } else { self.rules.time_limit };
        }
        totals
    }

    fn check_match_end(&mut self) -> bool {
        let (won, how) = if self.rules.total_time {
            let totals = self.totals();
            if self.set_count() < self.rules.first_to as usize || (totals[0] - totals[1]).abs() < 0.005 {
                return false;
            }
            let won = usize::from(totals[1] < totals[0]);
            (won, format!("{} to {}", format_time(totals[won]), format_time(totals[1 - won])))
        } else {
            let Some(won) = (0..2).find(|&team| self.score[team] >= self.rules.first_to) else { return false };
            (won, format!("{}-{}", self.score[won], self.score[1 - won]))
        };
        self.phase = Phase::MatchOver;
        self.call(format!("{} win the match {how}", self.team_name(won)), Tone::Win);
        true
    }

    fn void(&mut self, reason: &str, need_restart: bool) {
        self.back_to_setup(need_restart, false);
        self.call(format!("Replay the round: {reason}"), Tone::Warn);
    }

    fn back_to_setup(&mut self, need_restart: bool, keep_clock: bool) {
        self.phase = Phase::Setup;
        self.need_restart = need_restart;
        self.ready_team = None;
        self.ready = 0.0;
        if !keep_clock {
            self.clock = -self.rules.head_start;
        }
    }

    // ---- What the menu shows

    /// One line on what is happening or what the referee is waiting for.
    pub fn status(&self) -> String {
        if self.phase == Phase::MatchOver {
            return "Match over".into();
        }
        if self.running() {
            let runners = self.team(1 - self.tagging);
            let team = self.team_name(self.tagging);
            return if self.phase == Phase::Countdown {
                format!("{team} tagging, get ready")
            } else {
                let (caught, all) = runners.fold((0, 0), |(c, n), m| (c + usize::from(m.caught), n + 1));
                format!("{team} tagging: {caught} of {all} caught")
            };
        }
        if self.team(0).next().is_none() || self.team(1).next().is_none() {
            return "Put players on both teams to begin".into();
        }
        if let Some(blocker) = &self.blocker {
            return blocker.clone();
        }
        if let Some(missing) = self.members.iter().find(|m| m.left) {
            return format!("Waiting for {} to come back", missing.name);
        }
        if self.need_restart {
            return "Waiting for the game to restart (tag everyone)".into();
        }
        let tagged = [0, 1].map(|team| self.team(team).any(|m| m.tagged));
        if tagged[0] && tagged[1] {
            return "Both teams have tagged players. Restart the game".into();
        }
        if let Some(first) = self.first() {
            let next = 1 - first.team;
            if tagged[1 - next] {
                return format!("Wrong team is tagged. {} tag next", self.team_name(next));
            }
            return format!("{}, {}", self.tagged_up(next), self.target(first));
        }
        match tagged {
            [false, false] => "Waiting for the first tagger".into(),
            [left, _] => self.tagged_up(usize::from(!left)),
        }
    }

    /// Things worth knowing before a round starts.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        let [left, right] = [0, 1].map(|team| self.team(team).count());
        if left > 0 && right > 0 && left != right {
            out.push(format!("Uneven teams: {left} against {right}"));
        }
        // One extra player is the caster.
        if left > 0 && right > 0 && self.others > 1 {
            out.push(format!("{} players in the room aren't on a team", self.others));
        }
        out
    }

    fn tagged_up(&self, team: usize) -> String {
        let (tagged, all) = self.team(team).fold((0, 0), |(t, n), m| (t + usize::from(m.tagged), n + 1));
        format!("{} tag next: {tagged} of {all} tagged up", self.team_name(team))
    }

    fn describe(&self, turn: &Turn) -> String {
        let result = if turn.cleared() { format_time(turn.time) } else { format!("{}/{}", turn.caught, turn.runners) };
        format!("{} {result}", self.team_name(turn.team))
    }

    /// One line per finished set.
    pub fn history(&self) -> Vec<String> {
        self.sets()
            .enumerate()
            .map(|(i, set)| {
                let won = winner(set);
                let who = if won < 0 { "draw".into() } else { self.team_name(won as usize) };
                let extra = if set[1].ruling.is_some() { " (ref)" } else if close(set) { " (close)" } else { "" };
                format!("Set {}: {}, {} - {who}{extra}", i + 1, self.describe(&set[0]), self.describe(&set[1]))
            })
            .collect()
    }

    /// The notes from every turn so far, newest first.
    pub fn notes(&self) -> Vec<String> {
        let label = |i: usize| format!("Set {}{}", i / 2 + 1, ["a", "b"][i % 2]);
        let mut out: Vec<String> = self.live.notes.iter().rev().map(|n| format!("{}: {n}", label(self.turns.len()))).collect();
        for (i, turn) in self.turns.iter().enumerate().rev() {
            out.extend(turn.notes.iter().map(|n| format!("{}: {n}", label(i))));
        }
        out
    }

    /// Everyone's tags and time survived, best taggers first.
    pub fn stats(&self) -> Vec<Stat> {
        fn entry<'a>(stats: &'a mut Vec<Stat>, id: &str, name: &str, team: usize) -> &'a mut Stat {
            let at = stats.iter().position(|s| s.id == id).unwrap_or_else(|| {
                stats.push(Stat { id: id.into(), ..Stat::default() });
                stats.len() - 1
            });
            stats[at].name = name.into();
            stats[at].team = team;
            &mut stats[at]
        }
        let mut stats = Vec::new();
        for turn in &self.turns {
            for catch in &turn.catches {
                if !catch.tagger.is_empty() {
                    let own = turn.catches.iter().any(|c| c.runner == catch.tagger);
                    entry(&mut stats, &catch.tagger, &catch.tagger_name, if own { 1 - turn.team } else { turn.team }).tags += 1;
                }
                let runner = entry(&mut stats, &catch.runner, &catch.runner_name, 1 - turn.team);
                runner.survived += catch.at;
                runner.runs += 1;
            }
            for (id, name) in &turn.survivors {
                let runner = entry(&mut stats, id, name, 1 - turn.team);
                runner.survived += turn.time;
                runner.runs += 1;
            }
        }
        stats.sort_by(|a, b| b.tags.cmp(&a.tags).then(b.survived.total_cmp(&a.survived)));
        stats
    }

    /// Everything about the match as text, for pasting into a chat.
    pub fn report(&self) -> String {
        let mut out = format!("{} {} - {} {}\n", self.names[0], self.score[0], self.score[1], self.names[1]);
        if self.rules.total_time {
            let totals = self.totals().map(format_time);
            out += &format!("Total time: {} - {}\n", totals[0], totals[1]);
        }
        out += &self.history().join("\n");
        let stats = self.stats();
        if !stats.is_empty() {
            out += "\n\nPlayers\n";
            for s in &stats {
                let average = if s.runs > 0 { s.survived / s.runs as f64 } else { 0.0 };
                out += &format!("{} ({}): {} tags, {} average survival\n", s.name, self.team_name(s.team), s.tags, format_time(average));
            }
        }
        let notes = self.notes();
        if !notes.is_empty() {
            out += &format!("\nTo check\n{}\n", notes.join("\n"));
        }
        out.trim_end().into()
    }

    pub fn save(&self) -> SavedMatch {
        SavedMatch {
            names: self.names.clone(),
            score: self.score,
            members: self.members.clone(),
            turns: self.turns.clone(),
            over: self.phase == Phase::MatchOver,
        }
    }

    pub fn restore(&mut self, saved: SavedMatch) {
        self.names = saved.names;
        self.score = saved.score;
        self.members = saved.members;
        self.members.iter_mut().for_each(|m| m.team = m.team.min(1));
        self.turns = saved.turns;
        self.turns.iter_mut().for_each(|t| t.team = t.team.min(1));
        // The game may have restarted while this was closed, so don't insist on seeing it happen.
        self.back_to_setup(false, false);
        if saved.over {
            self.phase = Phase::MatchOver;
        }
    }
}

/// The smallest distance between two players over the last moments, comparing the same points in time.
fn closest(a: &VecDeque<(f64, Vec3)>, b: &VecDeque<(f64, Vec3)>) -> Option<f32> {
    a.iter()
        .filter_map(|&(at, pos)| b.iter().find(|&&(other, _)| (other - at).abs() < 1e-6).map(|&(_, other)| pos.distance(other)))
        .min_by(f32::total_cmp)
}
