//! A book's pages on the screen before they are made: a spread at a time, laid out by the same
//! code that sets the PDF, so what is seen is what is printed.
//!
//! Each word is drawn where the layout put it, which is also where the PDF puts it. The fonts the
//! window shows are the fonts the book is set in, so the lines break in the same places and the
//! gaps in a justified line are the same.

use std::sync::Arc;

use iced::widget::canvas::{self, Canvas};
use iced::widget::{column, container, row, space, text};
use iced::{Color, Element, Fill, Point, Size, Theme};

use super::export::book::Setup;
use super::export::font::{Fonts, Style};
use super::export::layout::{Mark, Page, words_of};
use super::export_view::Subject;
use super::{App, Message, action_label, ghost_label, serif};

/// The pages of a book, laid out for looking at.
pub(super) struct Preview {
    pub pages: Arc<Vec<Page>>,
    pub setup: Setup,
    pub fonts: Arc<Fonts>,
    /// Which two pages are showing: 0 is the first page alone on the right, then each facing pair.
    pub spread: usize,
    /// What it was made from, so it can be made again when a setting changes.
    pub subject: Subject,
    pub name: String,
}

impl Preview {
    /// How many spreads the book has.
    pub(super) fn spreads(&self) -> usize {
        self.pages.len() / 2 + 1
    }

    /// The pages of a spread: the one on the left, if there is one, and the one on the right.
    fn sides(&self, spread: usize) -> (Option<usize>, Option<usize>) {
        let count = self.pages.len();
        if spread == 0 {
            return (None, (count > 0).then_some(0));
        }
        let left = spread * 2 - 1;
        let right = spread * 2;
        (
            (left < count).then_some(left),
            (right < count).then_some(right),
        )
    }

    /// What to call a spread: the numbers of its pages, or where it is in the front of the book.
    pub(super) fn label(&self) -> String {
        let (left, right) = self.sides(self.spread);
        let say = |at: Option<usize>| {
            at.and_then(|at| self.pages.get(at)).map(|page| {
                page.number
                    .map_or_else(|| "\u{2013}".to_owned(), |n| n.to_string())
            })
        };
        match (say(left), say(right)) {
            (Some(l), Some(r)) => format!("Pages {l} and {r}"),
            (None, Some(r)) => format!("Page {r}"),
            (Some(l), None) => format!("Page {l}"),
            (None, None) => String::new(),
        }
    }
}

/// The face the window draws a style in.
fn font_of(style: Style) -> iced::Font {
    if style.code {
        return super::sans();
    }
    iced::Font {
        weight: if style.bold {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Normal
        },
        style: if style.italic {
            iced::font::Style::Italic
        } else {
            iced::font::Style::Normal
        },
        ..super::serif()
    }
}

/// The canvas a spread is drawn on.
struct Spread {
    pages: Arc<Vec<Page>>,
    setup: Setup,
    fonts: Arc<Fonts>,
    left: Option<usize>,
    right: Option<usize>,
}

impl Spread {
    fn page(
        &self,
        frame: &mut canvas::Frame,
        at: Option<usize>,
        origin: Point,
        scale: f32,
        paper: Color,
    ) {
        let size = Size::new(self.setup.width * scale, self.setup.height * scale);
        let Some(page) = at.and_then(|at| self.pages.get(at)) else {
            return;
        };
        frame.fill_rectangle(origin, size, paper);
        frame.stroke(
            &canvas::Path::rectangle(origin, size),
            canvas::Stroke::default()
                .with_width(1.0)
                .with_color(Color::from_rgb(0.7, 0.7, 0.7)),
        );
        for mark in &page.marks {
            match mark {
                Mark::Fill { x, y, w, h, color } => frame.fill_rectangle(
                    Point::new(origin.x + x * scale, origin.y + y * scale),
                    Size::new(w * scale, (h * scale).max(0.6)),
                    Color::from_rgb(color[0], color[1], color[2]),
                ),
                Mark::Picture { name, x, y, w, h } => {
                    let corner = Point::new(origin.x + x * scale, origin.y + y * scale);
                    let area = Size::new(w * scale, h * scale);
                    frame.fill_rectangle(corner, area, Color::from_rgb(0.86, 0.86, 0.88));
                    frame.fill_text(canvas::Text {
                        content: name.clone(),
                        position: Point::new(corner.x + 6.0, corner.y + 6.0),
                        color: Color::from_rgb(0.4, 0.4, 0.45),
                        size: iced::Pixels((10.0 * scale).clamp(8.0, 14.0)),
                        ..canvas::Text::default()
                    });
                }
                Mark::Text { y, size, .. } => {
                    for word in words_of(mark, &self.fonts) {
                        frame.fill_text(canvas::Text {
                            content: word.text,
                            // The baseline is where the layout says, and the box is put above it.
                            position: Point::new(
                                origin.x + word.x * scale,
                                origin.y + (y - size * 0.82) * scale,
                            ),
                            color: Color::BLACK,
                            size: iced::Pixels(size * scale),
                            line_height: iced::widget::text::LineHeight::Relative(1.0),
                            font: font_of(word.style),
                            ..canvas::Text::default()
                        });
                    }
                }
                Mark::Link { .. } => {}
            }
        }
    }
}

