//! A book as a PDF: the pages `layout` made, with the fonts put inside, ready to print.
//!
//! The four faces of the text and the one of code are carried whole, so a printer or a reader
//! shows what was set whether or not it has them. Each word is put at the place the layout gave
//! it, which is how a line is justified. A page can be set with a bleed, the strip a printer trims
//! away, with the trim box saying where the cut is. Nothing is compressed, so the file is larger
//! than it could be and needs no library to read or write.

// The arithmetic here is in points and in counts of lines, words, and pages, all far inside the
// range these conversions can lose, so they are allowed in this file.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use std::fmt::Write as _;

use super::book::{Book, Setup};
use super::font::{Font, Fonts, Style};
use super::layout::{Mark, Page, words_of};

/// A number as a PDF writes it: at most two places, no trailing zeros.
fn num(value: f32) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-" || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A string as a PDF holds it: in parentheses, with the marks that mean something escaped.
fn string(text: &str) -> String {
    let mut out = String::from("(");
    for ch in text.chars() {
        match ch {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            ch if ch.is_ascii() && !ch.is_ascii_control() => out.push(ch),
            _ => {}
        }
    }
    out.push(')');
    out
}

/// The text of the title as a PDF holds a name that is not plain: in sixteen bit pieces.
fn utf16(text: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out
}

/// The objects of a file, and what is needed to write them out.
struct Objects {
    bodies: Vec<Vec<u8>>,
}

impl Objects {
    /// A place for an object, which is filled in later.
    fn reserve(&mut self) -> usize {
        self.bodies.push(Vec::new());
        self.bodies.len()
    }

    fn set(&mut self, id: usize, body: Vec<u8>) {
        if let Some(slot) = id.checked_sub(1).and_then(|at| self.bodies.get_mut(at)) {
            *slot = body;
        }
    }

    fn add(&mut self, body: Vec<u8>) -> usize {
        let id = self.reserve();
        self.set(id, body);
        id
    }

    /// An object that is a stream of bytes with a dictionary before it.
    fn stream(&mut self, dict: &str, data: &[u8]) -> usize {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.add(body)
    }
}

/// Which of the five faces a style is, in the order `Fonts::all` gives them.
fn face_index(style: Style) -> usize {
    if style.code {
        return 4;
    }
    match (style.bold, style.italic) {
        (false, false) => 0,
        (true, false) => 1,
        (false, true) => 2,
        (true, true) => 3,
    }
}

/// One face as a PDF font: the font, the description of its letters, the file, and what text
/// each glyph is, so what is copied out of the file reads as it was written.
fn put_font(
    objects: &mut Objects,
    font: &Font,
    name: &str,
    used: &std::collections::BTreeMap<u16, char>,
) -> usize {
    let file = objects.stream(&format!("/Length1 {}", font.data.len()), font.data);
    let [x0, y0, x1, y1] = font.bbox();
    let scale = |fraction: f32| (fraction * 1000.0).round() as i32;
    let descriptor = objects.add(
        format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{x0} {y0} {x1} {y1}] \
/ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {file} 0 R >>",
            num(font.italic_angle()),
            scale(font.ascent()),
            scale(font.descent()),
            scale(font.cap_height()),
        )
        .into_bytes(),
    );
    let mut widths = String::from("[");
    for glyph in 0..font.glyph_count() {
        let _ = write!(widths, "{} ", (font.advance(glyph) * 1000.0).round() as i32);
    }
    widths.push(']');
    let cid = objects.add(
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} \
/CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
/FontDescriptor {descriptor} 0 R /DW 1000 /W [0 {widths}] /CIDToGIDMap /Identity >>"
        )
        .into_bytes(),
    );
    let mut map = String::new();
    for (glyph, ch) in used {
        let mut units = [0_u16; 2];
        let encoded = ch.encode_utf16(&mut units);
        let mut hex = String::new();
        for unit in encoded.iter() {
            let _ = write!(hex, "{unit:04X}");
        }
        let _ = writeln!(map, "<{glyph:04X}> <{hex}>");
    }
    let to_unicode = objects.stream(
        "",
        format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap \
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def /CMapName /Adobe-Identity-UCS def \
/CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange {} beginbfchar\n{map}endbfchar \
endcmap CMapName currentdict /CMap defineresource pop end end",
            used.len()
        )
        .as_bytes(),
    );
    objects.add(
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H \
/DescendantFonts [{cid} 0 R] /ToUnicode {to_unicode} 0 R >>"
        )
        .into_bytes(),
    )
}

