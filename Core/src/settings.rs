//! Everything that is saved. The names match the files older versions of the mod wrote.

use crate::math::finite;
use crate::referee::{FalseStart, Rules};
use crate::theme::{AUTO, THEMES};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::path::Path;

pub const TAG_FONTS: [&str; 3] = ["Leaderboard", "Gorilla Tag", "Census"];
pub const FORWARD: f32 = -1.0;
pub const RIGHT: f32 = 0.3566;
pub const UP: f32 = 0.8648;

#[allow(non_snake_case)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub forward: f32,
    pub right: f32,
    pub up: f32,
    pub cameraLerp: f32,
    pub quatLerp: f32,
    pub fov: f32,
    pub clipPlane: f32,
    pub currentSpeed: f32,
    pub listener: bool,
    pub tracker: bool,
    pub nameTags: bool,
    pub tagPlatform: bool,
    pub tagHz: bool,
    pub tagStatus: bool,
    pub tagSize: f32,
    pub tagOpacity: f32,
    pub tagRange: f32,
    pub tagHeight: f32,
    pub tagLayout: i32,
    pub tagFontName: String,
    pub themeIndex: i32,
    pub scenery: bool,
    pub autopilotMode: i32,
    pub autoDwell: f32,
    pub autoRadius: f32,
    pub timePhase: f32,
    pub timeOn: bool,
    pub timePasses: bool,
    /// 0 to 24.
    pub timeHour: f32,
    pub uncapFps: bool,
    pub discordStatus: bool,
    pub flySpeed: f32,
    pub micStatus: bool,
    pub refFirstTo: i32,
    pub refHeadStart: f64,
    pub refTimeLimit: f64,
    pub refAutoStart: bool,
    pub refReplayOnLeave: bool,
    pub refTotalTime: bool,
    pub refFalseStart: i32,
    pub leftTeamName: String,
    pub rightTeamName: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            forward: FORWARD,
            right: RIGHT,
            up: UP,
            cameraLerp: 0.05,
            quatLerp: 0.085,
            fov: 100.0,
            clipPlane: 0.03,
            currentSpeed: 2.5,
            listener: false,
            tracker: false,
            nameTags: true,
            tagPlatform: true,
            tagHz: true,
            tagStatus: true,
            tagSize: 1.0,
            tagOpacity: 0.75,
            tagRange: 60.0,
            tagHeight: 0.3,
            tagLayout: 0,
            tagFontName: TAG_FONTS[0].into(),
            themeIndex: 0,
            scenery: true,
            autopilotMode: 0,
            autoDwell: 3.0,
            autoRadius: 4.0,
            timePhase: 20.0,
            timeOn: false,
            timePasses: false,
            timeHour: 0.0,
            uncapFps: false,
            discordStatus: true,
            flySpeed: 4.0,
            micStatus: true,
            refFirstTo: 5,
            refHeadStart: 10.0,
            refTimeLimit: 180.0,
            refAutoStart: true,
            refReplayOnLeave: true,
            refTotalTime: false,
            refFalseStart: 1,
            leftTeamName: "left".into(),
            rightTeamName: "right".into(),
        }
    }
}

