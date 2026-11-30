//! The accent colors: the blue the window has always had, and the same pair in other hues.
//!
//! The blue is a pair, a light one for the dark theme and a dark one for the light theme. In
//! OKLCH, a space where equal steps look equal, the two sit at one lightness each (0.70 and 0.38)
//! and one chroma each (0.11 and 0.089), at the same hue. Every other accent keeps the dark
//! theme's lightness and chroma and only turns the hue. On the light theme the same rule made the
//! warm hues, yellow and orange most of all, a muddy brown, since a dark yellow is brown. So each
//! of them has its own lightness and chroma there: lighter and stronger, as light as keeps five to
//! one against the page (the blue is nearer eight), so it still reads as what it is called.
//! Where a hue cannot hold the chroma inside what a screen can show, the chroma is lowered.
//!
//! The choice is one answer for every thread, as the clock's hour setting is, so any code can ask
//! for the accent without being handed the window's state.

use std::sync::atomic::{AtomicU8, Ordering};

use iced::Color;

/// The accents, in the order they are listed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Accent {
    #[default]
    Blue,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
}

pub(super) const ALL: [Accent; 8] = [
    Accent::Blue,
    Accent::Teal,
    Accent::Green,
    Accent::Yellow,
    Accent::Orange,
    Accent::Red,
    Accent::Pink,
    Accent::Purple,
];

/// Lightness and chroma of the accent on the dark theme. Every accent keeps them.
const DARK: (f32, f32) = (0.704, 0.110);

static CURRENT: AtomicU8 = AtomicU8::new(0);

impl Accent {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Teal => "Teal",
            Self::Green => "Green",
            Self::Yellow => "Yellow",
            Self::Orange => "Orange",
            Self::Red => "Red",
            Self::Pink => "Pink",
            Self::Purple => "Purple",
        }
    }

    /// What is kept in the profile.
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Teal => "teal",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Orange => "orange",
            Self::Red => "red",
            Self::Pink => "pink",
            Self::Purple => "purple",
        }
    }

    /// The accent for a kept word. Anything else is the blue.
    pub(super) fn parse(word: &str) -> Self {
        ALL.into_iter()
            .find(|accent| accent.key() == word)
            .unwrap_or_default()
    }

    /// Where on the color wheel it is, in degrees.
    fn hue(self) -> f32 {
        match self {
            Self::Blue => 249.3,
            Self::Teal => 192.0,
            Self::Green => 145.0,
            Self::Yellow => 95.0,
            Self::Orange => 55.0,
            Self::Red => 25.0,
            Self::Pink => 355.0,
            Self::Purple => 305.0,
        }
    }

    /// Lightness and chroma on the light theme, each chosen to be as light and as strong as
    /// keeps five to one against the page.
    fn light(self) -> (f32, f32) {
        match self {
            Self::Blue => (0.379, 0.0887),
            Self::Teal => (0.475, 0.095),
            Self::Green => (0.475, 0.115),
            Self::Yellow => (0.485, 0.125),
            Self::Orange => (0.500, 0.150),
            Self::Red => (0.505, 0.160),
            Self::Pink => (0.505, 0.150),
            Self::Purple => (0.500, 0.135),
        }
    }

    /// The color as three bytes, for the dark theme or the light one.
    pub(super) fn rgb(self, dark: bool) -> [u8; 3] {
        // The blue is the one the window was drawn with, so it is exactly that.
        if self == Self::Blue {
            return if dark {
                [0x66, 0xA5, 0xE1]
            } else {
                [0x16, 0x44, 0x6F]
            };
        }
        let (lightness, chroma) = if dark { DARK } else { self.light() };
        from_oklch(lightness, chroma, self.hue())
    }

    pub(super) fn color(self, dark: bool) -> Color {
        let [r, g, b] = self.rgb(dark);
        Color::from_rgb8(r, g, b)
    }
}

/// The accent in use.
pub(super) fn current() -> Accent {
    ALL.get(usize::from(CURRENT.load(Ordering::Relaxed)))
        .copied()
        .unwrap_or_default()
}

