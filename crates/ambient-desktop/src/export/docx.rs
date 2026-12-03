//! A book as a Word file: the paragraphs, lists, tables, links, and pictures of the notes, as
//! styles Word has names for, so what is written can be edited and sent on.
//!
//! A `.docx` is a zip of small XML files. Lists use Word's own numbering, a heading is a
//! Heading style, and a chapter starts a page. The page is the size the book is set to, and its
//! number is at the foot.

use std::fmt::Write as _;

use super::ast::{Align, Block, Inline, Item};
use super::book::{Book, Setup};
use super::escape;
use super::zipw::Zip;

/// Points to the twentieths of a point that Word measures in.
#[allow(clippy::cast_possible_truncation)]
fn twips(points: f32) -> i64 {
    // Rounded to a whole number, and a page is never more than a few thousand of them.
    (f64::from(points) * 20.0).round() as i64
}

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

/// A picture in the file: the name the notes use, the name inside, its bytes, and its size in
/// pixels.
struct Pic {
    name: String,
    file: String,
    bytes: Vec<u8>,
    size: (u32, u32),
}

/// What the document carries beside its words: the links and pictures that are related to it, and
/// the lists that have been numbered.
struct Parts {
    /// Addresses, in the order met. A relationship is `rLink{n}`.
    links: Vec<String>,
    /// Pictures: the name the notes use, the name in the file, and the bytes.
    pictures: Vec<Pic>,
    /// How many ordered lists there are, each a number that starts where the list says.
    numbered: Vec<u32>,
    /// How wide the writing is, in points, for pictures.
    width: f32,
}

/// Points as the English metric units a picture is sized in, 12,700 to the point.
#[allow(clippy::cast_possible_truncation)]
fn emu(points: f64) -> i64 {
    (points * 12_700.0).round() as i64
}

fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// Which marks are on a run of words, as bits.
#[derive(Clone, Copy, Default)]
struct Marks(u8);

impl Marks {
    const BOLD: u8 = 1;
    const ITALIC: u8 = 2;
    const STRIKE: u8 = 4;
    const MARK: u8 = 8;
    const CODE: u8 = 16;
    const LINK: u8 = 32;

    fn with(self, bit: u8) -> Self {
        Self(self.0 | bit)
    }

    fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

fn run_props(marks: Marks) -> String {
    let mut props = String::new();
    if marks.has(Marks::LINK) {
        props.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
    }
    if marks.has(Marks::CODE) {
        props.push_str(
            "<w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\" w:cs=\"Courier New\"/>",
        );
    }
    if marks.has(Marks::BOLD) {
        props.push_str("<w:b/>");
    }
    if marks.has(Marks::ITALIC) {
        props.push_str("<w:i/>");
    }
    if marks.has(Marks::STRIKE) {
        props.push_str("<w:strike/>");
    }
    if marks.has(Marks::MARK) {
        props.push_str("<w:highlight w:val=\"yellow\"/>");
    }
    if props.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{props}</w:rPr>")
    }
}

fn words(out: &mut String, text: &str, marks: Marks) {
    if text.is_empty() {
        return;
    }
    let props = run_props(marks);
    let _ = write!(
        out,
        "<w:r>{props}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
        escape(text)
    );
}

