//! A book laid out on pages: the lines broken, the pages filled, the heads and numbers put on.
//!
//! This is the one place that decides where every word of a printed book goes. The PDF writer
//! and the preview both draw what is here, so what is seen before it is made is what is made.
//!
//! Lines are broken to leave the least gap left over in all of them together, not one at a time,
//! and a justified line spreads its gap between its words. Nothing is hyphenated, since no
//! dictionary is shipped, so a narrow page set justified shows wider gaps than one with a
//! ragged edge. A paragraph never leaves one line alone at the foot or head of a page, a
//! heading never ends one, a chapter starts on a right hand page, and the pages of the front
//! of the book carry no number.

// The arithmetic here is in points and in counts of lines, words, and pages, all far inside the
// range these conversions can lose, so they are allowed in this file.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use super::ast::{Align, Block, Inline, Item as ListItem};
use super::book::{Book, Setup};
use super::font::{Fonts, Style};

/// How the words are set: the size of the text, the space between lines, and how the edges look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Typeset {
    /// The size of the text, in points.
    pub size: f32,
    /// The distance from one line to the next, as a multiple of the size.
    pub leading: f32,
    /// Whether the right edge is straight.
    pub justify: bool,
    /// How far a paragraph is indented, in ems.
    pub indent: f32,
    /// Whether a page carries the name of the book or of the chapter at its head.
    pub heads: bool,
}

impl Default for Typeset {
    fn default() -> Self {
        Self {
            size: 10.5,
            leading: 1.38,
            justify: true,
            indent: 1.3,
            heads: true,
        }
    }
}

/// A piece of a line, in one style.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub style: Style,
    pub text: String,
}

/// A thing on a page. Positions are in points from the top left corner of the page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mark {
    /// A line of words, from its left end, on its baseline. `extra` is the room added to each
    /// space to make the line reach the edge.
    Text {
        x: f32,
        y: f32,
        size: f32,
        runs: Vec<Run>,
        extra: f32,
    },
    /// A filled box: a highlight, an underline, a rule.
    Fill {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 3],
    },
    /// A picture, by the name the notes use.
    Picture {
        name: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    /// Where a link can be pressed.
    Link {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        href: String,
    },
}

/// A page.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Page {
    pub marks: Vec<Mark>,
    /// The number it carries, or none in the front of the book and on a blank page.
    pub number: Option<u32>,
    /// What its head says, or nothing on a page that opens a chapter or is blank.
    pub head: Option<String>,
    /// The name of the chapter that begins on it.
    pub opens: Option<String>,
}

/// A word, with where it starts on its line.
pub(crate) struct Word {
    pub x: f32,
    pub text: String,
    pub style: Style,
}

/// The words of a line of text one by one, each with its place, which is how the PDF and the
/// preview put them down.
pub(crate) fn words_of(mark: &Mark, fonts: &Fonts) -> Vec<Word> {
    let Mark::Text {
        x,
        size,
        runs,
        extra,
        ..
    } = mark
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut at = *x;
    for run in runs {
        let mut chunk = String::new();
        for ch in run.text.chars() {
            chunk.push(ch);
            if ch == ' ' {
                let width = fonts.width(&chunk, run.style, *size);
                out.push(Word {
                    x: at,
                    text: std::mem::take(&mut chunk),
                    style: run.style,
                });
                at += width + extra;
            }
        }
        if !chunk.is_empty() {
            let width = fonts.width(&chunk, run.style, *size);
            out.push(Word {
                x: at,
                text: chunk,
                style: run.style,
            });
            at += width;
        }
    }
    out
}

/// A piece of a paragraph that stays together: letters with no space between them.
#[derive(Clone, Debug)]
struct Frag {
    text: String,
    style: Style,
    strike: bool,
    mark: bool,
    link: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Atom {
    frags: Vec<Frag>,
    width: f32,
    /// The line has to end after this one.
    stop: bool,
}

/// The state of the text being gathered into atoms.
#[derive(Clone, Default)]
struct Look {
    style: Style,
    strike: bool,
    mark: bool,
    link: Option<String>,
}

/// What a paragraph's runs are cut into.
struct Gather {
    atoms: Vec<Atom>,
    open: Atom,
    /// Pictures found in the runs, which are laid out after the words.
    pictures: Vec<(String, String)>,
}

impl Gather {
    fn new() -> Self {
        Self {
            atoms: Vec::new(),
            open: Atom::default(),
            pictures: Vec::new(),
        }
    }

