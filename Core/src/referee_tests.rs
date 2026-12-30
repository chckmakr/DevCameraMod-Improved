//! Plays whole scrims at different frame rates, including the messy ones.

use crate::math::v3;
use crate::referee::*;
use std::collections::BTreeMap;

const ALL: [&str; 9] = ["a1", "a2", "a3", "a4", "b1", "b2", "b3", "b4", "cast"];

struct Player {
    here: bool,
    tagged: bool,
    by: Option<String>,
    x: f32,
}

struct Sim {
    r: Referee,
    dt: f64,
    players: BTreeMap<&'static str, Player>,
    calls: Vec<String>,
}

impl Sim {
    fn new(fps: f64) -> Self {
        let players = ALL.map(|id| (id, Player { here: true, tagged: false, by: None, x: 0.0 })).into();
        let mut sim = Sim { r: Referee::new(), dt: 1.0 / fps, players, calls: Vec::new() };
        sim.r.names = ["ape".into(), "vmt".into()];
        for seen in sim.seen().iter().filter(|p| p.id != "cast") {
            sim.r.assign(seen, Some(usize::from(seen.id.starts_with('b'))));
        }
        sim
    }

    fn seen(&self) -> Vec<Seen> {
        let one = |(id, p): (&&str, &Player)| Seen { id: id.to_string(), name: id.to_string(), tagged: p.tagged, by: p.by.clone(), pos: v3(p.x, 0.0, 0.0) };
        self.players.iter().filter(|(_, p)| p.here).map(one).collect()
    }

    fn step(&mut self, dt: f64) {
        let seen = self.seen();
        self.r.tick(dt, &seen);
        self.calls.extend(self.r.calls.drain(..).map(|c| c.0).filter(|c| !c.is_empty()));
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds / self.dt).ceil() as usize {
            self.step(self.dt);
        }
    }

    fn p(&mut self, id: &str) -> &mut Player {
        self.players.iter_mut().find(|(k, _)| **k == id).unwrap().1
    }

    fn tag(&mut self, id: &str) {
        self.p(id).tagged = true;
    }

    fn tag_by(&mut self, id: &str, by: &str) {
        self.p(id).by = Some(by.into());
        self.tag(id);
    }

    fn clear(&mut self) {
        self.players.values_mut().for_each(|p| p.tagged = false);
    }

    /// Everyone gets tagged, the game restarts, then one team tags itself up.
    fn restart(&mut self, team: usize) {
        let t = ["a", "b"][team];
        self.clear();
        self.wait(0.7);
        for n in 1..5 {
            self.tag(&format!("{t}{n}"));
        }
    }

    fn turn(&mut self, team: usize, time: f64) {
        self.restart(team);
        for _ in 0..4000 {
            if self.r.phase == Phase::Live {
                break;
            }
            self.step(self.dt);
        }
        let mut next = 1;
        while self.r.phase == Phase::Live && next <= 4 {
            if self.r.clock >= time * next as f64 / 4.0 - self.dt {
                self.tag_by(&format!("{}{next}", ["b", "a"][team]), &format!("{}{next}", ["a", "b"][team]));
                next += 1;
            }
            self.step(self.dt);
        }
        self.wait(1.0);
    }

    fn last(&self) -> &str {
        self.calls.last().map_or("", |c| c)
    }
}

/// Runs a scenario at the frame rates people really play at.
fn at_all_rates(test: impl Fn(&mut Sim)) {
    for fps in [30.0, 72.0, 144.0] {
        test(&mut Sim::new(fps));
    }
}

#[test]
fn faster_team_gets_the_point() {
    at_all_rates(|s| {
        s.turn(0, 60.0);
        let time = s.r.time_to_beat().unwrap();
        assert!((59.9..60.2).contains(&time), "{time}");
        assert_eq!(s.r.score, [0, 0]);
        s.turn(1, 50.0);
        assert_eq!(s.r.score, [0, 1], "{:?}", s.calls);
        assert_eq!(s.r.history().len(), 1);
    });
}

#[test]
fn second_team_too_slow_ends_early() {
    at_all_rates(|s| {
        s.turn(0, 40.0);
        s.restart(1);
        s.wait(11.2);
        assert_eq!(s.r.phase, Phase::Live);
        s.wait(39.5);
        assert_eq!(s.r.phase, Phase::Live);
        s.wait(1.0);
        assert_eq!(s.r.score, [1, 0]);
        s.wait(20.0);
        assert_eq!(s.r.phase, Phase::Setup, "must wait for a restart");
        s.restart(1);
        s.wait(2.0);
        assert_eq!((s.r.phase, s.r.tagging), (Phase::Countdown, 1));
    });
}