fn picture(
    out: &mut String,
    parts: &mut Parts,
    src: &str,
    alt: &str,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> bool {
    let name = src.rsplit('/').next().unwrap_or(src);
    let Some(ext) = super::image_kind(name).filter(|kind| *kind != "gif") else {
        return false;
    };
    let existing = parts.pictures.iter().position(|each| each.name == name);
    let at = if let Some(at) = existing {
        at
    } else {
        let Some(bytes) = media(name) else {
            return false;
        };
        let Some(size) = size_of(&bytes) else {
            return false;
        };
        let file = format!("image{}.{ext}", parts.pictures.len() + 1);
        parts.pictures.push(Pic {
            name: name.to_owned(),
            file,
            bytes,
            size,
        });
        parts.pictures.len() - 1
    };
    let Some(Pic {
        size: (px_w, px_h), ..
    }) = parts.pictures.get(at)
    else {
        return false;
    };
    // At most the width of the writing, and no bigger than the picture is at 96 to the inch.
    let natural = f64::from(*px_w) * 0.75;
    let wide = natural.min(f64::from(parts.width)).max(1.0);
    let tall = wide * f64::from(*px_h) / f64::from((*px_w).max(1));
    let (emu_w, emu_h) = (emu(wide), emu(tall));
    let id = at + 1;
    let _ = write!(
        out,
        "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{emu_w}\" cy=\"{emu_h}\"/>\
<wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"Picture {id}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"rImg{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{emu_w}\" cy=\"{emu_h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>",
        escape(alt)
    );
    true
}

fn inline(
    out: &mut String,
    parts: &mut Parts,
    list: &[Inline],
    marks: Marks,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
) {
    for run in list {
        match run {
            Inline::Text(text) => words(out, text, marks),
            Inline::Strong(kids) => inline(out, parts, kids, marks.with(Marks::BOLD), media),
            Inline::Em(kids) => inline(out, parts, kids, marks.with(Marks::ITALIC), media),
            Inline::Del(kids) => inline(out, parts, kids, marks.with(Marks::STRIKE), media),
            Inline::Mark(kids) => inline(out, parts, kids, marks.with(Marks::MARK), media),
            Inline::Code(code) => words(out, code, marks.with(Marks::CODE)),
            Inline::Link { href, kids } => {
                // A place in the page means nothing in a Word file, so its words are just words.
                if href.starts_with('#') {
                    inline(out, parts, kids, marks, media);
                    continue;
                }
                parts.links.push(href.clone());
                let _ = write!(out, "<w:hyperlink r:id=\"rLink{}\">", parts.links.len());
                inline(out, parts, kids, marks.with(Marks::LINK), media);
                out.push_str("</w:hyperlink>");
            }
            Inline::Image { src, alt } => {
                if !picture(out, parts, src, alt, media) {
                    words(out, alt, marks);
                }
            }
            Inline::Break => out.push_str("<w:r><w:br/></w:r>"),
        }
    }
}

fn paragraph(style: &str, extra: &str, body: &str) -> String {
    let style = if style.is_empty() {
        String::new()
    } else {
        format!("<w:pStyle w:val=\"{style}\"/>")
    };
    format!("<w:p><w:pPr>{style}{extra}</w:pPr>{body}</w:p>")
}

fn item(
    out: &mut String,
    parts: &mut Parts,
    each: &Item,
    num: usize,
    level: usize,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
) {
    let numbering =
        format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{num}\"/></w:numPr>");
    let mut first = true;
    for block in &each.blocks {
        match block {
            Block::Para(kids) => {
                let mut body = String::new();
                if first && let Some(done) = each.check {
                    words(
                        &mut body,
                        if done { "\u{2611} " } else { "\u{2610} " },
                        Marks::default(),
                    );
                }
                inline(&mut body, parts, kids, Marks::default(), media);
                let extra = if first {
                    numbering.clone()
                } else {
                    String::new()
                };
                out.push_str(&paragraph("ListParagraph", &extra, &body));
            }
            Block::List { .. } => blocks(out, parts, std::slice::from_ref(block), level + 1, media),
            other => blocks(out, parts, std::slice::from_ref(other), level, media),
        }
        first = false;
    }
}

fn blocks(
    out: &mut String,
    parts: &mut Parts,
    list: &[Block],
    level: usize,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
) {
    for block in list {
        match block {
            Block::Heading(depth, kids) => {
                let mut body = String::new();
                inline(&mut body, parts, kids, Marks::default(), media);
                // The chapter's own title is Heading 1. A heading in a note is under it.
                let style = format!("Heading{}", (*depth).clamp(1, 4));
                out.push_str(&paragraph(&style, "", &body));
            }
            Block::Para(kids) => {
                let mut body = String::new();
                inline(&mut body, parts, kids, Marks::default(), media);
                out.push_str(&paragraph("", "", &body));
            }
            Block::Quote(inner) => {
                for each in inner {
                    if let Block::Para(kids) = each {
                        let mut body = String::new();
                        inline(&mut body, parts, kids, Marks::default(), media);
                        out.push_str(&paragraph("Quote", "", &body));
                    } else {
                        blocks(out, parts, std::slice::from_ref(each), level, media);
                    }
                }
            }
            Block::Code(code) => {
                for line in code.split('\n') {
                    let mut body = String::new();
                    words(&mut body, line, Marks::default().with(Marks::CODE));
                    out.push_str(&paragraph("Code", "", &body));
                }
            }
            Block::Rule => out.push_str(&paragraph("Rule", "", "<w:r><w:t>* * *</w:t></w:r>")),
            Block::List {
                ordered,
                start,
                items,
            } => {
                // A bullet list is number 1. An ordered list is its own number that starts
                // where it says, so two lists do not run on.
                let num = if *ordered {
                    parts.numbered.push(*start);
                    parts.numbered.len() + 1
                } else {
                    1
                };
                for each in items {
                    item(out, parts, each, num, level.min(8), media);
                }
            }
            Block::Table { head, rows, aligns } => {
                out.push_str("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/></w:tblPr>");
                let row = |cells: &[Vec<Inline>],
                           bold: bool,
                           out: &mut String,
                           parts: &mut Parts| {
                    out.push_str("<w:tr>");
                    for (at, cell) in cells.iter().enumerate() {
                        let jc = match aligns.get(at) {
                            Some(Align::Center) => "<w:jc w:val=\"center\"/>",
                            Some(Align::Right) => "<w:jc w:val=\"right\"/>",
                            _ => "",
                        };
                        let mut body = String::new();
                        inline(
                            &mut body,
                            parts,
                            cell,
                            if bold {
                                Marks::default().with(Marks::BOLD)
                            } else {
                                Marks::default()
                            },
                            media,
                        );
                        out.push_str("<w:tc><w:tcPr><w:tcW w:w=\"0\" w:type=\"auto\"/></w:tcPr>");
                        out.push_str(&paragraph("TableText", jc, &body));
                        out.push_str("</w:tc>");
                    }
                    out.push_str("</w:tr>");
                };
                row(head, true, out, parts);
                for each in rows {
                    row(each, false, out, parts);
                }
                out.push_str("</w:tbl>");
                // Word needs a paragraph after a table.
                out.push_str(&paragraph("", "", ""));
            }
        }
    }
}