    fn close(&mut self, stop: bool) {
        if !self.open.frags.is_empty() || stop {
            let mut atom = std::mem::take(&mut self.open);
            atom.stop = stop;
            self.atoms.push(atom);
        }
    }

    fn push(&mut self, ch: char, look: &Look) {
        let same = self.open.frags.last().is_some_and(|frag| {
            frag.style == look.style
                && frag.strike == look.strike
                && frag.mark == look.mark
                && frag.link == look.link
        });
        if !same {
            self.open.frags.push(Frag {
                text: String::new(),
                style: look.style,
                strike: look.strike,
                mark: look.mark,
                link: look.link.clone(),
            });
        }
        if let Some(frag) = self.open.frags.last_mut() {
            frag.text.push(ch);
        }
    }

    fn runs(&mut self, list: &[Inline], look: &Look) {
        for run in list {
            match run {
                Inline::Text(words) => {
                    for ch in words.chars() {
                        if ch.is_whitespace() {
                            self.close(false);
                        } else {
                            self.push(ch, look);
                        }
                    }
                }
                Inline::Strong(kids) => {
                    let mut next = look.clone();
                    next.style.bold = true;
                    self.runs(kids, &next);
                }
                Inline::Em(kids) => {
                    let mut next = look.clone();
                    next.style.italic = !look.style.italic;
                    self.runs(kids, &next);
                }
                Inline::Del(kids) => {
                    let mut next = look.clone();
                    next.strike = true;
                    self.runs(kids, &next);
                }
                Inline::Mark(kids) => {
                    let mut next = look.clone();
                    next.mark = true;
                    self.runs(kids, &next);
                }
                Inline::Code(code) => {
                    let mut next = look.clone();
                    next.style.code = true;
                    for ch in code.chars() {
                        if ch.is_whitespace() {
                            self.close(false);
                        } else {
                            self.push(ch, &next);
                        }
                    }
                }
                Inline::Link { href, kids } => {
                    let mut next = look.clone();
                    next.link = Some(href.clone());
                    self.runs(kids, &next);
                }
                Inline::Image { src, alt } => self.pictures.push((src.clone(), alt.clone())),
                Inline::Break => self.close(true),
            }
        }
    }

    fn finish(mut self) -> (Vec<Atom>, Vec<(String, String)>) {
        self.close(false);
        (self.atoms, self.pictures)
    }
}

/// What a line is made of.
struct Line {
    /// The atoms from, to.
    from: usize,
    to: usize,
    /// How wide the words are, with a space between each.
    width: f32,
    /// Whether it is the last of its paragraph or ends at a stop, so it is left as it falls.
    last: bool,
}

/// Where and how a paragraph is set: points in from the margin, how wide, how far the first
/// line is indented, the size, and whether the right edge is straight.
#[derive(Clone, Copy)]
struct Para {
    left: f32,
    width: f32,
    indent: f32,
    size: f32,
    justify: bool,
}

/// A book being laid out.
struct Flow<'a> {
    fonts: &'a Fonts,
    setup: Setup,
    set: Typeset,
    /// The pages made so far, not counting the one being filled.
    pages: Vec<Page>,
    page: Page,
    /// How far down the writing the next line goes, in points from the top margin.
    y: f32,
    /// What the pages of the chapter being laid out carry at their head.
    chapter: String,
    /// The number of the next numbered page.
    next_number: Option<u32>,
    /// The size in pixels of a picture by name.
    sizes: &'a dyn Fn(&str) -> Option<(u32, u32)>,
}