/// A picture as a PDF image: a JPEG that is already what a PDF takes goes in as it is, and
/// anything else as plain red, green, and blue.
fn put_image(objects: &mut Objects, bytes: &[u8]) -> Option<(usize, u32, u32)> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let (w, h) = (decoded.width(), decoded.height());
    let jpeg = image::guess_format(bytes).ok() == Some(image::ImageFormat::Jpeg);
    if jpeg && decoded.color() == image::ColorType::Rgb8 {
        let id = objects.stream(
            &format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode"),
            bytes,
        );
        return Some((id, w, h));
    }
    // A picture with see-through parts is laid on white.
    let rgba = decoded.to_rgba8();
    let mut raw = Vec::with_capacity(rgba.as_raw().len() / 4 * 3);
    for pixel in rgba.pixels() {
        let alpha = u32::from(pixel.0[3]);
        for channel in &pixel.0[..3] {
            let value = (u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255;
            raw.push(u8::try_from(value).unwrap_or(255));
        }
    }
    let id = objects.stream(
        &format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8"),
        &raw,
    );
    Some((id, w, h))
}

/// What the stream of one page says, and the links on it.
struct Drawn {
    content: String,
    links: Vec<(f32, f32, f32, f32, String)>,
}

fn draw_page(
    page: &Page,
    fonts: &Fonts,
    height: f32,
    shift: f32,
    images: &[(String, usize)],
    used: &mut [std::collections::BTreeMap<u16, char>],
) -> Drawn {
    let mut content = String::new();
    if shift > 0.0 {
        let _ = writeln!(content, "1 0 0 1 {} {} cm", num(shift), num(shift));
    }
    let mut links = Vec::new();
    for mark in &page.marks {
        match mark {
            Mark::Fill { x, y, w, h, color } => {
                let _ = writeln!(
                    content,
                    "{} {} {} rg {} {} {} {} re f",
                    num(color[0]),
                    num(color[1]),
                    num(color[2]),
                    num(*x),
                    num(height - y - h),
                    num(*w),
                    num(*h)
                );
            }
            Mark::Text { y, size, .. } => {
                content.push_str("0 0 0 rg\n");
                for word in words_of(mark, fonts) {
                    let mut hex = String::new();
                    let mut index = face_index(word.style);
                    // A word in one face, unless a letter had to come from another.
                    for ch in word.text.chars() {
                        let (style, glyph) = fonts.glyph(word.style, ch);
                        index = face_index(style);
                        if let Some(map) = used.get_mut(index) {
                            map.entry(glyph).or_insert(ch);
                        }
                        let _ = write!(hex, "{glyph:04X}");
                    }
                    let _ = writeln!(
                        content,
                        "BT /F{index} {} Tf {} {} Td <{hex}> Tj ET",
                        num(*size),
                        num(word.x),
                        num(height - y)
                    );
                }
            }
            Mark::Picture { name, x, y, w, h } => {
                if let Some((at, (_, _))) = images
                    .iter()
                    .position(|(have, _)| have == name)
                    .zip(Some((0, 0)))
                {
                    let _ = writeln!(
                        content,
                        "q {} 0 0 {} {} {} cm /Im{at} Do Q",
                        num(*w),
                        num(*h),
                        num(*x),
                        num(height - y - h)
                    );
                }
            }
            Mark::Link { x, y, w, h, href } => {
                links.push((*x, height - y - h, *w, *h, href.clone()));
            }
        }
    }
    Drawn { content, links }
}

