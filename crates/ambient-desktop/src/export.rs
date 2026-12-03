//! Taking notes out of the window as files a person can keep: one Markdown file, or one page
//! that a browser prints, which is how a PDF is made.
//!
//! The page is made here, with no library and no network. Every word of the notes is escaped, a
//! link is only kept if it is a web address, a mail address, or a place in the page, and a
//! picture is only drawn if it is a file the export itself copied. A picture that lives on the
//! web is a link, so opening the page asks nobody for anything. The files that notes point at
//! are copied beside the export, because a note's link to `note-files/...` means nothing
//! anywhere else.
//!
//! What is written is readable text with no lock on it. The window says so.

mod ast;
pub(crate) mod book;
mod docx;
mod epub;
pub(crate) mod font;
pub(crate) mod layout;
mod pdf;
pub(crate) mod trim;
mod zipw;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// A note as it is exported: its title, and its words without the hidden lines.
pub(crate) struct Piece {
    pub title: String,
    pub body: String,
}

/// What to write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Markdown,
    /// A page, which a browser prints or saves as a PDF.
    Page,
    /// A book for an e-reader.
    Epub,
    /// A Word file.
    Docx,
    /// A book on pages, ready to print.
    Pdf,
}

impl Kind {
    /// Whether this is made as a book, from the blocks of the notes, and not as text.
    pub(crate) fn is_book(self) -> bool {
        matches!(self, Self::Epub | Self::Docx | Self::Pdf)
    }
}

/// What kind of picture a file is, by its ending, when it is one a book can hold.
fn image_kind(name: &str) -> Option<&'static str> {
    let ext = Path::new(name).extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("png") {
        Some("png")
    } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        Some("jpeg")
    } else if ext.eq_ignore_ascii_case("gif") {
        Some("gif")
    } else {
        None
    }
}

/// A name that is safe as a file name, and never empty.
fn file_stem(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else if (ch == ' ' || ch == '/') && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_owned();
    if out.is_empty() {
        "notes".to_owned()
    } else {
        out.chars().take(60).collect()
    }
}

/// The `note-files/...` names the text points at that are one plain file name, which is all a
/// note can point at.
fn media_names(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("](note-files/") {
        let after = rest.get(at.saturating_add(13)..).unwrap_or("");
        let end = after.find([')', ' ', '\n']).unwrap_or(after.len());
        let name = after.get(..end).unwrap_or("");
        let plain = !name.is_empty()
            && !name.contains(['/', '\\', ':'])
            && name != ".."
            && !name.starts_with('.');
        if plain && !found.iter().any(|have| have == name) {
            found.push(name.to_owned());
        }
        rest = after.get(end..).unwrap_or("");
    }
    found
}

/// Write `pieces` into `<root>/export/`, as one file named for `name`. A group has a title and a
/// chapter for each note. A single note is its own. Returns the file written.
///
/// # Errors
///
/// A short sentence a person can read, when the folder or the file could not be written.
pub(crate) fn write(
    root: &Path,
    name: &str,
    pieces: &[Piece],
    group: bool,
    kind: Kind,
) -> Result<PathBuf, String> {
    let dest = root.join("export");
    std::fs::create_dir_all(&dest).map_err(|_| "Could not make the export folder.".to_owned())?;
    let stem = file_stem(name);
    let files_dir = format!("{stem}-files");
    let mut wanted: Vec<String> = Vec::new();
    let mut pieces: Vec<Piece> = pieces
        .iter()
        .map(|piece| {
            for found in media_names(&piece.body) {
                if !wanted.contains(&found) {
                    wanted.push(found);
                }
            }
            Piece {
                title: piece.title.clone(),
                body: piece
                    .body
                    .replace("](note-files/", &format!("]({files_dir}/")),
            }
        })
        .collect();
    // Only a file that is really in the notebook is copied, and only into this export's folder.
    let mut copied = false;
    for file in &wanted {
        let from = root.join("note-files").join(file);
        if !from.is_file() {
            continue;
        }
        let to_dir = dest.join(&files_dir);
        std::fs::create_dir_all(&to_dir)
            .map_err(|_| "Could not make the export folder.".to_owned())?;
        std::fs::copy(&from, to_dir.join(file))
            .map_err(|_| "Could not copy a file into the export.".to_owned())?;
        copied = true;
    }
    if !copied {
        // Nothing was copied, so a link to a file that is not there is left as it was written.
        pieces = pieces
            .into_iter()
            .map(|piece| Piece {
                body: piece
                    .body
                    .replace(&format!("]({files_dir}/"), "](note-files/"),
                ..piece
            })
            .collect();
    }
    let (text, extension) = match kind {
        Kind::Markdown => (markdown_of(name, &pieces, group), "md"),
        Kind::Page => (page_of(name, &pieces, group), "html"),
        Kind::Epub | Kind::Docx | Kind::Pdf => {
            return Err("That is made as a book, not as text.".to_owned());
        }
    };
    let path = dest.join(format!("{stem}.{extension}"));
    std::fs::write(&path, text).map_err(|_| "Could not write the export.".to_owned())?;
    Ok(path)
}

/// The moment as `2026-12-03T10:00:00Z`, for what a book says about when it was made.
pub(crate) fn iso_stamp(unix_ms: u64) -> String {
    let secs = unix_ms / 1000;
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // The calendar day from the days since 1970, by the usual civil-from-days arithmetic.
    let shifted = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Write a book of `pieces` into `<root>/export/`, as an ePub or a Word file named for `name`.
/// The pictures the notes point at are read from the notebook and put inside it. Returns the file.
///
/// # Errors
///
/// A short sentence a person can read, when the folder or the file could not be written.
pub(crate) fn write_book(
    root: &Path,
    name: &str,
    pieces: &[Piece],
    group: bool,
    kind: Kind,
    options: &book::Options,
    now_ms: u64,
) -> Result<PathBuf, String> {
    let dest = root.join("export");
    std::fs::create_dir_all(&dest).map_err(|_| "Could not make the export folder.".to_owned())?;
    let made = book::book_of(name, pieces, group, &options.author);
    let media = |file: &str| -> Option<Vec<u8>> {
        let plain = !file.is_empty()
            && !file.contains(['/', '\\', ':'])
            && file != ".."
            && !file.starts_with('.');
        plain
            .then(|| std::fs::read(root.join("note-files").join(file)).ok())
            .flatten()
    };
    let stamp = iso_stamp(now_ms);
    let (bytes, extension) = match kind {
        Kind::Epub => (epub::epub_of(&made, &media, &stamp)?, "epub"),
        Kind::Docx => (
            docx::docx_of(&made, &options.setup(300), &media, &stamp)?,
            "docx",
        ),
        Kind::Pdf => (pdf_book(&made, options, &media, &stamp)?, "pdf"),
        Kind::Markdown | Kind::Page => {
            return Err("That is made as text, not as a book.".to_owned());
        }
    };
    let path = dest.join(format!("{}.{extension}", file_stem(name)));
    std::fs::write(&path, bytes).map_err(|_| "Could not write the export.".to_owned())?;
    Ok(path)
}

/// The layout defaults, for a book that is set at a size and with edges the person chose.
pub(crate) fn layout_defaults() -> layout::Typeset {
    layout::Typeset::default()
}

pub(crate) use layout::Typeset;

/// The size of page kept under a name.
pub(crate) fn trim_of(key: &str) -> &'static trim::Trim {
    trim::find(key)
}