impl Flow<'_> {
    fn line_height(&self, size: f32) -> f32 {
        size * self.set.leading
    }

    /// The left margin of the page being filled: the inside one on a right hand page.
    fn left(&self) -> f32 {
        if (self.pages.len() + 1) % 2 == 1 {
            self.setup.inside
        } else {
            self.setup.outside
        }
    }

    fn measure(&self) -> f32 {
        self.setup.text_width()
    }

    fn room(&self) -> f32 {
        self.setup.text_height() - self.y
    }

    /// End the page being filled and begin another.
    fn new_page(&mut self) {
        let number = self.next_number;
        if let Some(n) = self.next_number.as_mut() {
            *n += 1;
        }
        let mut done = std::mem::take(&mut self.page);
        done.number = number;
        self.pages.push(done);
        self.y = 0.0;
        self.page.head = (!self.chapter.is_empty()).then(|| self.chapter.clone());
    }

    /// Make sure `height` fits, or begin a new page.
    fn need(&mut self, height: f32) {
        if height > self.room() && self.y > 0.0 {
            self.new_page();
        }
    }

    /// Begin on a right hand page, leaving the one before blank if it has to.
    fn recto(&mut self) {
        if self.y > 0.0 || !self.page.marks.is_empty() {
            self.new_page();
        }
        if (self.pages.len() + 1).is_multiple_of(2) {
            let keep = self.next_number;
            self.page.head = None;
            self.next_number = None;
            self.new_page();
            self.next_number = keep;
        }
        self.page.head = None;
    }

    /// The baseline of a line whose top is `top`, in the page's own points.
    fn baseline(&self, top: f32, size: f32) -> f32 {
        let font = self.fonts.face(Style::default());
        let content = (font.ascent() - font.descent()) * size;
        let half = (self.line_height(size) - content) / 2.0;
        self.setup.top + top + half + font.ascent() * size
    }

    fn put(&mut self, mark: Mark) {
        self.page.marks.push(mark);
    }
}

/// The widths of the atoms, and of a space after each.
fn measure_atoms(atoms: &mut [Atom], fonts: &Fonts, size: f32) {
    for atom in atoms {
        atom.width = atom
            .frags
            .iter()
            .map(|frag| fonts.width(&frag.text, frag.style, size))
            .sum();
    }
}

fn space_width(fonts: &Fonts, atom: &Atom, size: f32) -> f32 {
    let style = atom
        .frags
        .last()
        .map_or(Style::default(), |frag| frag.style);
    fonts.width(" ", style, size)
}

/// Break the atoms into lines that leave the least gap over all of them. The first line has
/// `first` points less room than the rest.
fn break_lines(atoms: &[Atom], fonts: &Fonts, size: f32, width: f32, first: f32) -> Vec<Line> {
    let count = atoms.len();
    let mut best = vec![f32::INFINITY; count + 1];
    let mut from = vec![0_usize; count + 1];
    if let Some(first) = best.first_mut() {
        *first = 0.0;
    }
    for start in 0..count {
        if !best.get(start).is_some_and(|cost| cost.is_finite()) {
            continue;
        }
        let room = if start == 0 { width - first } else { width };
        let mut taken = 0.0;
        for end in start..count {
            let Some(atom) = atoms.get(end) else {
                break;
            };
            taken += atom.width
                + if end > start {
                    atoms
                        .get(end - 1)
                        .map_or(0.0, |before| space_width(fonts, before, size))
                } else {
                    0.0
                };
            let over = taken > room && end > start;
            if over {
                break;
            }
            let stops = atom.stop || end + 1 == count;
            let slack = (room - taken).max(0.0);
            // A last line costs nothing however short. Any other costs the square of its gap.
            let cost = if stops {
                0.0
            } else {
                (slack / room.max(1.0)).powi(2) * 100.0
            };
            let total = best.get(start).copied().unwrap_or(f32::INFINITY) + cost;
            if total < best.get(end + 1).copied().unwrap_or(f32::INFINITY) {
                if let Some(slot) = best.get_mut(end + 1) {
                    *slot = total;
                }
                if let Some(slot) = from.get_mut(end + 1) {
                    *slot = start;
                }
            }
            if atom.stop {
                break;
            }
        }
    }
    let mut lines = Vec::new();
    let mut end = count;
    while end > 0 {
        let start = from
            .get(end)
            .copied()
            .unwrap_or(0)
            .min(end.saturating_sub(1));
        let mut width_of = 0.0;
        for at in start..end {
            width_of += atoms.get(at).map_or(0.0, |atom| atom.width);
            if at > start {
                width_of += atoms
                    .get(at - 1)
                    .map_or(0.0, |before| space_width(fonts, before, size));
            }
        }
        let last = end == count || atoms.get(end - 1).is_some_and(|atom| atom.stop);
        lines.push(Line {
            from: start,
            to: end,
            width: width_of,
            last,
        });
        end = start;
    }
    lines.reverse();
    lines
}

