//! The notes of an export as a book: a title, who wrote it, and a chapter for each note.

use super::ast::{self, Block};
use super::{Piece, heading_of, html_of};

/// One note, as a chapter.
pub(crate) struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

/// What an ePub, a Word file, or a PDF is made from.
pub(crate) struct Book {
    pub title: String,
    pub author: String,
    pub chapters: Vec<Chapter>,
    /// A group of notes is a book with a title page and chapters. One note is a single piece.
    pub group: bool,
}

/// The book the pieces make. A heading in a note is a level under the chapter it is in.
pub(crate) fn book_of(name: &str, pieces: &[Piece], group: bool, author: &str) -> Book {
    let title = name.trim();
    Book {
        title: if title.is_empty() {
            "Untitled".to_owned()
        } else {
            title.to_owned()
        },
        author: author.trim().to_owned(),
        chapters: pieces
            .iter()
            .map(|piece| Chapter {
                title: heading_of(piece).to_owned(),
                blocks: ast::blocks_of(&html_of(&piece.body, 1)),
            })
            .collect(),
        group,
    }
}

/// A name for the book that no other has, which a reader keeps it by, made from what is in it.
pub(crate) fn identifier(book: &Book) -> String {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    let mut feed = |text: &str| {
        for byte in text.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
    };
    feed(&book.title);
    feed(&book.author);
    for chapter in &book.chapters {
        feed(&chapter.title);
        feed(&ast::plain_blocks(&chapter.blocks));
    }
    let other = hash.rotate_left(29) ^ 0x9E37_79B9_7F4A_7C15;
    format!(
        "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        hash >> 32,
        (hash >> 16) & 0xFFFF,
        hash & 0xFFF,
        (other >> 48) & 0xFFF,
        other & 0xFFFF_FFFF_FFFF
    )
}

/// The size of a page and the room round the writing, in points, a seventy-second of an inch.
/// The inside margin is the one at the binding, and a book's pages face each other, so the
/// outside one is the other way round on a page on the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Setup {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub bottom: f32,
    pub inside: f32,
    pub outside: f32,
}

impl Setup {
    /// How wide the writing is.
    pub(crate) fn text_width(&self) -> f32 {
        (self.width - self.inside - self.outside).max(36.0)
    }

    /// How tall the writing is.
    pub(crate) fn text_height(&self) -> f32 {
        (self.height - self.top - self.bottom).max(36.0)
    }
}

/// What a book is made with beside its words: who wrote it, and the pages it is set on.
#[derive(Clone, Debug)]
pub(crate) struct Options {
    pub author: String,
    /// The size of page the book is cut to.
    pub trim: &'static super::trim::Trim,
    /// How the words are set, for a PDF.
    pub typeset: super::layout::Typeset,
    /// The strip past the trim a printer cuts away, in points, for a PDF. None for a book with no
    /// picture that runs to the edge.
    pub bleed: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            author: String::new(),
            trim: super::trim::find("manuscript"),
            typeset: super::layout::Typeset::default(),
            bleed: 0.0,
        }
    }
}

impl Options {
    /// The pages the book is set on, with the room at the binding for this many pages.
    pub(crate) fn setup(&self, pages: usize) -> Setup {
        super::trim::setup_for(self.trim, pages)
    }
}