/// The sizes a book can be printed at.
pub(crate) fn trims() -> &'static [trim::Trim] {
    trim::TRIMS
}

/// The size in pixels of a picture the notes point at, if it is one a book can hold.
pub(crate) fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// The pages a book is set on and what is on them. The room at the binding depends on how many
/// pages there are, which is known only once the book is laid out, so it is laid out to count and
/// again with the room that count wants.
pub(crate) fn set_pages(
    made: &book::Book,
    options: &book::Options,
    fonts: &font::Fonts,
    sizes: &dyn Fn(&str) -> Option<(u32, u32)>,
) -> (book::Setup, Vec<layout::Page>) {
    let mut setup = options.setup(200);
    let mut pages = layout::lay_out(made, &setup, &options.typeset, fonts, sizes);
    for _ in 0..2 {
        let wanted = options.setup(pages.len());
        if wanted == setup {
            break;
        }
        setup = wanted;
        pages = layout::lay_out(made, &setup, &options.typeset, fonts, sizes);
    }
    (setup, pages)
}

/// The book as a PDF: laid out on the pages it is set to, and written.
fn pdf_book(
    made: &book::Book,
    options: &book::Options,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
    stamp: &str,
) -> Result<Vec<u8>, String> {
    let fonts = font::Fonts::shipped().ok_or_else(|| "The fonts could not be read.".to_owned())?;
    let sizes = |name: &str| media(name).and_then(|bytes| picture_size(&bytes));
    let (setup, pages) = set_pages(made, options, &fonts, &sizes);
    Ok(pdf::pdf_of(
        made,
        &pages,
        &setup,
        &fonts,
        options.bleed,
        media,
        stamp,
    ))
}

/// One Markdown file: the group's name, then each note under its own title.
pub(crate) fn markdown_of(name: &str, pieces: &[Piece], group: bool) -> String {
    let mut out = String::new();
    if group {
        let _ = write!(out, "# {}\n\n", name.trim());
    }
    for piece in pieces {
        let level = if group { "##" } else { "#" };
        if !piece.title.trim().is_empty() {
            let _ = write!(out, "{level} {}\n\n", piece.title.trim());
        }
        out.push_str(piece.body.trim_end_matches('\n'));
        out.push_str("\n\n");
    }
    let mut out = out.trim_end_matches('\n').to_owned();
    out.push('\n');
    out
}

const STYLE: &str = "\
body{font-family:Georgia,'Times New Roman',serif;line-height:1.6;max-width:42rem;margin:2rem auto;padding:0 1rem;color:#1c1917}\
h1,h2,h3,h4,h5,h6{font-family:system-ui,-apple-system,'Segoe UI',sans-serif;line-height:1.25}\
nav ol{padding-left:1.2rem}\
pre{background:#f4f2ee;padding:.8rem;overflow:auto;border-radius:6px}\
code{background:#f4f2ee;padding:.1rem .3rem;border-radius:4px;font-size:.92em}\
pre code{background:none;padding:0}\
blockquote{border-left:3px solid #c9c3b8;margin-left:0;padding-left:1rem;color:#57534e}\
table{border-collapse:collapse}th,td{border:1px solid #c9c3b8;padding:.3rem .6rem}\
img{max-width:100%}hr{border:0;border-top:1px solid #c9c3b8}\
mark{background:#f6e7a6}\
.note-link{border-bottom:1px dotted #78716c}\
@media print{@page{margin:18mm}body{max-width:none;margin:0}nav{display:none}\
section.chapter{break-before:page}section.chapter:first-of-type{break-before:auto}\
a{color:inherit;text-decoration:none}pre{white-space:pre-wrap}}";

/// One page: a contents list and a chapter for each note when it is a group, and the note alone
/// when it is not. It is plain HTML with a little style, and a style for printing.
pub(crate) fn page_of(name: &str, pieces: &[Piece], group: bool) -> String {
    let title = escape(name.trim());
    let mut body = String::new();
    if group {
        let _ = writeln!(body, "<h1>{title}</h1>");
        if pieces.len() > 1 {
            body.push_str("<nav><ol>\n");
            for (at, piece) in pieces.iter().enumerate() {
                let _ = writeln!(
                    body,
                    "<li><a href=\"#c{}\">{}</a></li>",
                    at.saturating_add(1),
                    escape(heading_of(piece))
                );
            }
            body.push_str("</ol></nav>\n");
        }
        for (at, piece) in pieces.iter().enumerate() {
            let _ = writeln!(
                body,
                "<section class=\"chapter\" id=\"c{}\">\n<h2>{}</h2>",
                at.saturating_add(1),
                escape(heading_of(piece))
            );
            body.push_str(&html_of(&piece.body, 2));
            body.push_str("</section>\n");
        }
    } else {
        for piece in pieces {
            let _ = writeln!(body, "<article>\n<h1>{}</h1>", escape(heading_of(piece)));
            body.push_str(&html_of(&piece.body, 0));
            body.push_str("</article>\n");
        }
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta name=\"referrer\" content=\"no-referrer\">\n<title>{title}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n{body}</body>\n</html>\n"
    )
}

fn heading_of(piece: &Piece) -> &str {
    if piece.title.trim().is_empty() {
        "Untitled"
    } else {
        piece.title.trim()
    }
}

/// `text` with the marks that mean something in a page made into plain letters.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// A link as it may be in the page: a web address, a mail address, a place in the page, or a
/// file beside it. Anything with another kind of scheme, such as `javascript:`, is not.
fn safe_link(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    let schemed = lower
        .split(['/', '?', '#'])
        .next()
        .is_some_and(|first| first.contains(':'));
    let ok = if schemed {
        lower.starts_with("https://")
            || lower.starts_with("http://")
            || lower.starts_with("mailto:")
    } else {
        // A place in the page, or a file beside it. Not a way out of the export's folder.
        !lower.starts_with('/') && !lower.split('/').any(|part| part == "..")
    };
    ok.then(|| escape(url))
}