pub(super) fn set(accent: Accent) {
    let at = ALL.iter().position(|each| *each == accent).unwrap_or(0);
    CURRENT.store(u8::try_from(at).unwrap_or(0), Ordering::Relaxed);
}

/// The accent in use, as three bytes.
pub(super) fn rgb(dark: bool) -> [u8; 3] {
    current().rgb(dark)
}

/// The accent in use, as a color.
pub(super) fn color(dark: bool) -> Color {
    current().color(dark)
}

/// A color from OKLCH, with the chroma lowered until it fits what a screen can show.
fn from_oklch(lightness: f32, chroma: f32, hue: f32) -> [u8; 3] {
    let mut chroma = chroma;
    loop {
        let (r, g, b) = linear(lightness, chroma, hue);
        let inside = |c: f32| (-0.0005..=1.0005).contains(&c);
        if (inside(r) && inside(g) && inside(b)) || chroma <= 0.0 {
            return [encode(r), encode(g), encode(b)];
        }
        chroma = (chroma - 0.002).max(0.0);
    }
}

/// Linear sRGB for an OKLCH color.
#[allow(clippy::many_single_char_names)]
fn linear(lightness: f32, chroma: f32, hue: f32) -> (f32, f32, f32) {
    let (sin, cos) = hue.to_radians().sin_cos();
    let (a, b) = (chroma * cos, chroma * sin);
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    (
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn encode(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let c = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::{ALL, Accent};

    /// The WCAG contrast ratio of two colors.
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        let light = |rgb: [u8; 3]| {
            let part = |byte: u8| {
                let c = f32::from(byte) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(rgb[0]) + 0.7152 * part(rgb[1]) + 0.0722 * part(rgb[2])
        };
        let (x, y) = (light(a), light(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn the_blue_is_the_blue_the_window_was_drawn_with_and_the_others_are_not_it() {
        assert_eq!(Accent::Blue.rgb(true), [0x66, 0xA5, 0xE1]);
        assert_eq!(Accent::Blue.rgb(false), [0x16, 0x44, 0x6F]);
        for accent in ALL.into_iter().skip(1) {
            assert_ne!(accent.rgb(true), Accent::Blue.rgb(true), "{accent:?}");
            assert_ne!(accent.rgb(false), Accent::Blue.rgb(false), "{accent:?}");
        }
        // No two accents are the same color on either theme.
        for dark in [true, false] {
            let mut seen: Vec<[u8; 3]> = ALL.iter().map(|accent| accent.rgb(dark)).collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), ALL.len(), "dark: {dark}");
        }
    }

    #[test]
    fn every_accent_reads_against_its_page_as_the_blue_does() {
        let (dark_page, light_page) = ([0x1C, 0x19, 0x17], [0xED, 0xEA, 0xDE]);
        let blue_dark = contrast(Accent::Blue.rgb(true), dark_page);
        let blue_light = contrast(Accent::Blue.rgb(false), light_page);
        for accent in ALL {
            let dark = contrast(accent.rgb(true), dark_page);
            let light = contrast(accent.rgb(false), light_page);
            assert!(dark >= 4.5, "{accent:?} on dark: {dark}");
            assert!(light >= 4.5, "{accent:?} on light: {light}");
            // On the dark theme within a step of the blue, which is the distance they keep. On the
            // light theme lighter than the blue, and still five to one.
            assert!(
                (dark - blue_dark).abs() < 2.0,
                "{accent:?} on dark: {dark} against {blue_dark}"
            );
            assert!(
                light <= blue_light,
                "{accent:?} on light: {light} against {blue_light}"
            );
            assert!(
                accent == Accent::Blue || light >= 5.0,
                "{accent:?} on light: {light}"
            );
        }
    }

    #[test]
    fn a_kept_word_is_read_back_and_anything_else_is_blue() {
        for accent in ALL {
            assert_eq!(Accent::parse(accent.key()), accent);
        }
        assert_eq!(Accent::parse("chartreuse"), Accent::Blue);
        assert_eq!(Accent::parse(""), Accent::Blue);
    }
}