impl canvas::Program<Message> for Spread {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let pad = 16.0;
        let scale = ((bounds.width - 2.0 * pad) / (2.0 * self.setup.width))
            .min((bounds.height - 2.0 * pad) / self.setup.height)
            .max(0.05);
        let (w, h) = (self.setup.width * scale, self.setup.height * scale);
        let top = (bounds.height - h) / 2.0;
        let middle = bounds.width / 2.0;
        let paper = Color::from_rgb(0.99, 0.985, 0.97);
        self.page(
            &mut frame,
            self.left,
            Point::new(middle - w, top),
            scale,
            paper,
        );
        self.page(
            &mut frame,
            self.right,
            Point::new(middle, top),
            scale,
            paper,
        );
        // The fold, where the two pages meet.
        frame.fill_rectangle(
            Point::new(middle - 1.0, top),
            Size::new(2.0, h),
            Color::from_rgba(0.0, 0.0, 0.0, 0.18),
        );
        vec![frame.into_geometry()]
    }
}

impl App {
    /// The pieces of what the Export card was opened for, as a book is made of them.
    fn book_source(&self, subject: Subject) -> Option<(String, Vec<super::export::Piece>, bool)> {
        match subject {
            Subject::Group => {
                let group = self.tag.clone()?;
                let pieces: Vec<super::export::Piece> = self
                    .group_chapters(&group)
                    .into_iter()
                    .map(|chapter| super::export::Piece {
                        title: chapter.name,
                        body: chapter.body,
                    })
                    .collect();
                let shown = self.group_display(&super::group_key(&super::tag_path(&group)));
                let name = super::tag_path(&shown)
                    .last()
                    .map_or_else(|| shown.clone(), |last| (*last).to_owned());
                Some((name, pieces, true))
            }
            Subject::Note => {
                let title = self.title_text.clone();
                let name = if title.trim().is_empty() {
                    "note".to_owned()
                } else {
                    title.clone()
                };
                let pieces = vec![super::export::Piece {
                    title,
                    body: self.body.text(),
                }];
                Some((name, pieces, false))
            }
        }
    }

    /// Lay the book out as it is set now, and show its first pages.
    pub(super) fn open_preview(&mut self, subject: Subject) {
        let Some((name, pieces, group)) = self.book_source(subject) else {
            return;
        };
        if pieces.is_empty() {
            self.say("Nothing here to make a book of.");
            return;
        }
        let Some(fonts) = Fonts::shipped() else {
            self.say("The fonts could not be read.");
            return;
        };
        let options = self.book_options();
        let made = super::export::book::book_of(&name, &pieces, group, &options.author);
        let dir = self.dir.clone();
        let sizes = |file: &str| {
            let plain =
                !file.is_empty() && !file.contains(['/', '\\', ':']) && !file.starts_with('.');
            plain
                .then(|| std::fs::read(dir.join("note-files").join(file)).ok())
                .flatten()
                .and_then(|bytes| super::export::picture_size(&bytes))
        };
        let (setup, pages) = super::export::set_pages(&made, &options, &fonts, &sizes);
        let spread = self.preview.as_ref().map_or(0, |held| held.spread);
        let mut preview = Preview {
            pages: Arc::new(pages),
            setup,
            fonts: Arc::new(fonts),
            spread: 0,
            subject,
            name,
        };
        preview.spread = spread.min(preview.spreads().saturating_sub(1));
        self.preview = Some(preview);
        self.screen = super::Screen::Notes;
        self.sheet = super::Sheet::None;
        self.graph_open = false;
        self.deleted_open = false;
        self.history_open = false;
        self.export_open = None;
        if self.compact() {
            self.detail = true;
        }
    }

    /// The preview of a book: its name, how many pages, the spread, and buttons to turn it.
    pub(super) fn preview_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let Some(preview) = &self.preview else {
            return space().into();
        };
        let trim = super::export::trim_of(&self.book.trim);
        let head = row![
            column![
                text(preview.name.clone()).font(serif()).size(22),
                text(format!(
                    "{} \u{00B7} {} pages \u{00B7} {} {}",
                    trim.name,
                    preview.pages.len(),
                    self.book.size,
                    "pt"
                ))
                .size(12)
                .color(ink.muted),
            ]
            .spacing(2)
            .width(Fill),
            ghost_label("Settings", Message::ExportOpen(preview.subject)),
            ghost_label("Close", Message::PreviewClose),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);
        let (left, right) = preview.sides(preview.spread);
        let turn = row![
            ghost_label("\u{2039} Back", Message::PreviewStep(-1)),
            text(preview.label()).size(13).color(ink.muted),
            ghost_label("Next \u{203A}", Message::PreviewStep(1)),
            space().width(Fill),
            action_label("Make the PDF", Message::ExportRun(super::export::Kind::Pdf)),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);
        let view = Spread {
            pages: Arc::clone(&preview.pages),
            setup: preview.setup,
            fonts: Arc::clone(&preview.fonts),
            left,
            right,
        };
        column![
            head,
            container(Canvas::new(view).width(Fill).height(Fill))
                .width(Fill)
                .height(Fill),
            turn,
        ]
        .spacing(10)
        .width(Fill)
        .height(Fill)
        .into()
    }
}