/// A picture as it may be drawn: a file the export copied, and not an address on the web.
fn local_picture(url: &str) -> Option<String> {
    let url = url.trim();
    let plain = !url.is_empty()
        && !url.contains(':')
        && !url.starts_with('/')
        && !url.contains("..")
        && !url.chars().any(|ch| ch.is_control() || ch.is_whitespace());
    plain.then(|| escape(url))
}

/// The whole text as HTML. `shift` pushes every heading down that many levels, so a note's own
/// `#` is below the chapter it is in.
pub(crate) fn html_of(text: &str, shift: usize) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    blocks(&lines, shift)
}

fn indent_of(line: &str) -> usize {
    line.chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .map(|ch| if ch == '\t' { 4 } else { 1 })
        .sum()
}

fn fence_of(line: &str) -> Option<(char, usize, &str)> {
    if indent_of(line) > 3 {
        return None;
    }
    let trimmed = line.trim_start();
    let first = trimmed
        .chars()
        .next()
        .filter(|ch| *ch == '`' || *ch == '~')?;
    let run = trimmed.chars().take_while(|ch| *ch == first).count();
    if run < 3 {
        return None;
    }
    let info = trimmed.get(run..).unwrap_or("").trim();
    if first == '`' && info.contains('`') {
        return None;
    }
    Some((first, run, info))
}

fn heading_line(line: &str) -> Option<(usize, &str)> {
    if indent_of(line) > 3 {
        return None;
    }
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = trimmed.get(hashes..).unwrap_or("");
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let rest = rest.trim();
    // A closing run of `#` is not part of the words.
    let stripped = rest.trim_end_matches('#');
    let words = if stripped.len() < rest.len() && (stripped.is_empty() || stripped.ends_with(' ')) {
        stripped.trim()
    } else {
        rest
    };
    Some((hashes, words))
}

fn is_rule(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(first) = trimmed.chars().find(|ch| !ch.is_whitespace()) else {
        return false;
    };
    matches!(first, '-' | '*' | '_')
        && trimmed.chars().filter(|ch| *ch == first).count() >= 3
        && trimmed.chars().all(|ch| ch == first || ch.is_whitespace())
}

/// A list marker at the start of a line, with how far in the words begin, and whether it counts
/// up: `-`, `*`, `+`, `1.`, `1)`.
fn list_marker(line: &str) -> Option<(usize, usize, Option<u32>)> {
    let indent = indent_of(line);
    let rest = line.trim_start();
    let first = rest.chars().next()?;
    if matches!(first, '-' | '*' | '+') {
        let after = rest.get(1..)?;
        if after.is_empty() || after.starts_with([' ', '\t']) {
            // `---` and `***` are rules, and not items.
            if is_rule(line) {
                return None;
            }
            return Some((indent, indent.saturating_add(2), None));
        }
        return None;
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if (1..=9).contains(&digits) {
        let mark = rest.get(digits..)?;
        if (mark.starts_with('.') || mark.starts_with(')'))
            && (mark.len() == 1 || mark.get(1..)?.starts_with([' ', '\t']))
        {
            let number: u32 = rest.get(..digits)?.parse().ok()?;
            return Some((
                indent,
                indent.saturating_add(digits).saturating_add(2),
                Some(number),
            ));
        }
    }
    None
}

fn starts_block(line: &str) -> bool {
    fence_of(line).is_some()
        || heading_line(line).is_some()
        || is_rule(line)
        || line.trim_start().starts_with('>')
        || list_marker(line).is_some()
}

fn is_table_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.matches('|').count() >= 2
}

fn is_table_rule(line: &str) -> bool {
    is_table_row(line)
        && line
            .chars()
            .all(|ch| matches!(ch, '|' | '-' | ':' | ' ' | '\t'))
        && line.contains('-')
}

/// The cells of a table row, without the bars at the ends. `\|` stays in its cell.
fn cells_of(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            cell.push('|');
            chars.next();
        } else if ch == '|' {
            cells.push(cell.trim().to_owned());
            cell = String::new();
        } else {
            cell.push(ch);
        }
    }
    cells.push(cell.trim().to_owned());
    cells
}