/// A word too wide for a line is cut where it has to be, so nothing runs off the page.
fn cut_wide(atoms: Vec<Atom>, fonts: &Fonts, size: f32, width: f32) -> Vec<Atom> {
    let mut out = Vec::with_capacity(atoms.len());
    for atom in atoms {
        if atom.width <= width {
            out.push(atom);
            continue;
        }
        let mut open = Atom::default();
        let mut taken = 0.0;
        for frag in &atom.frags {
            for ch in frag.text.chars() {
                let each = fonts.width(&ch.to_string(), frag.style, size);
                if taken + each > width && !open.frags.is_empty() {
                    open.width = taken;
                    out.push(std::mem::take(&mut open));
                    taken = 0.0;
                }
                let same = open
                    .frags
                    .last()
                    .is_some_and(|last| last.style == frag.style && last.link == frag.link);
                if !same {
                    open.frags.push(Frag {
                        text: String::new(),
                        ..frag.clone()
                    });
                }
                if let Some(last) = open.frags.last_mut() {
                    last.text.push(ch);
                }
                taken += each;
            }
        }
        open.width = taken;
        open.stop = atom.stop;
        out.push(open);
    }
    out
}

impl Flow<'_> {
    /// Set a paragraph of runs, from `left` points in from the margin, `width` wide, the first
    /// line `indent` further in, and put its lines on the pages. Returns whether it made lines.
    fn paragraph(&mut self, list: &[Inline], look: &Look, para: Para) -> bool {
        let Para {
            width,
            indent,
            size,
            ..
        } = para;
        let mut gather = Gather::new();
        gather.runs(list, look);
        let (atoms, pictures) = gather.finish();
        let made = !atoms.is_empty();
        let mut atoms = atoms;
        measure_atoms(&mut atoms, self.fonts, size);
        let atoms = cut_wide(atoms, self.fonts, size, width - indent.max(0.0));
        let mut atoms = atoms;
        measure_atoms(&mut atoms, self.fonts, size);
        let lines = break_lines(&atoms, self.fonts, size, width, indent);
        self.put_lines(&atoms, &lines, para);
        for (src, alt) in pictures {
            self.picture(&src, &alt);
        }
        made
    }

    /// Put lines on the pages, keeping a paragraph from leaving one line alone at the foot or at
    /// the head of a page.
    fn put_lines(&mut self, atoms: &[Atom], lines: &[Line], para: Para) {
        let each = self.line_height(para.size);
        let total = lines.len();
        let mut at = 0;
        while at < total {
            let fits = (self.room() / each).floor().max(0.0);
            let fits = if fits.is_finite() { fits as usize } else { 0 };
            let left_over = total - at;
            let mut take = left_over.min(fits);
            // Not one line alone at the foot, and not one alone at the head of the next page.
            if take < left_over {
                if take == 1 && left_over > 1 {
                    take = 0;
                } else if left_over - take == 1 && take > 2 {
                    take -= 1;
                }
            }
            if take == 0 {
                if self.y > 0.0 {
                    self.new_page();
                    continue;
                }
                take = 1;
            }
            for (index, line) in lines.iter().enumerate().skip(at).take(take) {
                let pad = if index == 0 { para.indent } else { 0.0 };
                self.put_line(atoms, line, para, pad);
                self.y += each;
            }
            at += take;
            if at < total {
                self.new_page();
            }
        }
    }

    fn put_line(&mut self, atoms: &[Atom], line: &Line, para: Para, pad: f32) {
        let Para {
            left,
            width,
            size,
            justify,
            ..
        } = para;
        let run = atoms.get(line.from..line.to).unwrap_or(&[]);
        let spaces = run.len().saturating_sub(1);
        let slack = (width - pad - line.width).max(0.0);
        let extra = if justify && !line.last && spaces > 0 {
            slack / spaces as f32
        } else {
            0.0
        };
        let x0 = self.left() + left + pad;
        let y = self.baseline(self.y, size);
        let mut runs: Vec<Run> = Vec::new();
        let mut x = x0;
        let space = |atom: &Atom| space_width(self.fonts, atom, size);
        let mut decorate: Vec<Mark> = Vec::new();
        for (index, atom) in run.iter().enumerate() {
            for frag in &atom.frags {
                let wide = self.fonts.width(&frag.text, frag.style, size);
                if frag.mark {
                    decorate.push(Mark::Fill {
                        x,
                        y: y - size * 0.8,
                        w: wide,
                        h: size * 1.05,
                        color: [1.0, 0.95, 0.4],
                    });
                }
                if frag.strike {
                    decorate.push(Mark::Fill {
                        x,
                        y: y - size * 0.27,
                        w: wide,
                        h: (size * 0.06).max(0.4),
                        color: [0.0, 0.0, 0.0],
                    });
                }
                if let Some(href) = &frag.link {
                    decorate.push(Mark::Fill {
                        x,
                        y: y + size * 0.12,
                        w: wide,
                        h: (size * 0.05).max(0.4),
                        color: [0.0, 0.0, 0.0],
                    });
                    decorate.push(Mark::Link {
                        x,
                        y: y - size * 0.8,
                        w: wide,
                        h: size * 1.05,
                        href: href.clone(),
                    });
                }
                match runs.last_mut() {
                    Some(last) if last.style == frag.style => last.text.push_str(&frag.text),
                    _ => runs.push(Run {
                        style: frag.style,
                        text: frag.text.clone(),
                    }),
                }
                x += wide;
            }
            if index + 1 < run.len() {
                if let Some(last) = runs.last_mut() {
                    last.text.push(' ');
                }
                x += space(atom) + extra;
            }
        }
        for mark in decorate {
            self.put(mark);
        }
        self.put(Mark::Text {
            x: x0,
            y,
            size,
            runs,
            extra,
        });
    }
}