impl Settings {
    pub fn clamp(&mut self) {
        for (value, min, max, normal) in [
            (&mut self.forward, -50.0, 50.0, FORWARD),
            (&mut self.right, -50.0, 50.0, RIGHT),
            (&mut self.up, -50.0, 50.0, UP),
            (&mut self.cameraLerp, 0.02, 0.3, 0.05),
            (&mut self.quatLerp, 0.02, 0.3, 0.085),
            (&mut self.fov, 30.0, 160.0, 100.0),
            (&mut self.clipPlane, 0.01, 0.5, 0.03),
            (&mut self.currentSpeed, 0.0, 5.0, 2.5),
            (&mut self.tagSize, 0.6, 1.6, 1.0),
            (&mut self.tagOpacity, 0.0, 1.0, 0.75),
            (&mut self.tagRange, 5.0, 100.0, 60.0),
            (&mut self.tagHeight, 0.1, 0.8, 0.3),
            (&mut self.autoDwell, 0.5, 10.0, 3.0),
            (&mut self.autoRadius, 1.0, 12.0, 4.0),
            (&mut self.timePhase, 2.0, 60.0, 20.0),
            (&mut self.timeHour, 0.0, 24.0, 0.0),
            (&mut self.flySpeed, 1.0, 8.0, 4.0),
        ] {
            *value = finite(*value, min, max, normal);
        }
        self.tagLayout = self.tagLayout.clamp(0, 1);
        self.themeIndex = self.themeIndex.clamp(AUTO, THEMES.len() as i32 - 1);
        self.autopilotMode = self.autopilotMode.clamp(0, 2);
        self.refFirstTo = self.refFirstTo.clamp(1, 15);
        self.refHeadStart = finite(self.refHeadStart as f32, 0.0, 30.0, 10.0) as f64;
        self.refTimeLimit = finite(self.refTimeLimit as f32, 30.0, 600.0, 180.0) as f64;
        self.refFalseStart = self.refFalseStart.clamp(0, 2);
        for name in [&mut self.leftTeamName, &mut self.rightTeamName] {
            *name = name.chars().filter(|c| !c.is_control()).take(7).collect();
        }
    }

    pub fn tag_font(&self) -> usize {
        TAG_FONTS.iter().position(|f| *f == self.tagFontName).unwrap_or(0)
    }

    pub fn rules(&self) -> Rules {
        Rules {
            head_start: self.refHeadStart,
            time_limit: self.refTimeLimit,
            first_to: self.refFirstTo,
            total_time: self.refTotalTime,
            auto_start: self.refAutoStart,
            replay_on_leave: self.refReplayOnLeave,
            false_start: [FalseStart::Ignore, FalseStart::Warn, FalseStart::Replay][self.refFalseStart.clamp(0, 2) as usize],
        }
    }
}

/// Puts the values from a file into `current`. Missing or broken ones keep what they were.
pub fn merge<T: Serialize + DeserializeOwned>(current: &mut T, text: &str) -> bool {
    let (Ok(Value::Object(file)), Ok(Value::Object(mut all))) = (serde_json::from_str(text.trim_start_matches('\u{feff}')), serde_json::to_value(&*current)) else {
        return false;
    };
    for (name, value) in file {
        let Some(old) = all.get(&name).cloned() else { continue };
        all.insert(name.clone(), value);
        if serde_json::from_value::<T>(Value::Object(all.clone())).is_err() {
            all.insert(name, old);
        }
    }
    match serde_json::from_value(Value::Object(all)) {
        Ok(merged) => {
            *current = merged;
            true
        }
        Err(_) => false,
    }
}

/// Writes beside the target first, so a crash in between can't damage the old file.
pub fn write_file(path: &Path, text: &str) -> std::io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_files_from_older_versions() {
        let mut s = Settings { autoDwell: 7.0, ..Settings::default() };
        let old = "\u{feff}{\"forward\": -2.5, \"fov\": 500.0, \"cameraLerp\": \"NaN\", \"themeIndex\": 40, \"refHeadStart\": 15.0, \"leftTeamName\": null, \"rightTeamName\": \"vmt\", \"gone\": 1, \"tagFontName\": \"Census\"}";
        assert!(merge(&mut s, old));
        s.clamp();
        assert_eq!((s.forward, s.fov, s.cameraLerp, s.autoDwell), (-2.5, 160.0, 0.05, 7.0));
        assert_eq!((s.themeIndex, s.refHeadStart, s.tag_font()), (8, 15.0, 2));
        assert_eq!((s.leftTeamName.as_str(), s.rightTeamName.as_str()), ("left", "vmt"));
        let before = s.clone();
        assert!(!merge(&mut s, "not json") && s == before);
        let text = serde_json::to_string_pretty(&s).unwrap();
        let mut again = Settings::default();
        assert!(merge(&mut again, &text) && again == s);
    }
}