fn table_html(lines: &[&str]) -> String {
    let head = lines.first().map(|line| cells_of(line)).unwrap_or_default();
    let aligns: Vec<&str> = lines
        .get(1)
        .map(|line| cells_of(line))
        .unwrap_or_default()
        .iter()
        .map(|cell| {
            let left = cell.starts_with(':');
            let right = cell.ends_with(':');
            match (left, right) {
                (true, true) => "center",
                (false, true) => "right",
                (true, false) => "left",
                _ => "",
            }
        })
        .collect();
    let cell = |tag: &str, at: usize, text: &str| {
        let align = aligns.get(at).copied().unwrap_or("");
        let style = if align.is_empty() {
            String::new()
        } else {
            format!(" style=\"text-align:{align}\"")
        };
        format!("<{tag}{style}>{}</{tag}>", inline(text))
    };
    let mut out = String::from("<table>\n<thead><tr>");
    for (at, text) in head.iter().enumerate() {
        out.push_str(&cell("th", at, text));
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for line in lines.iter().skip(2) {
        out.push_str("<tr>");
        for (at, text) in cells_of(line).iter().enumerate() {
            out.push_str(&cell("td", at, text));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n");
    out
}

fn dedent(line: &str, by: usize) -> &str {
    let mut taken = 0;
    for (at, ch) in line.char_indices() {
        if taken >= by || !(ch == ' ' || ch == '\t') {
            return line.get(at..).unwrap_or("");
        }
        taken += if ch == '\t' { 4 } else { 1 };
    }
    ""
}

/// The block that starts at `from`: its HTML, and the line after it.
/// The last line of the list that starts at `from`, whose items are at `base` deep.
fn list_end(lines: &[&str], from: usize, base: usize, ordered: bool) -> usize {
    let mut end = from;
    let mut at = from;
    while let Some(line) = lines.get(at) {
        if line.trim().is_empty() {
            // A blank line stays in the list if what follows is more of it.
            let next = lines
                .iter()
                .skip(at + 1)
                .find(|next| !next.trim().is_empty());
            let more = next.is_some_and(|next| {
                indent_of(next) > base
                    || list_marker(next).is_some_and(|(indent, _, number)| {
                        indent == base && number.is_some() == ordered
                    })
            });
            if !more {
                break;
            }
            at += 1;
            continue;
        }
        let belongs = match list_marker(line) {
            Some((indent, _, number)) if indent == base => number.is_some() == ordered,
            _ => indent_of(line) > base,
        };
        if !belongs {
            break;
        }
        end = at;
        at += 1;
    }
    end
}

/// One item, from its marker line to `stop`: its checkbox if it is a task, its words, and
/// anything nested in it.
fn item_html(lines: &[&str], at: usize, stop: usize, width: usize, shift: usize) -> String {
    let line = lines.get(at).copied().unwrap_or("");
    let first_line = line.trim_start();
    let words = first_line
        .get(width.saturating_sub(indent_of(line)).min(first_line.len())..)
        .unwrap_or("")
        .trim_start();
    let (check, words) = if let Some(rest) = words
        .strip_prefix("[ ] ")
        .or_else(|| words.strip_prefix("[ ]").filter(|r| r.is_empty()))
    {
        (Some(false), rest)
    } else if let Some(rest) = words
        .strip_prefix("[x] ")
        .or_else(|| words.strip_prefix("[X] "))
    {
        (Some(true), rest)
    } else {
        (None, words)
    };
    let mut inner: Vec<String> = vec![words.to_owned()];
    for next in lines.iter().take(stop).skip(at + 1) {
        inner.push(dedent(next, width).to_owned());
    }
    let refs: Vec<&str> = inner.iter().map(String::as_str).collect();
    let mut out = String::from("<li>");
    if let Some(done) = check {
        let _ = write!(
            out,
            "<input type=\"checkbox\" disabled{}> ",
            if done { " checked" } else { "" }
        );
    }
    // The first paragraph of the item is not wrapped in one of its own.
    let inside = blocks(&refs, shift);
    if let Some(rest) = inside.strip_prefix("<p>")
        && let Some((first, after)) = rest.split_once("</p>\n")
    {
        out.push_str(first);
        if !after.is_empty() {
            out.push('\n');
            out.push_str(after);
        }
    } else {
        out.push('\n');
        out.push_str(&inside);
    }
    out.push_str("</li>\n");
    out
}

/// The list that starts at `from`: its HTML, and the line after it.
fn list_block(lines: &[&str], from: usize, shift: usize) -> (String, usize) {
    let Some((base, _, start)) = lines.get(from).and_then(|line| list_marker(line)) else {
        return (String::new(), from.saturating_add(1));
    };
    let ordered = start.is_some();
    let end = list_end(lines, from, base, ordered);
    let tag = if ordered { "ol" } else { "ul" };
    let mut out = match start {
        Some(number) if number != 1 => format!("<ol start=\"{number}\">\n"),
        _ => format!("<{tag}>\n"),
    };
    let mut at = from;
    while at <= end {
        let Some((_, width, _)) = lines.get(at).and_then(|line| list_marker(line)) else {
            at += 1;
            continue;
        };
        // The item runs to the next marker at the same depth.
        let mut stop = at.saturating_add(1);
        let starts_item =
            |line: &&str| list_marker(line).is_some_and(|(indent, _, _)| indent == base);
        while stop <= end && !lines.get(stop).is_some_and(starts_item) {
            stop += 1;
        }
        out.push_str(&item_html(lines, at, stop, width, shift));
        at = stop;
    }
    let _ = writeln!(out, "</{tag}>");
    (out, end.saturating_add(1))
}

fn blocks(lines: &[&str], shift: usize) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some(line) = lines.get(at).copied() {
        if line.trim().is_empty() {
            at += 1;
            continue;
        }
        if let Some((mark, run, info)) = fence_of(line) {
            let language: String = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '+' | '#' | '_'))
                .collect();
            let mut code = String::new();
            at += 1;
            while let Some(next) = lines.get(at).copied() {
                let closes = fence_of(next)
                    .is_some_and(|(m, r, rest)| m == mark && r >= run && rest.is_empty());
                at += 1;
                if closes {
                    break;
                }
                code.push_str(next);
                code.push('\n');
            }
            if language.is_empty() {
                let _ = writeln!(out, "<pre><code>{}</code></pre>", escape(&code));
            } else {
                let _ = writeln!(
                    out,
                    "<pre><code class=\"language-{language}\">{}</code></pre>",
                    escape(&code)
                );
            }
            continue;
        }
        if let Some((level, words)) = heading_line(line) {
            let level = level.saturating_add(shift).min(6);
            let _ = writeln!(out, "<h{level}>{}</h{level}>", inline(words));
            at += 1;
            continue;
        }
        if is_rule(line) {
            out.push_str("<hr>\n");
            at += 1;
            continue;
        }
        if line.trim_start().starts_with('>') {
            let mut inner: Vec<String> = Vec::new();
            while let Some(next) = lines.get(at).copied() {
                let trimmed = next.trim_start();
                let Some(rest) = trimmed.strip_prefix('>') else {
                    break;
                };
                inner.push(rest.strip_prefix(' ').unwrap_or(rest).to_owned());
                at += 1;
            }
            let refs: Vec<&str> = inner.iter().map(String::as_str).collect();
            let _ = write!(out, "<blockquote>\n{}</blockquote>\n", blocks(&refs, shift));
            continue;
        }
        if is_table_row(line) && lines.get(at + 1).is_some_and(|next| is_table_rule(next)) {
            let mut end = at.saturating_add(2);
            while lines.get(end).is_some_and(|next| is_table_row(next)) {
                end += 1;
            }
            out.push_str(&table_html(lines.get(at..end).unwrap_or(&[])));
            at = end;
            continue;
        }
        if list_marker(line).is_some() {
            let (html, next) = list_block(lines, at, shift);
            out.push_str(&html);
            at = next;
            continue;
        }
        // A paragraph runs to a blank line, or to a line that starts something else.
        let mut words = String::new();
        while let Some(next) = lines.get(at).copied() {
            if next.trim().is_empty() || (at > 0 && !words.is_empty() && starts_block(next)) {
                break;
            }
            let hard = next.ends_with("  ") || next.ends_with('\\');
            let text = next.trim().trim_end_matches('\\');
            if !words.is_empty() && !words.ends_with('\u{1}') {
                words.push(' ');
            }
            words.push_str(text);
            if hard {
                words.push('\u{1}');
            }
            at += 1;
        }
        let shown = inline(&words);
        let _ = writeln!(out, "<p>{}</p>", shown.replace('\u{1}', "<br>"));
    }
    out
}

/// A run of `mark` characters at `at`.
fn run_at(chars: &[char], at: usize, mark: char) -> usize {
    chars.iter().skip(at).take_while(|ch| **ch == mark).count()
}

fn ch(chars: &[char], at: usize) -> char {
    chars.get(at).copied().unwrap_or('\0')
}