#[test]
fn early_tag_replays_the_round() {
    at_all_rates(|s| {
        s.restart(0);
        s.wait(3.0);
        s.tag("b1");
        s.wait(0.1);
        assert_eq!(s.r.phase, Phase::Setup);
        assert!(s.last().contains("early tag on b1"));
        assert_eq!(s.r.score, [0, 0]);
    });
}

#[test]
fn wrong_team_cannot_start() {
    at_all_rates(|s| {
        s.turn(0, 30.0);
        s.restart(0);
        s.wait(5.0);
        assert_eq!(s.r.phase, Phase::Setup);
        assert!(s.r.status().contains("Wrong team"));
        s.restart(1);
        s.wait(2.0);
        assert_eq!(s.r.phase, Phase::Countdown);
    });
}

#[test]
fn more_catches_win_when_time_runs_out() {
    at_all_rates(|s| {
        s.r.rules.time_limit = 60.0;
        s.restart(0);
        s.wait(11.5);
        s.tag("b1");
        s.tag("b2");
        s.wait(61.0);
        assert_eq!((s.r.phase, s.r.clock), (Phase::Setup, 60.0));
        assert!(s.calls.iter().any(|c| c.contains("10 seconds left")));
        s.restart(1);
        s.wait(11.5);
        s.tag("a1");
        s.tag("a2");
        s.wait(1.0);
        assert_eq!(s.r.phase, Phase::Live, "equal isn't decided yet");
        s.tag("a3");
        s.wait(0.1);
        assert_eq!(s.r.score, [0, 1]);
    });
}

#[test]
fn draw_gives_no_point() {
    at_all_rates(|s| {
        s.r.rules.time_limit = 40.0;
        for (team, runner) in [(0, "b1"), (1, "a1")] {
            s.restart(team);
            s.wait(11.5);
            s.tag(runner);
            s.wait(41.0);
        }
        assert_eq!(s.r.score, [0, 0]);
        assert!(s.last().contains("Draw"));
        assert!(s.r.history()[0].ends_with("draw"));
    });
}

#[test]
fn leaving_replays_or_counts() {
    at_all_rates(|s| {
        s.restart(0);
        s.wait(20.0);
        s.p("b2").here = false;
        s.wait(1.0);
        assert_eq!(s.r.phase, Phase::Live, "a short blip is fine");
        s.p("b2").here = true;
        s.wait(3.0);
        assert_eq!(s.r.phase, Phase::Live);
        s.p("b2").here = false;
        s.wait(2.0);
        assert!(s.last().contains("b2 left"));
        assert!(s.r.status().contains("b2"));
        s.p("b2").here = true;

        s.r.rules.replay_on_leave = false;
        s.restart(0);
        s.wait(20.0);
        s.p("b2").here = false;
        s.wait(2.0);
        assert_eq!(s.r.phase, Phase::Live);
        for runner in ["b1", "b3", "b4"] {
            s.tag(runner);
        }
        s.wait(0.1);
        assert!(s.r.time_to_beat().is_some());
    });
}

#[test]
fn game_restart_voids_but_a_flicker_does_not() {
    at_all_rates(|s| {
        s.restart(0);
        s.wait(30.0);
        s.p("a1").tagged = false;
        s.wait(0.2);
        s.tag("a1");
        s.wait(2.0);
        assert_eq!(s.r.phase, Phase::Live);
        s.clear();
        s.wait(1.0);
        assert!(s.last().contains("restarted"));
        for n in 1..5 {
            s.tag(&format!("a{n}"));
        }
        s.wait(1.2);
        assert_eq!(s.r.phase, Phase::Countdown, "no second restart needed");
    });
}

#[test]
fn match_end_undo_and_overrule() {
    at_all_rates(|s| {
        s.r.rules.first_to = 2;
        for _ in 0..2 {
            s.turn(0, 20.0);
            s.turn(1, 30.0);
        }
        assert_eq!((s.r.phase, s.r.score), (Phase::MatchOver, [2, 0]));
        s.r.overrule(1);
        assert_eq!((s.r.phase, s.r.score), (Phase::Setup, [1, 1]));
        assert!(s.r.history()[1].ends_with("VMT (ref)"));
        s.r.overrule(0);
        assert_eq!((s.r.phase, s.r.score), (Phase::MatchOver, [2, 0]));
        s.r.undo();
        assert_eq!((s.r.phase, s.r.score, s.r.history().len()), (Phase::Setup, [1, 0], 1));
        assert!(s.r.time_to_beat().is_some());
        s.turn(1, 10.0);
        assert_eq!(s.r.score, [1, 1]);
        s.r.new_match();
        assert!(s.r.score == [0, 0] && !s.r.can_undo());
    });
}