/// The book as a PDF on pages of `setup`, with a bleed of `bleed` points round each. `media`
/// gives a picture's bytes by the name the notes use. `stamp` is when it was made.
///
#[allow(clippy::too_many_lines)]
pub(crate) fn pdf_of(
    book: &Book,
    pages: &[Page],
    setup: &Setup,
    fonts: &Fonts,
    bleed: f32,
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
    stamp: &str,
) -> Vec<u8> {
    let mut objects = Objects { bodies: Vec::new() };
    let catalog = objects.reserve();
    let tree = objects.reserve();
    let info = objects.reserve();
    // The pictures first, so each page can name them.
    let mut images: Vec<(String, usize)> = Vec::new();
    for page in pages {
        for mark in &page.marks {
            if let Mark::Picture { name, .. } = mark
                && !images.iter().any(|(have, _)| have == name)
                && let Some(bytes) = media(name)
                && let Some((id, _, _)) = put_image(&mut objects, &bytes)
            {
                images.push((name.clone(), id));
            }
        }
    }
    let shift = bleed.max(0.0);
    let (wide, high) = (setup.width + 2.0 * shift, setup.height + 2.0 * shift);
    let mut used: Vec<std::collections::BTreeMap<u16, char>> =
        vec![std::collections::BTreeMap::new(); 5];
    let mut page_ids = Vec::new();
    let mut outline: Vec<(String, usize)> = Vec::new();
    for page in pages {
        let drawn = draw_page(page, fonts, setup.height, shift, &images, &mut used);
        let content = objects.stream("", drawn.content.as_bytes());
        let mut annots = String::new();
        for (x, y, w, h, href) in &drawn.links {
            if !href.is_ascii() {
                continue;
            }
            let id = objects.add(
                format!(
                    "<< /Type /Annot /Subtype /Link /Rect [{} {} {} {}] /Border [0 0 0] /A << /S /URI /URI {} >> >>",
                    num(x + shift),
                    num(y + shift),
                    num(x + w + shift),
                    num(y + h + shift),
                    string(href)
                )
                .into_bytes(),
            );
            let _ = write!(annots, "{id} 0 R ");
        }
        let id = objects.reserve();
        page_ids.push((id, content, annots));
        if let Some(title) = &page.opens {
            outline.push((title.clone(), id));
        }
    }
    // The fonts, now that every letter that is used is known.
    let mut font_ids = Vec::new();
    let names = [
        "CrimsonPro-Regular",
        "CrimsonPro-Bold",
        "CrimsonPro-Italic",
        "CrimsonPro-BoldItalic",
        "DMSans-Regular",
    ];
    for (((_, font), name), map) in fonts.all().into_iter().zip(names).zip(&used) {
        font_ids.push(put_font(&mut objects, font, name, map));
    }
    let mut resources = String::from("<< /Font << ");
    for (at, id) in font_ids.iter().enumerate() {
        let _ = write!(resources, "/F{at} {id} 0 R ");
    }
    resources.push_str(">>");
    if !images.is_empty() {
        resources.push_str(" /XObject << ");
        for (at, (_, id)) in images.iter().enumerate() {
            let _ = write!(resources, "/Im{at} {id} 0 R ");
        }
        resources.push_str(">>");
    }
    resources.push_str(" >>");
    let boxes = if shift > 0.0 {
        format!(
            "/MediaBox [0 0 {} {}] /TrimBox [{} {} {} {}] /BleedBox [0 0 {} {}]",
            num(wide),
            num(high),
            num(shift),
            num(shift),
            num(shift + setup.width),
            num(shift + setup.height),
            num(wide),
            num(high)
        )
    } else {
        format!("/MediaBox [0 0 {} {}]", num(wide), num(high))
    };
    let mut kids = String::new();
    for (id, content, annots) in &page_ids {
        let annots = if annots.is_empty() {
            String::new()
        } else {
            format!(" /Annots [{annots}]")
        };
        objects.set(
            *id,
            format!(
                "<< /Type /Page /Parent {tree} 0 R {boxes} /Resources {resources} /Contents {content} 0 R{annots} >>"
            )
            .into_bytes(),
        );
        let _ = write!(kids, "{id} 0 R ");
    }
    objects.set(
        tree,
        format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} >>",
            page_ids.len()
        )
        .into_bytes(),
    );
    // The chapters, as the list a reader shows at the side.
    let outlines = objects.reserve();
    let first_item = outlines + 1;
    for (at, (title, page)) in outline.iter().enumerate() {
        let id = first_item + at;
        let prev = if at > 0 {
            format!(" /Prev {} 0 R", id - 1)
        } else {
            String::new()
        };
        let next = if at + 1 < outline.len() {
            format!(" /Next {} 0 R", id + 1)
        } else {
            String::new()
        };
        let made = objects.add(
            format!(
                "<< /Title {} /Parent {outlines} 0 R{prev}{next} /Dest [{page} 0 R /Fit] >>",
                utf16(title)
            )
            .into_bytes(),
        );
        debug_assert_eq!(made, id);
    }
    let last_item = first_item + outline.len().saturating_sub(1);
    let outline_body = if outline.is_empty() {
        "<< /Type /Outlines /Count 0 >>".to_owned()
    } else {
        format!(
            "<< /Type /Outlines /First {first_item} 0 R /Last {last_item} 0 R /Count {} >>",
            outline.len()
        )
    };
    objects.set(outlines, outline_body.into_bytes());
    objects.set(
        catalog,
        format!(
            "<< /Type /Catalog /Pages {tree} 0 R /Outlines {outlines} 0 R /PageMode /UseOutlines >>"
        )
        .into_bytes(),
    );
    let date: String = stamp
        .chars()
        .filter(char::is_ascii_digit)
        .take(14)
        .collect();
    objects.set(
        info,
        format!(
            "<< /Title {} /Author {} /Producer (Aerodash) /CreationDate (D:{date}Z) >>",
            utf16(&book.title),
            utf16(&book.author)
        )
        .into_bytes(),
    );
    let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (at, body) in objects.bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", at + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let table = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {catalog} 0 R /Info {info} 0 R >>\nstartxref\n{table}\n%%EOF\n",
            objects.bodies.len() + 1
        )
        .as_bytes(),
    );
    out
}