/// Where the `(` after a `]` at `close` ends: the address and the index of the `)`.
fn link_target(chars: &[char], close: usize) -> Option<(String, usize)> {
    if ch(chars, close.saturating_add(1)) != '(' {
        return None;
    }
    let mut depth = 1_usize;
    let mut at = close.saturating_add(2);
    let mut url = String::new();
    while let Some(next) = chars.get(at).copied() {
        match next {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    // `url "title"` keeps only the url.
                    let url = url.trim();
                    let url = url.split_once(" \"").map_or(url, |(first, _)| first);
                    return Some((url.to_owned(), at));
                }
            }
            '\n' => return None,
            _ => {}
        }
        url.push(next);
        at += 1;
    }
    None
}

/// The `]` that closes the `[` at `open`, counting the brackets inside.
fn close_bracket(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    let mut at = open;
    while let Some(next) = chars.get(at).copied() {
        match next {
            '\\' => at += 1,
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

fn collect(chars: &[char], from: usize, to: usize) -> String {
    chars
        .iter()
        .skip(from)
        .take(to.saturating_sub(from))
        .collect()
}

/// The closing `mark` run of exactly `want` characters after `from`, with something in between.
fn closing(chars: &[char], from: usize, mark: char, want: usize) -> Option<usize> {
    let mut at = from;
    while at < chars.len() {
        match ch(chars, at) {
            '\\' => at += 2,
            '`' => {
                // A code span hides the marks in it.
                let run = run_at(chars, at, '`');
                let mut look = at.saturating_add(run);
                let mut found = None;
                while look < chars.len() {
                    if ch(chars, look) == '`' && run_at(chars, look, '`') == run {
                        found = Some(look.saturating_add(run));
                        break;
                    }
                    look += 1;
                }
                at = found.unwrap_or(at.saturating_add(run));
            }
            c if c == mark => {
                let run = run_at(chars, at, mark);
                if run == want && at > from && !ch(chars, at - 1).is_whitespace() {
                    return Some(at);
                }
                at = at.saturating_add(run.max(1));
            }
            _ => at += 1,
        }
    }
    None
}

/// A code span at `at`: written into `out`, and the place after it.
fn code_span(chars: &[char], at: usize, out: &mut String) -> Option<usize> {
    let run = run_at(chars, at, '`');
    let mut look = at.saturating_add(run);
    while look < chars.len() {
        if ch(chars, look) == '`' && run_at(chars, look, '`') == run {
            let code = collect(chars, at + run, look);
            let code = code
                .strip_prefix(' ')
                .and_then(|c| c.strip_suffix(' '))
                .unwrap_or(&code);
            let _ = write!(out, "<code>{}</code>", escape(code));
            return Some(look.saturating_add(run));
        }
        look += run_at(chars, look, '`').max(1);
    }
    None
}

/// A picture at `at`: drawn if it is a copied file, a link if it is on the web, words otherwise.
fn picture(chars: &[char], at: usize, out: &mut String) -> Option<usize> {
    let close = close_bracket(chars, at + 1)?;
    let (url, end) = link_target(chars, close)?;
    let alt = collect(chars, at + 2, close);
    if let Some(src) = local_picture(&url) {
        let _ = write!(out, "<img src=\"{src}\" alt=\"{}\">", escape(&alt));
    } else if let Some(href) = safe_link(&url) {
        // A picture on the web is a link, so the page asks no one for it.
        let label = if alt.is_empty() { "image" } else { &alt };
        let _ = write!(out, "<a href=\"{href}\">{}</a>", escape(label));
    } else {
        out.push_str(&escape(&alt));
    }
    Some(end.saturating_add(1))
}

/// A note link, `[[id|Title]]` or `[[Title]]`, shown as its title.
fn note_link(chars: &[char], at: usize, out: &mut String) -> Option<usize> {
    let mut look = at.saturating_add(2);
    while look < chars.len() {
        if ch(chars, look) == ']' && ch(chars, look + 1) == ']' {
            let inner = collect(chars, at + 2, look);
            let shown = inner
                .rsplit_once('|')
                .map_or(inner.as_str(), |(_, title)| title);
            let _ = write!(out, "<span class=\"note-link\">{}</span>", escape(shown));
            return Some(look.saturating_add(2));
        }
        look += 1;
    }
    None
}

/// A link, `[words](address)`. An address that is not safe leaves the words.
fn link(chars: &[char], at: usize, out: &mut String) -> Option<usize> {
    let close = close_bracket(chars, at)?;
    let (url, end) = link_target(chars, close)?;
    let label = collect(chars, at + 1, close);
    if let Some(href) = safe_link(&url) {
        let _ = write!(out, "<a href=\"{href}\">{}</a>", inline(&label));
    } else {
        out.push_str(&inline(&label));
    }
    Some(end.saturating_add(1))
}

/// An address in angle brackets, `<https://a.org>`.
fn autolink(chars: &[char], at: usize, out: &mut String) -> Option<usize> {
    let mut look = at + 1;
    while let Some(next) = chars.get(look).copied() {
        if next == '>' {
            let address = collect(chars, at + 1, look);
            let lower = address.to_ascii_lowercase();
            let known = lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("mailto:");
            let href = safe_link(&address).filter(|_| known)?;
            let _ = write!(out, "<a href=\"{href}\">{href}</a>");
            return Some(look + 1);
        }
        if next.is_whitespace() || next == '<' {
            return None;
        }
        look += 1;
    }
    None
}

/// Emphasis, strong, strike, or a highlight at `at`, with what is inside it.
fn marked(chars: &[char], at: usize, here: char, out: &mut String) -> usize {
    let run = run_at(chars, at, here);
    let prev = if at == 0 { ' ' } else { ch(chars, at - 1) };
    let word_edge = here != '_' || !prev.is_alphanumeric();
    let (tag, want) = match (here, run) {
        ('*' | '_', 2..) => ("strong", 2),
        ('*' | '_', 1) => ("em", 1),
        ('~', 2..) => ("del", 2),
        ('=', 2..) => ("mark", 2),
        _ => ("", 0),
    };
    let opens = want > 0
        && word_edge
        && !ch(chars, at + want).is_whitespace()
        && ch(chars, at + want) != '\0';
    let end = if opens {
        closing(chars, at + want, here, want)
            .filter(|end| here != '_' || !ch(chars, end + want).is_alphanumeric())
    } else {
        None
    };
    if let Some(end) = end {
        let _ = write!(
            out,
            "<{tag}>{}</{tag}>",
            inline(&collect(chars, at + want, end))
        );
        return end.saturating_add(want);
    }
    out.push_str(&escape(&here.to_string().repeat(run)));
    at.saturating_add(run)
}

/// The words of one paragraph or cell as HTML.
fn inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < chars.len() {
        let here = ch(&chars, at);
        let next = ch(&chars, at + 1);
        let done = match here {
            '\\' if next.is_ascii_punctuation() => {
                out.push_str(&escape(&next.to_string()));
                Some(at + 2)
            }
            '`' => code_span(&chars, at, &mut out).or_else(|| {
                let run = run_at(&chars, at, '`');
                out.push_str(&"`".repeat(run));
                Some(at + run)
            }),
            '!' if next == '[' => picture(&chars, at, &mut out),
            '[' if next == '[' => note_link(&chars, at, &mut out),
            '[' => link(&chars, at, &mut out),
            '<' => autolink(&chars, at, &mut out),
            '*' | '_' | '~' | '=' => Some(marked(&chars, at, here, &mut out)),
            _ => None,
        };
        at = if let Some(after) = done {
            after
        } else {
            out.push_str(&escape(&here.to_string()));
            at + 1
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        Kind, Piece, book, font, html_of, inline, layout, markdown_of, page_of, safe_link, trim,
        write,
    };

    fn piece(title: &str, body: &str) -> Piece {
        Piece {
            title: title.to_owned(),
            body: body.to_owned(),
        }
    }

    fn contains(bytes: &[u8], needle: &str) -> bool {
        bytes
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("note-files")).expect("dir");
        dir
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            8,
            4,
            image::Rgb([200, 30, 30]),
        ))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("png");
        bytes
    }

    const BOOK_TEXT: &str = "Some **bold** words & a [link](https://a.org/x?y=1&z=2).\n\n- one\n- two\n\n3. third\n4. fourth\n\n![the lantern](note-files/lantern.png)\n\n| a | b |\n| - | - |\n| 1 | 2 |\n";

    #[test]
    fn an_epub_is_a_zip_of_pages_with_a_contents_and_the_pictures_inside() {
        let dir = scratch("epub");
        std::fs::write(dir.join("note-files/lantern.png"), png()).expect("picture");
        let pieces = [
            piece("Chapter <One>", BOOK_TEXT),
            piece("Chapter Two", "later"),
        ];
        let options = crate::export::book::Options {
            author: "A. Writer".to_owned(),
            ..Default::default()
        };
        let path = super::write_book(
            &dir,
            "My Book",
            &pieces,
            true,
            Kind::Epub,
            &options,
            1_796_292_000_000,
        )
        .expect("epub");
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("epub"));
        let bytes = std::fs::read(&path).expect("read");
        // The first thing in it is the plain name of what it is, as a reader looks for it.
        assert_eq!(&bytes[..4], &[0x50, 0x4B, 0x03, 0x04]);
        assert_eq!(&bytes[30..38], b"mimetype");
        assert_eq!(&bytes[38..58], b"application/epub+zip");
        for want in [
            "META-INF/container.xml",
            "OEBPS/content.opf",
            "OEBPS/nav.xhtml",
            "OEBPS/c2.xhtml",
            "OEBPS/images/001-lantern.png",
            "<dc:creator>A. Writer</dc:creator>",
            "<dc:title>My Book</dc:title>",
            "Chapter &lt;One&gt;",
            "<strong>bold</strong>",
            "href=\"https://a.org/x?y=1&amp;z=2\"",
            "<ol start=\"3\">",
            "2026-12-03T",
        ] {
            assert!(contains(&bytes, want), "no {want}");
        }
        // Nothing of the page that reaches out, and no script.
        assert!(!contains(&bytes, "<script"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_word_file_has_styles_numbered_lists_links_a_picture_and_the_page_it_is_set_on() {
        let dir = scratch("docx");
        std::fs::write(dir.join("note-files/lantern.png"), png()).expect("picture");
        let pieces = [piece("One", BOOK_TEXT)];
        let path = super::write_book(
            &dir,
            "My Book",
            &pieces,
            true,
            Kind::Docx,
            &crate::export::book::Options::default(),
            0,
        )
        .expect("docx");
        let bytes = std::fs::read(&path).expect("read");
        for want in [
            "[Content_Types].xml",
            "word/document.xml",
            "word/styles.xml",
            "word/numbering.xml",
            "word/media/image1.png",
            "<w:pgSz w:w=\"12240\" w:h=\"15840\"/>",
            "<w:pStyle w:val=\"Heading1\"/>",
            "<w:b/>",
            "<w:hyperlink r:id=\"rLink1\">",
            "Target=\"https://a.org/x?y=1&amp;z=2\"",
            "<w:startOverride w:val=\"3\"/>",
            "<w:tbl>",
            "PAGE",
        ] {
            assert!(contains(&bytes, want), "no {want}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn novel(chapters: usize, paragraphs: usize) -> Vec<Piece> {
        let para = "The lantern had stood in the tower for as long as anyone in the valley could \
            remember, and nobody had ever thought to ask who lit it, or why it burned a colour that \
            no honest flame should. Maya, who was twelve and curious in the way that gets children \
            into trouble, decided that she would.";
        (1..=chapters)
            .map(|n| Piece {
                title: format!("Chapter {n}"),
                body: vec![para; paragraphs].join("\n\n"),
            })
            .collect()
    }

    fn pages_of(size_key: &str, pieces: &[Piece]) -> Vec<layout::Page> {
        let fonts = font::Fonts::shipped().expect("fonts");
        let made = book::book_of("The Lantern", pieces, true, "A. Writer");
        let setup = trim::setup_for(trim::find(size_key), 200);
        layout::lay_out(&made, &setup, &layout::Typeset::default(), &fonts, &|_| {
            None
        })
    }

    #[test]
    fn a_pdf_carries_its_fonts_its_pages_its_chapters_and_the_size_it_is_printed_at() {
        let dir = scratch("pdf");
        std::fs::write(dir.join("note-files/lantern.png"), png()).expect("picture");
        let mut pieces = novel(2, 30);
        if let Some(first) = pieces.first_mut() {
            first.body.push_str(
                "\n\n![the lantern](note-files/lantern.png)\n\n[a link](https://a.org/x)",
            );
        }
        let options = crate::export::book::Options {
            author: "A. Writer".to_owned(),
            trim: trim::find("trade"),
            ..Default::default()
        };
        let path = super::write_book(
            &dir,
            "The Lantern",
            &pieces,
            true,
            Kind::Pdf,
            &options,
            1_796_292_000_000,
        )
        .expect("pdf");
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("pdf"));
        let bytes = std::fs::read(&path).expect("read");
        assert_eq!(&bytes[..8], b"%PDF-1.7");
        assert!(bytes.ends_with(b"%%EOF\n"));
        for want in [
            "/Type /Catalog",
            "/FontFile2",
            "/BaseFont /CrimsonPro-Regular",
            "/BaseFont /CrimsonPro-BoldItalic",
            "/Subtype /CIDFontType2",
            "/ToUnicode",
            // 5.5 by 8.5 inches, in points.
            "/MediaBox [0 0 396 612]",
            "/Subtype /Link",
            "/URI (https://a.org/x)",
            "/Subtype /Image",
            "/Type /Outlines",
        ] {
            assert!(contains(&bytes, want), "no {want}");
        }
        // With a bleed the page is larger than the trim and says where the trim is.
        let bleeding = crate::export::book::Options {
            bleed: 9.0,
            ..options
        };
        let path =
            super::write_book(&dir, "Bleed", &pieces, true, Kind::Pdf, &bleeding, 0).expect("pdf");
        let bytes = std::fs::read(&path).expect("read");
        assert!(contains(&bytes, "/MediaBox [0 0 414 630]"));
        assert!(contains(&bytes, "/TrimBox [9 9 405 621]"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_book_starts_each_chapter_on_a_right_hand_page_and_numbers_only_from_the_first() {
        let pages = pages_of("trade", &novel(3, 12));
        // The title page and its back carry no number. The first chapter is page one.
        assert_eq!(pages[0].number, None);
        assert_eq!(pages[1].number, None);
        assert_eq!(pages[2].opens.as_deref(), Some("Chapter 1"));
        assert_eq!(pages[2].number, Some(1));
        // A chapter opens on a page that is the right hand one of a spread: physical page numbers
        // one, three, five from the front.
        for (at, page) in pages.iter().enumerate() {
            if page.opens.is_some() && pages[0].number.is_none() && at > 0 {
                assert_eq!(at % 2, 0, "{:?} is on a left hand page", page.opens);
            }
            // The head is not on the page that opens a chapter.
            if page.opens.is_some() {
                assert!(page.head.is_none());
            }
        }
        // Numbers count up with no gap.
        let numbers: Vec<u32> = pages.iter().filter_map(|page| page.number).collect();
        assert!(
            numbers.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{numbers:?}"
        );
        // No text runs off the edge of its page.
        let fonts = font::Fonts::shipped().expect("fonts");
        let setup = trim::setup_for(trim::find("trade"), 200);
        for page in &pages {
            for mark in &page.marks {
                for word in layout::words_of(mark, &fonts) {
                    assert!(word.x >= 0.0 && word.x < setup.width, "{}", word.text);
                }
            }
        }
    }

    #[test]
    fn a_smaller_page_takes_more_pages_and_no_paragraph_leaves_one_line_alone() {
        let pieces = novel(2, 40);
        let mass = pages_of("mass-market", &pieces).len();
        let trade = pages_of("trade", &pieces).len();
        let large = pages_of("trade-large", &pieces).len();
        assert!(mass > trade && trade > large, "{mass} {trade} {large}");
        // The last line of a page is not the first line of a paragraph with more lines to come,
        // and a page does not begin with the last line of one.
        let fonts = font::Fonts::shipped().expect("fonts");
        let pages = pages_of("trade", &pieces);
        for page in pages.iter().skip(2) {
            let lines: Vec<&layout::Mark> = page
                .marks
                .iter()
                .filter(|mark| matches!(mark, layout::Mark::Text { size, y, .. } if *size > 9.0 && *y < 600.0 && *y > 40.0))
                .collect();
            assert!(!lines.is_empty() || page.number.is_none());
            for mark in &lines {
                assert!(!layout::words_of(mark, &fonts).is_empty());
            }
        }
    }

    #[test]
    fn a_moment_is_written_as_the_iso_date_a_book_carries() {
        assert_eq!(super::iso_stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::iso_stamp(951_782_400_000), "2000-02-29T00:00:00Z");
        assert_eq!(super::iso_stamp(1_796_292_000_000), "2026-12-03T10:00:00Z");
    }

    #[test]
    fn everything_in_a_note_is_escaped_and_a_script_is_just_words() {
        let page = html_of(
            "<script>alert(1)</script> & \"quoted\"\n\n<img src=x onerror=y>",
            0,
        );
        assert!(!page.contains("<script"), "{page}");
        assert!(!page.contains("<img"), "{page}");
        assert!(page.contains("&lt;script&gt;"), "{page}");
        assert!(page.contains("&amp;"));
        let code = html_of("```html\n<b>hi</b>\n```", 0);
        assert!(code.contains("&lt;b&gt;hi&lt;/b&gt;"), "{code}");
        assert!(code.contains("language-html"));
        // A name in the code fence cannot carry anything out of the attribute.
        let evil = html_of("```x\" onclick=\"y\ncode\n```", 0);
        assert!(!evil.contains("onclick"), "{evil}");
    }

    #[test]
    fn only_addresses_that_are_safe_are_links() {
        assert!(safe_link("https://example.org/a?b=c").is_some());
        assert!(safe_link("mailto:a@b.org").is_some());
        assert!(safe_link("#c2").is_some());
        assert!(safe_link("other-files/x.pdf").is_some());
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:x",
            "data:text/html,x",
            "//evil.org",
            "file:///etc/passwd",
            "a b",
            "",
        ] {
            assert!(safe_link(bad).is_none(), "{bad}");
        }
        assert_eq!(inline("[go](javascript:alert(1))"), "go");
        assert_eq!(
            inline("[go](https://a.org/\"x\")"),
            "<a href=\"https://a.org/&quot;x&quot;\">go</a>"
        );
        // A picture on the web is a link, a copied one is drawn, and one that reaches out is not.
        assert_eq!(
            inline("![a pic](https://a.org/p.png)"),
            "<a href=\"https://a.org/p.png\">a pic</a>"
        );
        assert_eq!(
            inline("![a pic](files/p.png)"),
            "<img src=\"files/p.png\" alt=\"a pic\">"
        );
        assert_eq!(inline("![a](../secret.png)"), "a");
        assert_eq!(inline("![a](/etc/passwd)"), "a");
    }

    #[test]
    fn marks_become_tags_and_a_word_with_marks_inside_is_left_alone() {
        assert_eq!(
            inline("**bold** and *em* and ~~gone~~ and ==lit=="),
            "<strong>bold</strong> and <em>em</em> and <del>gone</del> and <mark>lit</mark>"
        );
        assert_eq!(
            inline("snake_case_word and 2*3*4"),
            "snake_case_word and 2<em>3</em>4"
        );
        assert_eq!(inline("use `a < b` here"), "use <code>a &lt; b</code> here");
        assert_eq!(inline("`` a`b ``"), "<code>a`b</code>");
        assert_eq!(inline("a * b * c"), "a * b * c", "spaces are not emphasis");
        assert_eq!(inline("**unclosed"), "**unclosed");
        assert_eq!(inline("\\*not\\*"), "*not*");
        assert_eq!(
            inline("[[abcd|The Clinic]] and [[Plain]]"),
            "<span class=\"note-link\">The Clinic</span> and <span class=\"note-link\">Plain</span>"
        );
        assert_eq!(
            inline("<https://a.org>"),
            "<a href=\"https://a.org\">https://a.org</a>"
        );
        assert_eq!(inline("1 < 2"), "1 &lt; 2");
    }

    #[test]
    fn blocks_are_headings_paragraphs_quotes_rules_and_tables() {
        let html = html_of(
            "# One\n\nA line\nand another.\n\n> quoted\n> more\n\n---\n\n| a | b |\n|:--|--:|\n| 1 | 2 |\n| x \\| y | 3 |\n",
            0,
        );
        assert!(html.contains("<h1>One</h1>"), "{html}");
        assert!(html.contains("<p>A line and another.</p>"), "{html}");
        assert!(
            html.contains("<blockquote>\n<p>quoted more</p>\n</blockquote>"),
            "{html}"
        );
        assert!(html.contains("<hr>"));
        assert!(
            html.contains("<th style=\"text-align:left\">a</th>"),
            "{html}"
        );
        assert!(html.contains("<td style=\"text-align:right\">2</td>"));
        assert!(
            html.contains("x | y"),
            "an escaped bar stays in its cell: {html}"
        );
        // Headings go down as many levels as asked, and stop at six.
        assert!(html_of("# a\n###### b", 2).contains("<h3>a</h3>"));
        assert!(html_of("###### b", 2).contains("<h6>b</h6>"));
        // A hard break.
        assert!(html_of("one  \ntwo", 0).contains("one<br>two"));
    }

    #[test]
    fn lists_nest_count_and_carry_tasks() {
        let html = html_of(
            "- a\n- b\n  - b1\n  - b2\n- c\n\n3. three\n4. four\n\n- [ ] open\n- [x] done\n",
            0,
        );
        assert!(html.contains("<li>a</li>"), "{html}");
        assert!(
            html.contains("<li>b\n<ul>\n<li>b1</li>\n<li>b2</li>\n</ul>\n</li>"),
            "{html}"
        );
        assert!(html.contains("<ol start=\"3\">"), "{html}");
        assert!(
            html.contains("<input type=\"checkbox\" disabled> open"),
            "{html}"
        );
        assert!(
            html.contains("<input type=\"checkbox\" disabled checked> done"),
            "{html}"
        );
        // A rule is not a list.
        assert!(html_of("- - -", 0).contains("<hr>"));
        assert!(html_of("-not a list", 0).contains("<p>-not a list</p>"));
    }

    #[test]
    fn a_group_is_a_page_with_contents_and_a_chapter_for_each_note() {
        let pieces = [piece("First <one>", "# inner\nwords"), piece("", "second")];
        let page = page_of("The Book", &pieces, true);
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("<title>The Book</title>"));
        assert!(page.contains("<h1>The Book</h1>"));
        assert!(
            page.contains("<a href=\"#c1\">First &lt;one&gt;</a>"),
            "{page}"
        );
        assert!(page.contains("<a href=\"#c2\">Untitled</a>"));
        assert!(page.contains("<h2>First &lt;one&gt;</h2>"));
        assert!(
            page.contains("<h3>inner</h3>"),
            "the note's own heading is one below the chapter"
        );
        assert!(
            page.contains("break-before:page"),
            "it prints a chapter to a page"
        );
        assert!(!page.contains("src=\"http"), "nothing is fetched");
        // One note is a page of its own, with no contents.
        let one = page_of("Plan", &[piece("Plan", "text")], false);
        assert!(one.contains("<article>") && !one.contains("<nav>"));
        // A group of one has no contents either.
        assert!(!page_of("G", &[piece("a", "b")], true).contains("<nav>"));
    }

    #[test]
    fn markdown_is_the_notes_in_order_under_their_titles() {
        let pieces = [piece("One", "first\n"), piece("Two", "second\n\n")];
        assert_eq!(
            markdown_of("Book", &pieces, true),
            "# Book\n\n## One\n\nfirst\n\n## Two\n\nsecond\n"
        );
        assert_eq!(
            markdown_of("x", &[piece("Plan", "text")], false),
            "# Plan\n\ntext\n"
        );
        assert_eq!(markdown_of("x", &[piece("", "text")], false), "text\n");
    }

    #[test]
    fn the_files_a_note_points_at_are_copied_beside_the_export_and_nothing_else_is() {
        let dir = std::env::temp_dir().join(format!("ambient-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("note-files")).expect("dir");
        std::fs::write(dir.join("note-files/abc-pic.png"), b"png").expect("file");
        std::fs::write(dir.join("note-files/other.txt"), b"not cited").expect("file");
        std::fs::write(dir.join("secret.txt"), b"never").expect("file");
        let body = "![pic](note-files/abc-pic.png) and [x](note-files/../secret.txt) and [gone](note-files/missing.png)";
        let path = write(
            &dir,
            "My Group / draft",
            &[piece("A", body)],
            true,
            Kind::Page,
        )
        .expect("written");
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some("My-Group-draft.html")
        );
        let text = std::fs::read_to_string(&path).expect("page");
        assert!(
            text.contains("<img src=\"My-Group-draft-files/abc-pic.png\""),
            "{text}"
        );
        assert!(
            dir.join("export/My-Group-draft-files/abc-pic.png")
                .is_file()
        );
        assert!(!dir.join("export/My-Group-draft-files/other.txt").exists());
        assert!(!dir.join("export/My-Group-draft-files/secret.txt").exists());
        assert!(
            !text.contains("secret"),
            "a way out of the folder is not a link: {text}"
        );
        // Markdown points at the copied files too, and a note with no files makes no folder.
        let md = write(
            &dir,
            "Plain",
            &[piece("A", "no files here")],
            false,
            Kind::Markdown,
        )
        .expect("md");
        assert_eq!(
            std::fs::read_to_string(md).expect("text"),
            "# A\n\nno files here\n"
        );
        assert!(!dir.join("export/Plain-files").exists());
        // The name of a note cannot name a path.
        let odd = write(
            &dir,
            "../../etc/passwd",
            &[piece("A", "b")],
            false,
            Kind::Markdown,
        )
        .expect("odd");
        assert!(odd.starts_with(dir.join("export")), "{odd:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