#[test]
fn total_time_adds_up_all_sets() {
    at_all_rates(|s| {
        s.r.rules.first_to = 2;
        s.r.rules.total_time = true;
        // Left wins one set by a second, right wins the other by ten.
        for (left, right) in [(30.0, 31.0), (40.0, 30.0)] {
            s.turn(0, left);
            s.turn(1, right);
        }
        assert_eq!(s.r.phase, Phase::MatchOver);
        assert!(s.last().contains("VMT win the match"), "{:?}", s.calls);
        let [left, right] = s.r.totals();
        assert!((left - 70.0).abs() < 0.2 && (right - 61.0).abs() < 0.2);
    });
}

#[test]
fn swapping_sides_keeps_results() {
    at_all_rates(|s| {
        s.turn(0, 60.0);
        s.r.swap_sides();
        assert_eq!(s.r.team_of("a1"), Some(1));
        s.restart(0);
        s.wait(3.0);
        assert_ne!(s.r.phase, Phase::Countdown, "this team already tagged");
        s.turn(1, 50.0);
        assert_eq!(s.r.score, [1, 0]);
        s.r.swap_sides();
        assert_eq!(s.r.score, [0, 1]);
        s.r.undo();
        assert_eq!(s.r.score, [0, 0]);
    });
}

#[test]
fn close_calls_are_marked() {
    at_all_rates(|s| {
        s.turn(0, 30.0);
        s.turn(1, 29.9);
        assert!(s.r.history()[0].contains("(close)"), "{:?}", s.r.history());
    });
}

#[test]
fn records_who_caught_whom() {
    at_all_rates(|s| {
        s.turn(0, 40.0);
        s.turn(1, 20.0);
        let stats = s.r.stats();
        assert_eq!(stats.len(), 8);
        assert!(stats.iter().all(|x| x.tags == 1 && x.runs == 1), "{stats:?}");
        let b4 = stats.iter().find(|x| x.id == "b4").unwrap();
        assert!((b4.survived - 40.0).abs() < 0.2 && b4.team == 1);
        let report = s.r.report();
        assert!(report.contains("ape 0 - 1 vmt") && report.contains("b4 (VMT): 1 tags"), "{report}");
        assert!(s.r.notes().is_empty(), "{:?}", s.r.notes());
    });
}

#[test]
fn odd_tags_are_noted_but_count() {
    at_all_rates(|s| {
        s.restart(0);
        s.wait(20.0);
        s.p("b1").x = 15.0;
        s.wait(1.0);
        s.tag_by("b1", "a1");
        s.wait(0.1);
        s.tag_by("b2", "b2");
        s.wait(0.1);
        s.tag_by("b3", "cast");
        s.wait(0.1);
        s.tag_by("b4", "b1");
        s.wait(0.1);
        let notes = s.r.notes().join("\n");
        for part in ["b1 jumped 15 m", "a1 tagged b1 from 15 m", "b2 was tagged by the map", "b3 was tagged by cast, who isn't", "b4 was tagged by their own teammate b1"] {
            assert!(notes.contains(part), "missing '{part}' in\n{notes}");
        }
        assert!(s.r.time_to_beat().is_some());
        assert_eq!(s.r.turns[0].caught, 4);
    });
}

#[test]
fn false_starts() {
    at_all_rates(|s| {
        let run = |s: &mut Sim| {
            s.restart(0);
            s.wait(6.0);
            assert_eq!(s.r.phase, Phase::Countdown);
            // Shuffling on the spot is fine, and runners may go anywhere.
            s.p("a1").x += 1.0;
            s.p("b1").x += 40.0;
            s.wait(0.5);
            assert_eq!(s.r.phase, Phase::Countdown);
            assert!(s.r.live.notes.is_empty());
            s.p("a2").x += 5.0;
            s.wait(0.1);
        };
        run(s);
        assert_eq!(s.r.phase, Phase::Countdown);
        assert!(s.last().contains("False start: a2"));
        s.r.replay();
        s.r.rules.false_start = FalseStart::Replay;
        run(s);
        assert_eq!(s.r.phase, Phase::Setup);
        s.r.rules.false_start = FalseStart::Ignore;
        run(s);
        assert_eq!(s.r.phase, Phase::Countdown);
    });
}

