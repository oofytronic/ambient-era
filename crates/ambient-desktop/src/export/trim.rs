//! The sizes a book is printed at, and the room round the writing that each wants.
//!
//! A printer cuts a book to its trim size, and the pages at the binding need more room than the
//! pages' other edges, since some of the page is lost in the fold. How much more depends on how
//! many pages the book has: a thin book opens flat and a thick one does not. The margins here are
//! the usual ones for the size, and the room at the binding follows the page count, from the
//! least that printers of paperbacks ask for, a little more for a hardcover.

use super::book::Setup;

/// What a kind of book is, for what it adds to the room at the binding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Binding {
    /// A page of a manuscript, not a book: the same room all round.
    Loose,
    Paperback,
    Hardcover,
}

/// One size of book.
#[derive(Debug)]
pub(crate) struct Trim {
    /// What it is kept as, in the settings.
    pub key: &'static str,
    pub name: &'static str,
    /// What it is for, in a few words.
    pub note: &'static str,
    /// The size of the page after it is cut, in inches.
    pub width: f32,
    pub height: f32,
    pub binding: Binding,
}

/// The usual novel, which is what a size that is not known is taken to be.
const TRADE: Trim = Trim {
    key: "trade",
    name: "Trade paperback",
    note: "5.5 \u{00D7} 8.5 in. The usual novel",
    width: 5.5,
    height: 8.5,
    binding: Binding::Paperback,
};

/// The sizes offered, from the smallest.
pub(crate) const TRIMS: &[Trim] = &[
    Trim {
        key: "mass-market",
        name: "Mass market paperback",
        note: "4.25 \u{00D7} 6.87 in. The small paperback of a rack or a station",
        width: 4.25,
        height: 6.87,
        binding: Binding::Paperback,
    },
    Trim {
        key: "novella",
        name: "Novella",
        note: "5 \u{00D7} 8 in. A short book",
        width: 5.0,
        height: 8.0,
        binding: Binding::Paperback,
    },
    Trim {
        key: "b-format",
        name: "B format paperback",
        note: "129 \u{00D7} 198 mm. The usual British paperback",
        width: 5.08,
        height: 7.8,
        binding: Binding::Paperback,
    },
    Trim {
        key: "trade-5.25",
        name: "Trade paperback, small",
        note: "5.25 \u{00D7} 8 in",
        width: 5.25,
        height: 8.0,
        binding: Binding::Paperback,
    },
    TRADE,
    Trim {
        key: "trade-large",
        name: "Trade paperback, large",
        note: "6 \u{00D7} 9 in. Longer books and non-fiction",
        width: 6.0,
        height: 9.0,
        binding: Binding::Paperback,
    },
    Trim {
        key: "a5",
        name: "A5",
        note: "148 \u{00D7} 210 mm",
        width: 5.83,
        height: 8.27,
        binding: Binding::Paperback,
    },
    Trim {
        key: "hardcover",
        name: "Hardcover",
        note: "6 \u{00D7} 9 in. A novel in boards",
        width: 6.0,
        height: 9.0,
        binding: Binding::Hardcover,
    },
    Trim {
        key: "hardcover-royal",
        name: "Hardcover, royal",
        note: "156 \u{00D7} 234 mm (6.14 \u{00D7} 9.21 in)",
        width: 6.1417,
        height: 9.2126,
        binding: Binding::Hardcover,
    },
    Trim {
        key: "hardcover-small",
        name: "Hardcover, small",
        note: "5.5 \u{00D7} 8.5 in",
        width: 5.5,
        height: 8.5,
        binding: Binding::Hardcover,
    },
    Trim {
        key: "manuscript",
        name: "Manuscript",
        note: "8.5 \u{00D7} 11 in, an inch all round. Not a book",
        width: 8.5,
        height: 11.0,
        binding: Binding::Loose,
    },
];

/// The size that is kept under a name, or the trade paperback.
pub(crate) fn find(key: &str) -> &'static Trim {
    TRIMS
        .iter()
        .find(|each| each.key == key)
        .or_else(|| TRIMS.iter().find(|each| each.key == "trade"))
        .unwrap_or(&TRADE)
}

/// The room at the binding, in inches, for a book of this many pages: the least a printer of
/// paperbacks asks for, which grows as the book thickens.
fn gutter(pages: usize) -> f32 {
    match pages {
        0..=150 => 0.375,
        151..=300 => 0.5,
        301..=500 => 0.625,
        501..=700 => 0.75,
        _ => 0.875,
    }
}

/// The pages of a trim size, with the room round the writing for a book of `pages` pages.
pub(crate) fn setup_for(trim: &Trim, pages: usize) -> Setup {
    let points = |inches: f32| inches * 72.0;
    if trim.binding == Binding::Loose {
        return Setup {
            width: points(trim.width),
            height: points(trim.height),
            top: 72.0,
            bottom: 72.0,
            inside: 72.0,
            outside: 72.0,
        };
    }
    // The other edges grow with the page, since a small page has less to spare.
    let (top, bottom, outside) = if trim.width < 4.8 {
        (0.55, 0.62, 0.42)
    } else if trim.width < 5.8 {
        (0.7, 0.78, 0.55)
    } else {
        (0.78, 0.86, 0.62)
    };
    let binding = if trim.binding == Binding::Hardcover {
        0.125
    } else {
        0.0
    };
    // Never less than the outside edge and a little over, so the page looks even when open.
    let inside = gutter(pages).max(outside + 0.15) + binding;
    Setup {
        width: points(trim.width),
        height: points(trim.height),
        top: points(top),
        bottom: points(bottom),
        inside: points(inside),
        outside: points(outside),
    }
}

#[cfg(test)]
mod tests {
    use super::{TRIMS, find, setup_for};

    #[test]
    fn every_size_has_room_for_writing_and_the_binding_takes_more_as_the_book_thickens() {
        for trim in TRIMS {
            let thin = setup_for(trim, 100);
            let thick = setup_for(trim, 600);
            assert!(thin.text_width() > 100.0, "{}", trim.name);
            assert!(thin.text_height() > 200.0, "{}", trim.name);
            assert!(thick.inside >= thin.inside, "{}", trim.name);
            assert!(
                thick.text_width() <= thin.text_width() + 0.01,
                "{}",
                trim.name
            );
        }
        // A thick paperback has more at the fold than a thin one, and a hardcover more than a
        // paperback of the same size.
        let trade = find("trade");
        assert!(setup_for(trade, 600).inside > setup_for(trade, 100).inside);
        assert!(
            setup_for(find("hardcover"), 200).inside > setup_for(find("trade-large"), 200).inside
        );
        // A name that is not one is the trade paperback.
        assert_eq!(find("nonsense").key, "trade");
    }

    #[test]
    fn the_sizes_are_the_ones_printers_use() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.02;
        let trade = find("trade");
        assert!(near(trade.width, 5.5) && near(trade.height, 8.5));
        let mass = find("mass-market");
        assert!(near(mass.width, 4.25) && near(mass.height, 6.87));
        let royal = find("hardcover-royal");
        assert!(near(royal.width * 25.4, 156.0) && near(royal.height * 25.4, 234.0));
        let keys: Vec<&str> = TRIMS.iter().map(|each| each.key).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len(), "no two share a key");
    }
}
