//! A book as an ePub: a zip of web pages, a list of them in order, and a table of contents.
//!
//! It is the same pages the printed copy has, a chapter for each note, with the pictures that
//! are files in the notebook put inside it. Nothing in it reaches out: a picture that lives on
//! the web is a link, as it is everywhere else in an export.

use std::fmt::Write as _;

use super::ast::{Align, Block, Inline, Item};
use super::book::{Book, identifier};
use super::escape;
use super::zipw::Zip;

const STYLE: &str = "\
body { font-family: serif; line-height: 1.45; margin: 0 5%; }\n\
h1, h2, h3 { font-weight: bold; line-height: 1.2; }\n\
h1 { text-align: center; margin: 3em 0 1.5em; page-break-before: always; }\n\
h2 { margin: 1.6em 0 0.6em; }\n\
p { margin: 0; text-align: justify; text-indent: 1.3em; }\n\
h1 + p, h2 + p, h3 + p, hr + p, blockquote + p, ul + p, ol + p, pre + p, table + p { text-indent: 0; }\n\
p.first { text-indent: 0; }\n\
blockquote { margin: 1em 1.5em; font-style: italic; }\n\
blockquote p { text-indent: 0; }\n\
pre { font-family: monospace; font-size: 0.85em; white-space: pre-wrap; margin: 1em 0; }\n\
code { font-family: monospace; font-size: 0.9em; }\n\
hr { border: 0; text-align: center; margin: 1.5em 0; }\n\
hr:after { content: \"* * *\"; letter-spacing: 0.5em; }\n\
table { border-collapse: collapse; margin: 1em 0; }\n\
th, td { border: 1px solid #999; padding: 0.25em 0.6em; }\n\
img { max-width: 100%; }\n\
.title { text-align: center; margin-top: 30%; }\n\
.title h1 { page-break-before: auto; margin: 0 0 0.5em; font-size: 2.2em; }\n\
.title p { text-align: center; text-indent: 0; font-size: 1.2em; }\n\
nav ol { list-style: none; padding: 0; }\n";

/// How the pictures in a book are named inside it, in the order they are met.
struct Pictures {
    /// The name the notes use, and where it is in the book.
    found: Vec<(String, String)>,
}

impl Pictures {
    fn inside(&mut self, src: &str) -> String {
        let name = src.rsplit('/').next().unwrap_or(src).to_owned();
        if let Some((_, path)) = self.found.iter().find(|(have, _)| *have == name) {
            return path.clone();
        }
        let path = format!(
            "images/{:03}-{}",
            self.found.len() + 1,
            name.replace(
                |ch: char| !(ch.is_ascii_alphanumeric() || ch == '.' || ch == '-'),
                "_"
            )
        );
        self.found.push((name, path.clone()));
        path
    }
}

fn media_type(name: &str) -> Option<&'static str> {
    match super::image_kind(name)? {
        "png" => Some("image/png"),
        "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn write_runs(
    out: &mut String,
    list: &[Inline],
    pictures: &mut Pictures,
    found: &dyn Fn(&str) -> bool,
) {
    for run in list {
        match run {
            Inline::Text(words) => out.push_str(&escape(words)),
            Inline::Strong(kids) => wrap(out, "strong", kids, pictures, found),
            Inline::Em(kids) => wrap(out, "em", kids, pictures, found),
            Inline::Del(kids) => wrap(out, "del", kids, pictures, found),
            Inline::Mark(kids) => wrap(out, "mark", kids, pictures, found),
            Inline::Code(code) => {
                let _ = write!(out, "<code>{}</code>", escape(code));
            }
            Inline::Link { href, kids } => {
                let _ = write!(out, "<a href=\"{}\">", escape(href));
                write_runs(out, kids, pictures, found);
                out.push_str("</a>");
            }
            Inline::Image { src, alt } => {
                let name = src.rsplit('/').next().unwrap_or(src);
                if media_type(name).is_some() && found(name) {
                    let _ = write!(
                        out,
                        "<img src=\"{}\" alt=\"{}\"/>",
                        escape(&pictures.inside(src)),
                        escape(alt)
                    );
                } else {
                    out.push_str(&escape(alt));
                }
            }
            Inline::Break => out.push_str("<br/>"),
        }
    }
}

