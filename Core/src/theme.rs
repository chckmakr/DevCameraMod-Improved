//! Menu colours and which season fits today's date.

use crate::math::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Season {
    Forest,
    Winter,
    Christmas,
    Halloween,
    Spring,
    Easter,
    Summer,
    Cosmic,
    Autumn,
}

pub struct Theme {
    pub name: &'static str,
    pub season: Season,
    pub sky: [Color; 3],
    /// The sheet behind the controls.
    pub panel: Color,
    pub line: Color,
    pub control: Color,
    pub hover: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub highlight: Color,
    pub text: Color,
    pub muted: Color,
    pub disabled: Color,
}

impl Theme {
    pub fn light(&self) -> bool {
        self.panel.g > 0.5
    }

    /// Green and red that can also be read on a light theme.
    pub fn ink(&self, color: Color) -> Color {
        if self.light() { color.lerp(Color::BLACK, 0.45) } else { color }
    }
}

pub const GOOD: Color = rgb(0x5FD38A);
pub const WARN: Color = rgb(0xE8C15A);
pub const BAD: Color = rgb(0xF0716B);

pub const AUTO: i32 = -1;

const fn theme(name: &'static str, season: Season, sky: [u32; 3], c: [u32; 10]) -> Theme {
    Theme {
        name,
        season,
        sky: [rgb(sky[0]), rgb(sky[1]), rgb(sky[2])],
        panel: rgb(c[0]),
        line: rgb(c[1]),
        control: rgb(c[2]),
        hover: rgb(c[3]),
        accent: rgb(c[4]),
        on_accent: rgb(c[5]),
        highlight: rgb(c[6]),
        text: rgb(c[7]),
        muted: rgb(c[8]),
        disabled: rgb(c[9]),
    }
}

/// Settings files store the position in this list, so only add to the end.
pub static THEMES: [Theme; 9] = [
    theme(
        "Forest",
        Season::Forest,
        [0x140E26, 0x2C1F52, 0x7D5AA8],
        [0x171225, 0x3B2F58, 0x2E2447, 0x40335F, 0x8B5CF6, 0xFFFFFF, 0xC3A6FF, 0xF5F2FF, 0xADA0C8, 0x73688C],
    ),
    theme(
        "Winter",
        Season::Winter,
        [0x0A1430, 0x152C54, 0x4F7FAE],
        [0x121D2D, 0x293C55, 0x24364F, 0x324A6B, 0x7EC7F6, 0x0A1C2D, 0xA4DAFC, 0xEEF4FA, 0x9FB4CE, 0x5F728C],
    ),
    theme(
        "Christmas",
        Season::Christmas,
        [0x0B1D26, 0x123634, 0x3C7568],
        [0x11231C, 0x284539, 0x213C31, 0x2F5042, 0xD03038, 0xFFFFFF, 0xFFD678, 0xF4F7F2, 0xA8C2B5, 0x658073],
    ),
    theme(
        "Halloween",
        Season::Halloween,
        [0x120B20, 0x2A1A44, 0x6B3A5E],
        [0x181122, 0x382A4D, 0x302442, 0x42325A, 0xF57F24, 0x230F00, 0xFFA85A, 0xF2ECFA, 0xB0A2C6, 0x706387],
    ),
    theme(
        "Spring",
        Season::Spring,
        [0xBFE0F5, 0xE6EFF4, 0xFDEBE4],
        [0xFBF7F2, 0xE5DCD6, 0xEEE2DE, 0xE2D2CE, 0xC94775, 0xFFFFFF, 0xB83464, 0x362E36, 0x6C6068, 0xAAA0A3],
    ),
    theme(
        "Easter",
        Season::Easter,
        [0x1D1634, 0x3B2C62, 0xA5709E],
        [0x1E1733, 0x453663, 0x3A2C59, 0x4F3D75, 0xD69BFF, 0x26123A, 0xF5B6D7, 0xFFF7FF, 0xBCABD6, 0x776A93],
    ),
    theme(
        "Summer",
        Season::Summer,
        [0x0B3550, 0x1F6680, 0xF2935A],
        [0x0B2F43, 0x1E4F68, 0x18485F, 0x22607D, 0xFFC642, 0x332300, 0xFFD570, 0xF0FAFC, 0xA2CBD8, 0x588699],
    ),
    theme(
        "Cosmic",
        Season::Cosmic,
        [0x070816, 0x10133A, 0x3A1F6B],
        [0x0C0E20, 0x2A2F5E, 0x1E2348, 0x2D346A, 0x5B86FF, 0xFFFFFF, 0xD07BFF, 0xEFF2FF, 0xA3A9D6, 0x626896],
    ),
    theme(
        "Autumn",
        Season::Autumn,
        [0x2A1A1A, 0x5A3226, 0xD9803C],
        [0x2A1C15, 0x503729, 0x473025, 0x5E4031, 0xE37E32, 0x261305, 0xF8B266, 0xFAF0E4, 0xCBB09A, 0x876D5B],
    ),
];

/// The order in the menu.
pub const CHOICES: [i32; 10] = [AUTO, 2, 1, 4, 5, 6, 8, 3, 0, 7];

/// The theme for a date written as year, month and day in one number, like 20261225.
pub fn for_day(day: i32) -> usize {
    let (year, month, date) = (day / 10000, day / 100 % 100, day % 100);
    let (easter_month, easter_day) = easter(year);
    // Days since the start of March, close enough for comparing March and April.
    let count = |month: i32, day: i32| (month - 3) * 31 + day;
    let gap = count(month, date) - count(easter_month, easter_day);
    let season = match month {
        3 | 4 if (-10..=1).contains(&gap) => Season::Easter,
        12 => Season::Christmas,
        1 if date <= 6 => Season::Christmas,
        1 | 2 => Season::Winter,
        3..=5 => Season::Spring,
        6..=8 => Season::Summer,
        10 => Season::Halloween,
        _ => Season::Autumn,
    };
    THEMES.iter().position(|t| t.season == season).unwrap_or(0)
}

/// Month and day of Western Easter (Meeus, Jones and Butcher).
fn easter(year: i32) -> (i32, i32) {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let d = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let e = (32 + 2 * (b % 4) + 2 * (c / 4) - d - c % 4) % 7;
    let f = d + e - 7 * ((a + 11 * d + 22 * e) / 451) + 114;
    (f / 31, f % 31 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasons_follow_the_calendar() {
        assert_eq!([easter(2024), easter(2025), easter(2026), easter(2027)], [(3, 31), (4, 20), (4, 5), (3, 28)]);
        for (day, season) in [
            (20261227, Season::Christmas),
            (20270106, Season::Christmas),
            (20270107, Season::Winter),
            (20270327, Season::Easter),
            (20270401, Season::Spring),
            (20260326, Season::Easter),
            (20260407, Season::Spring),
            (20260701, Season::Summer),
            (20260915, Season::Autumn),
            (20261031, Season::Halloween),
            (20261101, Season::Autumn),
        ] {
            assert_eq!(THEMES[for_day(day)].season, season, "{day}");
        }
    }
}