/// The rest of a book's blocks.
impl Flow<'_> {
    fn plain(&self, left: f32, width: f32, indent: f32) -> Para {
        Para {
            left,
            width,
            indent,
            size: self.set.size,
            justify: self.set.justify,
        }
    }

    fn blocks(&mut self, list: &[Block], left: f32, width: f32, look: &Look) {
        // The first paragraph after a heading, a rule, a quotation, or a list is not indented.
        let mut after_break = true;
        for block in list {
            match block {
                Block::Para(kids) => {
                    let em = self.set.size * self.set.indent;
                    let indent = if after_break { 0.0 } else { em };
                    let para = self.plain(left, width, indent);
                    let made = self.paragraph(kids, look, para);
                    after_break = !made;
                }
                Block::Heading(level, kids) => {
                    self.heading(*level, kids, left, width);
                    after_break = true;
                }
                Block::Quote(inner) => {
                    self.y += self.line_height(self.set.size) * 0.4;
                    let mut quoted = look.clone();
                    quoted.style.italic = !look.style.italic;
                    let em = self.set.size * 1.5;
                    self.blocks(inner, left + em, width - 2.0 * em, &quoted);
                    self.y += self.line_height(self.set.size) * 0.4;
                    after_break = true;
                }
                Block::Code(code) => {
                    self.code(code, left, width);
                    after_break = true;
                }
                Block::Rule => {
                    self.rule(left, width);
                    after_break = true;
                }
                Block::List {
                    ordered,
                    start,
                    items,
                } => {
                    self.list(*ordered, *start, items, left, width, look);
                    after_break = true;
                }
                Block::Table { head, rows, aligns } => {
                    self.table(head, rows, aligns, left, width);
                    after_break = true;
                }
            }
        }
    }

    fn heading(&mut self, level: u8, kids: &[Inline], left: f32, width: f32) {
        let scale = match level {
            0..=2 => 1.25,
            3 => 1.12,
            _ => 1.0,
        };
        let size = self.set.size * scale;
        let each = self.line_height(size);
        // A heading is never the last thing on a page: it needs room for itself and two lines.
        self.need(each * 1.6 + each + self.line_height(self.set.size) * 2.0);
        if self.y > 0.0 {
            self.y += each * 0.7;
        }
        let mut look = Look::default();
        if level <= 3 {
            look.style.bold = true;
        } else {
            look.style.italic = true;
        }
        let para = Para {
            left,
            width,
            indent: 0.0,
            size,
            justify: false,
        };
        self.paragraph(kids, &look, para);
        self.y += each * 0.35;
    }

    fn code(&mut self, code: &str, left: f32, width: f32) {
        let size = self.set.size * 0.82;
        let each = self.line_height(size);
        self.y += each * 0.4;
        let look = Look {
            style: Style {
                code: true,
                ..Style::default()
            },
            ..Look::default()
        };
        for line in code.split('\n') {
            // Each line of code stays as written, and is cut only if it cannot fit.
            let text = [Inline::Text(line.replace(' ', "\u{00A0}"))];
            let para = Para {
                left: left + self.set.size,
                width: width - self.set.size,
                indent: 0.0,
                size,
                justify: false,
            };
            if line.is_empty() {
                self.need(each);
                self.y += each;
            } else {
                self.paragraph(&text, &look, para);
            }
        }
        self.y += each * 0.4;
    }

    fn rule(&mut self, left: f32, width: f32) {
        let each = self.line_height(self.set.size);
        self.need(each * 3.0);
        self.y += each;
        let size = self.set.size;
        let words = "*   *   *";
        let wide = self.fonts.width(words, Style::default(), size);
        let x = self.left() + left + (width - wide) / 2.0;
        let y = self.baseline(self.y, size);
        self.put(Mark::Text {
            x,
            y,
            size,
            runs: vec![Run {
                style: Style::default(),
                text: words.to_owned(),
            }],
            extra: 0.0,
        });
        self.y += each * 2.0;
    }

    fn list(
        &mut self,
        ordered: bool,
        start: u32,
        items: &[ListItem],
        left: f32,
        width: f32,
        look: &Look,
    ) {
        let em = self.set.size;
        let hang = em * 1.6;
        self.y += self.line_height(em) * 0.3;
        for (at, item) in items.iter().enumerate() {
            let marker = match (item.check, ordered) {
                (Some(true), _) => "[x]".to_owned(),
                (Some(false), _) => "[ ]".to_owned(),
                (None, true) => format!("{}.", start as usize + at),
                (None, false) => "\u{2022}".to_owned(),
            };
            self.need(self.line_height(em) * 2.0);
            let x = self.left() + left;
            let y = self.baseline(self.y, em);
            self.put(Mark::Text {
                x,
                y,
                size: em,
                runs: vec![Run {
                    style: Style::default(),
                    text: marker,
                }],
                extra: 0.0,
            });
            self.item_blocks(&item.blocks, left + hang, width - hang, look);
        }
        self.y += self.line_height(em) * 0.3;
    }

    fn item_blocks(&mut self, blocks: &[Block], left: f32, width: f32, look: &Look) {
        for block in blocks {
            match block {
                Block::Para(kids) => {
                    let para = Para {
                        left,
                        width,
                        indent: 0.0,
                        size: self.set.size,
                        justify: false,
                    };
                    self.paragraph(kids, look, para);
                }
                other => self.blocks(std::slice::from_ref(other), left, width, look),
            }
        }
    }

    fn picture(&mut self, src: &str, alt: &str) {
        let name = src.rsplit('/').next().unwrap_or(src);
        let Some((px_w, px_h)) = (self.sizes)(name) else {
            // A picture that cannot be had is its description.
            let words = [Inline::Text(alt.to_owned())];
            let para = self.plain(0.0, self.measure(), 0.0);
            self.paragraph(&words, &Look::default(), para);
            return;
        };
        let natural_w = px_w as f32 * 0.75;
        let natural_h = px_h as f32 * 0.75;
        let most_h = self.setup.text_height() * 0.7;
        let scale = (self.measure() / natural_w)
            .min(most_h / natural_h)
            .min(1.0);
        let (w, h) = (natural_w * scale, natural_h * scale);
        self.need(h + self.line_height(self.set.size));
        let x = self.left() + (self.measure() - w) / 2.0;
        self.put(Mark::Picture {
            name: name.to_owned(),
            x,
            y: self.setup.top + self.y,
            w,
            h,
        });
        self.y += h + self.line_height(self.set.size) * 0.5;
    }

    fn table(
        &mut self,
        head: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        aligns: &[Align],
        left: f32,
        width: f32,
    ) {
        let columns = head.len().max(1);
        let pad = self.set.size * 0.5;
        let size = self.set.size * 0.92;
        // A column is as wide as its longest word needs, and shares what is left by how much
        // each has to say.
        let mut weight = vec![1.0_f32; columns];
        for row in std::iter::once(head).chain(rows.iter().map(Vec::as_slice)) {
            for (at, cell) in row.iter().enumerate() {
                let words = super::ast::plain(cell);
                let wide = self.fonts.width(&words, Style::default(), size);
                if let Some(slot) = weight.get_mut(at) {
                    *slot = slot.max(wide.min(width));
                }
            }
        }
        let total: f32 = weight.iter().sum::<f32>().max(1.0);
        let widths: Vec<f32> = weight.iter().map(|each| width * each / total).collect();
        let _ = aligns;
        self.y += self.line_height(size) * 0.4;
        let mut all: Vec<(&[Vec<Inline>], bool)> = vec![(head, true)];
        all.extend(rows.iter().map(|row| (row.as_slice(), false)));
        for (row, bold) in all {
            self.table_row(row, bold, &widths, left, pad, size);
        }
        self.y += self.line_height(size) * 0.6;
    }

    fn table_row(
        &mut self,
        row: &[Vec<Inline>],
        bold: bool,
        widths: &[f32],
        left: f32,
        pad: f32,
        size: f32,
    ) {
        let mut look = Look::default();
        look.style.bold = bold;
        // Lay each cell out on a trial page to know how tall the row is.
        let mut tallest = 1_usize;
        let mut cells: Vec<(Vec<Atom>, Vec<Line>)> = Vec::new();
        for (at, cell) in row.iter().enumerate() {
            let room = widths.get(at).copied().unwrap_or(0.0) - 2.0 * pad;
            let mut gather = Gather::new();
            gather.runs(cell, &look);
            let (mut atoms, _) = gather.finish();
            measure_atoms(&mut atoms, self.fonts, size);
            let mut atoms = cut_wide(atoms, self.fonts, size, room);
            measure_atoms(&mut atoms, self.fonts, size);
            let lines = break_lines(&atoms, self.fonts, size, room, 0.0);
            tallest = tallest.max(lines.len());
            cells.push((atoms, lines));
        }
        let height = tallest as f32 * self.line_height(size) + pad;
        self.need(height);
        let top = self.setup.top + self.y;
        let x0 = self.left() + left;
        let mut x = x0;
        for (at, (atoms, lines)) in cells.iter().enumerate() {
            let wide = widths.get(at).copied().unwrap_or(0.0);
            for (index, line) in lines.iter().enumerate() {
                let y = self.baseline(self.y + index as f32 * self.line_height(size), size);
                let held = Para {
                    left: x - self.left() + pad,
                    width: wide - 2.0 * pad,
                    indent: 0.0,
                    size,
                    justify: false,
                };
                let before = self.y;
                self.y += index as f32 * self.line_height(size);
                self.put_line(atoms, line, held, 0.0);
                self.y = before;
                let _ = y;
            }
            x += wide;
        }
        let total: f32 = widths.iter().sum();
        self.put(Mark::Fill {
            x: x0,
            y: top,
            w: total,
            h: 0.4,
            color: [0.55, 0.55, 0.55],
        });
        self.y += height;
        if bold {
            // The line under the heads of the columns is the heavier one.
            self.put(Mark::Fill {
                x: x0,
                y: self.setup.top + self.y,
                w: total,
                h: 0.8,
                color: [0.2, 0.2, 0.2],
            });
        }
    }
}