fn wrap(
    out: &mut String,
    tag: &str,
    kids: &[Inline],
    pictures: &mut Pictures,
    found: &dyn Fn(&str) -> bool,
) {
    let _ = write!(out, "<{tag}>");
    write_runs(out, kids, pictures, found);
    let _ = write!(out, "</{tag}>");
}

fn item(out: &mut String, item: &Item, pictures: &mut Pictures, found: &dyn Fn(&str) -> bool) {
    out.push_str("<li>");
    if let Some(done) = item.check {
        out.push_str(if done { "\u{2611} " } else { "\u{2610} " });
    }
    // The first paragraph of an item has no paragraph of its own.
    let mut rest = item.blocks.as_slice();
    if let Some(Block::Para(first)) = rest.first() {
        write_runs(out, first, pictures, found);
        rest = rest.get(1..).unwrap_or(&[]);
    }
    blocks(out, rest, pictures, found);
    out.push_str("</li>\n");
}

fn blocks(out: &mut String, list: &[Block], pictures: &mut Pictures, found: &dyn Fn(&str) -> bool) {
    for block in list {
        match block {
            Block::Heading(level, kids) => {
                let level = (*level).clamp(1, 6);
                let _ = write!(out, "<h{level}>");
                write_runs(out, kids, pictures, found);
                let _ = writeln!(out, "</h{level}>");
            }
            Block::Para(kids) => {
                out.push_str("<p>");
                write_runs(out, kids, pictures, found);
                out.push_str("</p>\n");
            }
            Block::Quote(inner) => {
                out.push_str("<blockquote>\n");
                blocks(out, inner, pictures, found);
                out.push_str("</blockquote>\n");
            }
            Block::Code(code) => {
                let _ = writeln!(out, "<pre><code>{}</code></pre>", escape(code));
            }
            Block::Rule => out.push_str("<hr/>\n"),
            Block::List {
                ordered,
                start,
                items,
            } => {
                let tag = if *ordered { "ol" } else { "ul" };
                if *ordered && *start != 1 {
                    let _ = writeln!(out, "<ol start=\"{start}\">");
                } else {
                    let _ = writeln!(out, "<{tag}>");
                }
                for each in items {
                    item(out, each, pictures, found);
                }
                let _ = writeln!(out, "</{tag}>");
            }
            Block::Table { head, rows, aligns } => {
                let cell = |out: &mut String,
                            tag: &str,
                            at: usize,
                            words: &[Inline],
                            pictures: &mut Pictures| {
                    let style = match aligns.get(at) {
                        Some(Align::Center) => " style=\"text-align:center\"",
                        Some(Align::Right) => " style=\"text-align:right\"",
                        _ => "",
                    };
                    let _ = write!(out, "<{tag}{style}>");
                    write_runs(out, words, pictures, found);
                    let _ = write!(out, "</{tag}>");
                };
                out.push_str("<table>\n<thead><tr>");
                for (at, words) in head.iter().enumerate() {
                    cell(out, "th", at, words, pictures);
                }
                out.push_str("</tr></thead>\n<tbody>\n");
                for row in rows {
                    out.push_str("<tr>");
                    for (at, words) in row.iter().enumerate() {
                        cell(out, "td", at, words, pictures);
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</tbody>\n</table>\n");
            }
        }
    }
}

fn page(title: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"en\" xml:lang=\"en\">\n\
<head>\n<meta charset=\"utf-8\"/>\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

/// The book as an ePub. `media` gives the bytes of a picture by the name the notes use, and
/// `stamp` is the moment it is made, `2026-12-03T10:00:00Z`.
///
/// # Errors
///
/// A short sentence, when the book is too big to put in one file.
#[allow(clippy::too_many_lines)]
pub(crate) fn epub_of(
    book: &Book,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
    stamp: &str,
) -> Result<Vec<u8>, String> {
    let mut pictures = Pictures { found: Vec::new() };
    let has = |name: &str| media(name).is_some();
    let mut chapters: Vec<(String, String)> = Vec::new();
    for (at, chapter) in book.chapters.iter().enumerate() {
        let mut body = String::new();
        let _ = writeln!(
            body,
            "<section epub:type=\"chapter\" id=\"c{}\">\n<h1>{}</h1>",
            at + 1,
            escape(&chapter.title)
        );
        blocks(&mut body, &chapter.blocks, &mut pictures, &has);
        body.push_str("</section>\n");
        chapters.push((chapter.title.clone(), page(&chapter.title, &body)));
    }
    let id = identifier(book);
    let mut zip = Zip::new();
    zip.add("mimetype", b"application/epub+zip")?;
    zip.add(
        "META-INF/container.xml",
        b"<?xml version=\"1.0\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n\
<rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles>\n</container>\n",
    )?;
    zip.add("OEBPS/style.css", STYLE.as_bytes())?;
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav = String::new();
    let mut ncx = String::new();
    if book.group {
        let mut title = format!("<div class=\"title\">\n<h1>{}</h1>\n", escape(&book.title));
        if !book.author.is_empty() {
            let _ = writeln!(title, "<p>{}</p>", escape(&book.author));
        }
        title.push_str("</div>\n");
        zip.add("OEBPS/title.xhtml", page(&book.title, &title).as_bytes())?;
        manifest.push_str(
            "<item id=\"title\" href=\"title.xhtml\" media-type=\"application/xhtml+xml\"/>\n",
        );
        spine.push_str("<itemref idref=\"title\"/>\n");
    }
    for (at, (title, html)) in chapters.iter().enumerate() {
        let number = at + 1;
        zip.add(&format!("OEBPS/c{number}.xhtml"), html.as_bytes())?;
        let _ = writeln!(
            manifest,
            "<item id=\"c{number}\" href=\"c{number}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        );
        let _ = writeln!(spine, "<itemref idref=\"c{number}\"/>");
        let _ = writeln!(
            nav,
            "<li><a href=\"c{number}.xhtml\">{}</a></li>",
            escape(title)
        );
        let _ = writeln!(
            ncx,
            "<navPoint id=\"n{number}\" playOrder=\"{number}\"><navLabel><text>{}</text></navLabel><content src=\"c{number}.xhtml\"/></navPoint>",
            escape(title)
        );
    }
    let contents = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n\
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"en\" xml:lang=\"en\">\n\
<head>\n<meta charset=\"utf-8\"/>\n<title>Contents</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n\
<body>\n<nav epub:type=\"toc\" id=\"toc\">\n<h1>Contents</h1>\n<ol>\n{nav}</ol>\n</nav>\n</body>\n</html>\n"
    );
    zip.add("OEBPS/nav.xhtml", contents.as_bytes())?;
    zip.add(
        "OEBPS/toc.ncx",
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n\
<head><meta name=\"dtb:uid\" content=\"urn:uuid:{id}\"/><meta name=\"dtb:depth\" content=\"1\"/><meta name=\"dtb:totalPageCount\" content=\"0\"/><meta name=\"dtb:maxPageNumber\" content=\"0\"/></head>\n\
<docTitle><text>{}</text></docTitle>\n<navMap>\n{ncx}</navMap>\n</ncx>\n",
            escape(&book.title)
        )
        .as_bytes(),
    )?;
    for (at, (name, path)) in pictures.found.iter().enumerate() {
        let (Some(bytes), Some(kind)) = (media(name), media_type(name)) else {
            continue;
        };
        zip.add(&format!("OEBPS/{path}"), &bytes)?;
        let _ = writeln!(
            manifest,
            "<item id=\"img{}\" href=\"{}\" media-type=\"{kind}\"/>",
            at + 1,
            escape(path)
        );
    }
    let creator = if book.author.is_empty() {
        String::new()
    } else {
        format!("<dc:creator>{}</dc:creator>\n", escape(&book.author))
    };
    let package = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\" xml:lang=\"en\">\n\
<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n<dc:identifier id=\"bookid\">urn:uuid:{id}</dc:identifier>\n<dc:title>{}</dc:title>\n{creator}\
<dc:language>en</dc:language>\n<meta property=\"dcterms:modified\">{stamp}</meta>\n</metadata>\n<manifest>\n\
<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n\
<item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n<item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n{manifest}</manifest>\n\
<spine toc=\"ncx\">\n{spine}</spine>\n</package>\n",
        escape(&book.title)
    );
    zip.add("OEBPS/content.opf", package.as_bytes())?;
    zip.finish()
}