fn styles(font: &str) -> String {
    let heading = |id: &str, name: &str, size: u32, before: u32, extra: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
<w:pPr><w:keepNext/><w:spacing w:before=\"{before}\" w:after=\"120\"/>{extra}</w:pPr><w:rPr><w:b/><w:sz w:val=\"{size}\"/></w:rPr></w:style>"
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles {W}>\n\
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:cs=\"{font}\"/><w:sz w:val=\"24\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"0\" w:line=\"300\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\n\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/><w:pPr><w:ind w:firstLine=\"360\"/><w:jc w:val=\"both\"/></w:pPr></w:style>\n\
{}{}{}{}\
<w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:before=\"4000\" w:after=\"240\"/><w:ind w:firstLine=\"0\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"56\"/></w:rPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"Byline\"><w:name w:val=\"Byline\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:firstLine=\"0\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:sz w:val=\"28\"/></w:rPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:before=\"120\" w:after=\"120\"/><w:ind w:left=\"720\" w:right=\"720\" w:firstLine=\"0\"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"Code\"><w:name w:val=\"Code\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"360\" w:firstLine=\"0\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\"/><w:sz w:val=\"20\"/></w:rPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"Rule\"><w:name w:val=\"Rule\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:before=\"240\" w:after=\"240\"/><w:ind w:firstLine=\"0\"/><w:jc w:val=\"center\"/></w:pPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"60\"/><w:ind w:firstLine=\"0\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"TableText\"><w:name w:val=\"Table Text\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:firstLine=\"0\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\n\
<w:style w:type=\"paragraph\" w:styleId=\"Footer\"><w:name w:val=\"footer\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:firstLine=\"0\"/><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:sz w:val=\"20\"/></w:rPr></w:style>\n\
<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style>\n\
<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:tblPr><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/><w:left w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/><w:right w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:color=\"999999\"/></w:tblBorders><w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>\n\
</w:styles>\n",
        heading(
            "Heading1",
            "heading 1",
            40,
            0,
            "<w:pageBreakBefore/><w:spacing w:before=\"2400\" w:after=\"480\"/><w:ind w:firstLine=\"0\"/><w:jc w:val=\"center\"/>"
        ),
        heading(
            "Heading2",
            "heading 2",
            30,
            360,
            "<w:ind w:firstLine=\"0\"/><w:jc w:val=\"left\"/>"
        ),
        heading(
            "Heading3",
            "heading 3",
            26,
            240,
            "<w:ind w:firstLine=\"0\"/><w:jc w:val=\"left\"/>"
        ),
        heading(
            "Heading4",
            "heading 4",
            24,
            200,
            "<w:ind w:firstLine=\"0\"/><w:jc w:val=\"left\"/>"
        ),
    )
}