/// A book's pages, laid out. `sizes` gives the size in pixels of a picture by the name the notes
/// use, or none for one that cannot be had.
pub(crate) fn lay_out(
    book: &Book,
    setup: &Setup,
    set: &Typeset,
    fonts: &Fonts,
    sizes: &dyn Fn(&str) -> Option<(u32, u32)>,
) -> Vec<Page> {
    let mut flow = Flow {
        fonts,
        setup: *setup,
        set: *set,
        pages: Vec::new(),
        page: Page::default(),
        y: 0.0,
        chapter: String::new(),
        next_number: None,
        sizes,
    };
    if book.group {
        flow.front(book);
    }
    flow.next_number = Some(1);
    for chapter in &book.chapters {
        flow.recto();
        flow.opening(&chapter.title);
        flow.chapter.clone_from(&chapter.title);
        let measure = flow.measure();
        flow.blocks(&chapter.blocks, 0.0, measure, &Look::default());
    }
    flow.new_page();
    if flow.pages.last().is_some_and(|page| page.marks.is_empty()) && flow.pages.len() > 1 {
        flow.pages.pop();
    }
    let mut pages = flow.pages;
    furnish(&mut pages, book, setup, set, fonts);
    pages
}

impl Flow<'_> {
    /// The title page, and the blank page behind it.
    fn front(&mut self, book: &Book) {
        let size = self.set.size * 2.6;
        let wide = self.fonts.width(
            &book.title,
            Style {
                bold: true,
                ..Style::default()
            },
            size,
        );
        // A title wider than the page is set smaller.
        let size = if wide > self.measure() {
            size * self.measure() / wide
        } else {
            size
        };
        self.y = self.setup.text_height() * 0.3;
        let look = Look {
            style: Style {
                bold: true,
                ..Style::default()
            },
            ..Look::default()
        };
        let words = [Inline::Text(book.title.clone())];
        self.centered(&words, &look, size);
        if !book.author.is_empty() {
            self.y += self.line_height(self.set.size) * 2.0;
            let by = [Inline::Text(book.author.clone())];
            self.centered(&by, &Look::default(), self.set.size * 1.4);
        }
        self.new_page();
        // The back of the title page is empty.
        self.new_page();
    }

    /// One line of words, in the middle of the page.
    fn centered(&mut self, list: &[Inline], look: &Look, size: f32) {
        let mut gather = Gather::new();
        gather.runs(list, look);
        let (mut atoms, _) = gather.finish();
        measure_atoms(&mut atoms, self.fonts, size);
        let width = self.measure();
        let atoms = cut_wide(atoms, self.fonts, size, width);
        let mut atoms = atoms;
        measure_atoms(&mut atoms, self.fonts, size);
        for line in break_lines(&atoms, self.fonts, size, width, 0.0) {
            let pad = ((width - line.width) / 2.0).max(0.0);
            let para = Para {
                left: pad,
                width,
                indent: 0.0,
                size,
                justify: false,
            };
            self.put_line(&atoms, &line, para, 0.0);
            self.y += self.line_height(size);
        }
    }

    /// The top of a chapter: its name, a third of the way down.
    fn opening(&mut self, title: &str) {
        self.page.opens = Some(title.to_owned());
        self.y = self.setup.text_height() * 0.18;
        let size = self.set.size * 1.9;
        let look = Look {
            style: Style {
                bold: true,
                ..Style::default()
            },
            ..Look::default()
        };
        self.centered(&[Inline::Text(title.to_owned())], &look, size);
        self.y += self.line_height(self.set.size) * 2.5;
    }
}

/// The heads and the numbers, on the pages that have them.
fn furnish(pages: &mut [Page], book: &Book, setup: &Setup, set: &Typeset, fonts: &Fonts) {
    let size = set.size * 0.82;
    let style = Style {
        italic: true,
        ..Style::default()
    };
    for (index, page) in pages.iter_mut().enumerate() {
        let recto = index % 2 == 0;
        let left = if recto { setup.inside } else { setup.outside };
        let text_width = setup.text_width();
        let mut put = |words: &str, y: f32, style: Style| {
            let wide = fonts.width(words, style, size);
            let x = left + (text_width - wide) / 2.0;
            page.marks.push(Mark::Text {
                x,
                y,
                size,
                runs: vec![Run {
                    style,
                    text: words.to_owned(),
                }],
                extra: 0.0,
            });
        };
        if set.heads
            && let Some(head) = page.head.clone()
        {
            let words = if recto {
                head
            } else if book.author.is_empty() {
                book.title.clone()
            } else {
                book.author.clone()
            };
            put(&words, setup.top * 0.55, style);
        }
        if let Some(number) = page.number {
            put(
                &number.to_string(),
                setup.height - setup.bottom * 0.45,
                Style::default(),
            );
        }
    }
}