#[test]
fn force_start_and_auto_start() {
    at_all_rates(|s| {
        assert!(s.r.force_start().is_err());
        s.tag("a1");
        s.wait(3.0);
        assert_eq!(s.r.phase, Phase::Setup, "waits for the whole team");
        assert!(s.r.force_start().is_ok());
        s.r.replay();
        s.tag("b1");
        s.wait(0.1);
        assert_eq!(s.r.force_start(), Err("A runner is already tagged"));
        s.r.rules.auto_start = false;
        s.restart(0);
        s.wait(5.0);
        assert_eq!(s.r.phase, Phase::Setup);
        s.r.rules.auto_start = true;
        s.r.blocker = Some("x".into());
        s.wait(3.0);
        assert_eq!((s.r.phase, s.r.status().as_str()), (Phase::Setup, "x"));
    });
}

#[test]
fn last_runner_and_frozen_game() {
    at_all_rates(|s| {
        s.restart(0);
        s.wait(15.0);
        assert_eq!(s.r.last_runner(), None);
        for runner in ["b1", "b2", "b3"] {
            s.tag(runner);
        }
        s.wait(0.1);
        assert_eq!(s.r.last_runner(), Some("b4"));
        let clock = s.r.clock;
        s.step(4.0);
        assert!((s.r.clock - clock - 4.0).abs() < 1e-6, "the clock keeps real time");
        assert!(s.r.notes()[0].contains("froze for 4.0s"));
    });
}

#[test]
fn survives_a_crash() {
    at_all_rates(|s| {
        s.turn(0, 30.0);
        s.turn(1, 40.0);
        s.turn(1, 25.0);
        let text = serde_json::to_string(&s.r.save()).unwrap();
        let mut fresh = Referee::new();
        fresh.restore(serde_json::from_str(&text).unwrap());
        assert_eq!((fresh.score, fresh.history(), fresh.time_to_beat()), (s.r.score, s.r.history(), s.r.time_to_beat()));
        fresh.rules = s.r.rules.clone();
        s.r = fresh;
        s.turn(0, 20.0);
        assert_eq!(s.r.score, [2, 0], "{:?}", s.calls);
    });
}

#[test]
fn random_abuse_never_breaks_it() {
    let mut seed = 7u64;
    let mut dice = move |sides: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % sides as u64) as usize
    };
    for run in 0..200 {
        let mut s = Sim::new(30.0);
        s.r.rules = Rules { replay_on_leave: run % 2 == 0, total_time: run % 3 == 0, time_limit: 40.0, head_start: 5.0, ..Rules::default() };
        for _ in 0..120 {
            let id = ALL[dice(9)];
            match dice(17) {
                0 => s.restart(dice(2)),
                1..=3 => s.tag_by(id, ALL[dice(9)]),
                4 => s.p(id).tagged = false,
                5 => s.p(id).here = false,
                6 | 7 => {
                    s.p(id).here = true;
                    s.p(id).tagged = dice(2) == 0;
                }
                8 => s.r.undo(),
                9 => _ = s.r.force_start(),
                10 => s.r.swap_sides(),
                11 => s.r.overrule(dice(3) as i32 - 1),
                12 => s.r.replay(),
                13 => s.p(id).x = dice(50) as f32,
                14 if dice(10) == 0 => s.r.new_match(),
                _ => s.turn(dice(2), 5.0 + dice(30) as f64),
            }
            s.wait(dice(40) as f64 / 10.0);
            let limit = s.r.rules.time_limit;
            assert!((-10.0..=limit).contains(&s.r.clock), "{}", s.r.clock);
            // Without manual changes the score is exactly what the history says.
            let history = s.r.history();
            for (team, name) in ["APE", "VMT"].iter().enumerate() {
                let name = if s.r.names[0] == "ape" { *name } else { ["VMT", "APE"][team] };
                let won = history.iter().filter(|line| line.split(" - ").nth(1).unwrap().starts_with(name)).count();
                assert_eq!(s.r.score[team], won as i32, "{history:?} {:?}", s.r.score);
            }
            s.r.status();
            s.r.report();
            s.r.warnings();
        }
    }
}