fn numbering(parts: &Parts) -> String {
    let level = |at: usize, format: &str, text: &str, font: &str| {
        format!(
            "<w:lvl w:ilvl=\"{at}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/>\
<w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr>{font}</w:lvl>",
            720 + at * 360
        )
    };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering {W}>\n"
    );
    out.push_str("<w:abstractNum w:abstractNumId=\"1\">");
    for at in 0..9 {
        out.push_str(&level(
            at,
            "bullet",
            "\u{2022}",
            "<w:rPr><w:rFonts w:ascii=\"Symbol\" w:hAnsi=\"Symbol\" w:hint=\"default\"/></w:rPr>",
        ));
    }
    out.push_str("</w:abstractNum>\n<w:abstractNum w:abstractNumId=\"2\">");
    for at in 0..9 {
        out.push_str(&level(at, "decimal", &format!("%{}.", at + 1), ""));
    }
    out.push_str("</w:abstractNum>\n");
    out.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"1\"/></w:num>\n");
    for (at, start) in parts.numbered.iter().enumerate() {
        let _ = writeln!(
            out,
            "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"2\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>",
            at + 2
        );
    }
    out.push_str("</w:numbering>\n");
    out
}

/// The book as a Word file, on pages of `setup`. `media` gives a picture's bytes by the name the
/// notes use.
///
/// # Errors
///
/// A short sentence, when the book is too big to put in one file.
#[allow(clippy::too_many_lines)]
pub(crate) fn docx_of(
    book: &Book,
    setup: &Setup,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
    stamp: &str,
) -> Result<Vec<u8>, String> {
    let mut parts = Parts {
        links: Vec::new(),
        pictures: Vec::new(),
        numbered: Vec::new(),
        width: setup.text_width(),
    };
    let mut body = String::new();
    if book.group {
        let mut title = String::new();
        words(&mut title, &book.title, Marks::default());
        body.push_str(&paragraph("Title", "", &title));
        if !book.author.is_empty() {
            let mut by = String::new();
            words(&mut by, &book.author, Marks::default());
            body.push_str(&paragraph("Byline", "", &by));
        }
    }
    for chapter in &book.chapters {
        let mut head = String::new();
        words(&mut head, &chapter.title, Marks::default());
        body.push_str(&paragraph("Heading1", "", &head));
        blocks(&mut body, &mut parts, &chapter.blocks, 0, media);
    }
    let section = format!(
        "<w:sectPr><w:footerReference w:type=\"default\" r:id=\"rFooter\"/><w:pgSz w:w=\"{}\" w:h=\"{}\"/>\
<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"360\" w:footer=\"{}\" w:gutter=\"0\"/>{}</w:sectPr>",
        twips(setup.width),
        twips(setup.height),
        twips(setup.top),
        twips(setup.outside),
        twips(setup.bottom),
        twips(setup.inside),
        twips((setup.bottom * 0.5).max(18.0)),
        ""
    );
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {W}><w:body>{body}{section}</w:body></w:document>\n"
    );
    let footer = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:ftr {W}><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>\
<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r>\
<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>\n"
    );
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n\
<Relationship Id=\"rNumbering\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>\n\
<Relationship Id=\"rFooter\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>\n",
    );
    for (at, href) in parts.links.iter().enumerate() {
        let _ = writeln!(
            rels,
            "<Relationship Id=\"rLink{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            at + 1,
            escape(href)
        );
    }
    for (at, Pic { file, .. }) in parts.pictures.iter().enumerate() {
        let _ = writeln!(
            rels,
            "<Relationship Id=\"rImg{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/{file}\"/>",
            at + 1
        );
    }
    rels.push_str("</Relationships>\n");
    let core = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
<dc:title>{}</dc:title><dc:creator>{}</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{stamp}</dcterms:created></cp:coreProperties>\n",
        escape(&book.title),
        escape(&book.author)
    );
    let mut zip = Zip::new();
    zip.add(
        "[Content_Types].xml",
        b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n<Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
<Default Extension=\"png\" ContentType=\"image/png\"/>\n<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\n\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\n\
<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>\n\
<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\n\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\n</Types>\n",
    )?;
    zip.add(
        "_rels/.rels",
        b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\n\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\n</Relationships>\n",
    )?;
    zip.add("docProps/core.xml", core.as_bytes())?;
    zip.add("word/document.xml", document.as_bytes())?;
    zip.add("word/styles.xml", styles("Times New Roman").as_bytes())?;
    zip.add("word/numbering.xml", numbering(&parts).as_bytes())?;
    zip.add("word/footer1.xml", footer.as_bytes())?;
    zip.add("word/_rels/document.xml.rels", rels.as_bytes())?;
    for Pic { file, bytes, .. } in &parts.pictures {
        zip.add(&format!("word/media/{file}"), bytes)?;
    }
    zip.finish()
}
