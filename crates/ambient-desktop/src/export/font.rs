//! The fonts a book is set in, and how wide each letter is in them.
//!
//! A page has to be laid out with the real width of every letter, and a PDF has to carry the
//! fonts it uses, so the same four faces the window writes in are read here: the letter table, to
//! find a letter, and the widths. The text is one face for each of regular, bold, italic, and
//! bold italic, and a plain sans face for code, since no monospace face is shipped.

// The arithmetic here is in points and in counts of lines, words, and pages, all far inside the
// range these conversions can lose, so they are allowed in this file.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use ttf_parser::Face;

/// How a run of words is drawn.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

/// One face: its bytes, and what is read out of them.
pub(crate) struct Font {
    pub data: &'static [u8],
    face: Face<'static>,
    /// Units to the em.
    units: f32,
}

impl Font {
    fn load(data: &'static [u8]) -> Option<Self> {
        let face = Face::parse(data, 0).ok()?;
        let units = f32::from(face.units_per_em()).max(1.0);
        Some(Self { data, face, units })
    }

    /// The glyph for a letter, if the font has one.
    pub(crate) fn glyph(&self, ch: char) -> Option<u16> {
        self.face.glyph_index(ch).map(|glyph| glyph.0)
    }

    /// How wide a glyph is, as a fraction of the em.
    pub(crate) fn advance(&self, glyph: u16) -> f32 {
        self.face
            .glyph_hor_advance(ttf_parser::GlyphId(glyph))
            .map_or(0.5, |units| f32::from(units) / self.units)
    }

    /// How high the letters go above the line, and how far below, as fractions of the em.
    pub(crate) fn ascent(&self) -> f32 {
        f32::from(self.face.ascender()) / self.units
    }

    pub(crate) fn descent(&self) -> f32 {
        f32::from(self.face.descender()) / self.units
    }

    /// The box that holds every glyph, in thousandths of the em, as a PDF wants it.
    pub(crate) fn bbox(&self) -> [i32; 4] {
        let b = self.face.global_bounding_box();
        let scale = |value: i16| -> i32 { (f32::from(value) * 1000.0 / self.units).round() as i32 };
        [
            scale(b.x_min),
            scale(b.y_min),
            scale(b.x_max),
            scale(b.y_max),
        ]
    }

    pub(crate) fn cap_height(&self) -> f32 {
        self.face
            .capital_height()
            .map_or(0.7, |units| f32::from(units) / self.units)
    }

    pub(crate) fn italic_angle(&self) -> f32 {
        self.face.italic_angle()
    }

    /// The number of glyphs, which a PDF needs to give every one its width.
    pub(crate) fn glyph_count(&self) -> u16 {
        self.face.number_of_glyphs()
    }
}

/// The five faces.
pub(crate) struct Fonts {
    regular: Font,
    bold: Font,
    italic: Font,
    bold_italic: Font,
    code: Font,
}

impl Fonts {
    /// The faces the window ships. `None` only if one of them cannot be read.
    pub(crate) fn shipped() -> Option<Self> {
        Some(Self {
            regular: Font::load(crate::SERIF_BYTES)?,
            bold: Font::load(crate::SERIF_BOLD_BYTES)?,
            italic: Font::load(crate::SERIF_ITALIC_BYTES)?,
            bold_italic: Font::load(crate::SERIF_BOLD_ITALIC_BYTES)?,
            code: Font::load(crate::SANS_BYTES)?,
        })
    }

    /// The face a style is drawn in.
    pub(crate) fn face(&self, style: Style) -> &Font {
        if style.code {
            return &self.code;
        }
        match (style.bold, style.italic) {
            (false, false) => &self.regular,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            (true, true) => &self.bold_italic,
        }
    }

    /// The five faces, in the order a PDF numbers them.
    pub(crate) fn all(&self) -> [(Style, &Font); 5] {
        [
            (Style::default(), &self.regular),
            (
                Style {
                    bold: true,
                    ..Style::default()
                },
                &self.bold,
            ),
            (
                Style {
                    italic: true,
                    ..Style::default()
                },
                &self.italic,
            ),
            (
                Style {
                    bold: true,
                    italic: true,
                    code: false,
                },
                &self.bold_italic,
            ),
            (
                Style {
                    code: true,
                    ..Style::default()
                },
                &self.code,
            ),
        ]
    }

    /// The glyph a letter is drawn with in a style, falling back to the regular face and then to
    /// a space, so a letter the fonts do not have is a gap and not a wrong mark.
    pub(crate) fn glyph(&self, style: Style, ch: char) -> (Style, u16) {
        let wanted = self.face(style);
        if let Some(glyph) = wanted.glyph(ch) {
            return (style, glyph);
        }
        let plain = Style::default();
        if let Some(glyph) = self.regular.glyph(ch) {
            return (plain, glyph);
        }
        (plain, self.regular.glyph(' ').unwrap_or(0))
    }

    /// How wide some words are in a style at a size, in points.
    pub(crate) fn width(&self, text: &str, style: Style, size: f32) -> f32 {
        text.chars()
            .map(|ch| {
                let (used, glyph) = self.glyph(style, ch);
                self.face(used).advance(glyph) * size
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::{Fonts, Style};

    #[test]
    fn the_shipped_faces_have_the_letters_a_book_needs() {
        let fonts = Fonts::shipped().expect("the fonts read");
        for (style, font) in fonts.all() {
            for ch in "abcXYZ019 .,;:!?()-".chars() {
                assert!(font.glyph(ch).is_some(), "{style:?} has no {ch:?}");
            }
        }
        // The marks of good typesetting are in the text faces: curly quotes, dashes, an ellipsis,
        // and the accented letters of the common languages.
        let regular = fonts.face(Style::default());
        for ch in "\u{201C}\u{201D}\u{2018}\u{2019}\u{2013}\u{2014}\u{2026}éèüñçßøå".chars()
        {
            assert!(regular.glyph(ch).is_some(), "the text face has no {ch:?}");
        }
    }

    #[test]
    fn a_word_is_as_wide_as_its_letters_and_bold_is_wider() {
        let fonts = Fonts::shipped().expect("the fonts read");
        let plain = fonts.width("Chapter", Style::default(), 10.0);
        let bold = fonts.width(
            "Chapter",
            Style {
                bold: true,
                ..Style::default()
            },
            10.0,
        );
        assert!((20.0..60.0).contains(&plain), "{plain}");
        assert!(bold > plain, "{bold} against {plain}");
        // Twice the size is twice the width.
        let big = fonts.width("Chapter", Style::default(), 20.0);
        assert!((big - 2.0 * plain).abs() < 0.01);
        // A letter the faces do not have is a gap and not a crash.
        assert!(fonts.width("\u{1F600}", Style::default(), 10.0) >= 0.0);
    }
}
