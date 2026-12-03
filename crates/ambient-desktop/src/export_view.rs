//! The card that says what a group or a note can be exported as.
//!
//! It is the one way out for every format, so a new format is a row here, and the same card
//! carries what a book is set with when that is chosen.

use iced::widget::{button, checkbox, column, container, row, space, text, text_input};
use iced::{Element, Fill};

use super::export::Kind;
use super::{
    App, Message, action_label, card_style, field_style, ghost_label, list_row, serif, vscroll,
};

/// What is being exported: the group in view, or the open note.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Subject {
    Group,
    Note,
}

impl App {
    /// A format to pick, and what it is for.
    fn format_row(
        &self,
        label: &'static str,
        hint: &'static str,
        kind: Kind,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        button(
            row![
                text(label).size(15).width(Fill),
                text(hint).size(12).color(ink.muted),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        )
        .width(Fill)
        .padding([8, 10])
        .on_press(Message::ExportRun(kind))
        .style(list_row(false))
        .into()
    }

    /// The card over the window: each format a group or a note can be written as, and the page
    /// of a book's settings when a PDF is chosen.
    pub(super) fn export_card(&self, subject: Subject) -> Element<'_, Message> {
        let ink = self.ink();
        let name = match subject {
            Subject::Group => self
                .tag
                .as_ref()
                .map(|tag| {
                    let shown = self.group_display(&super::group_key(&super::tag_path(tag)));
                    super::tag_path(&shown)
                        .last()
                        .map_or(shown.clone(), |last| (*last).to_owned())
                })
                .unwrap_or_default(),
            Subject::Note => self.title_text.clone(),
        };
        let name = if name.trim().is_empty() {
            "this note".to_owned()
        } else {
            name
        };
        let author = text_input("Author, for the title page and the file", &self.book.author)
            .on_input(|words| Message::BookSet(BookChange::Author(words)))
            .padding([6, 8])
            .size(13)
            .style(field_style);
        if self.export_book {
            return self.book_card(&name, subject, author);
        }
        container(
            column![
                text(format!("Export {name}")).font(serif()).size(20),
                text(
                    "Each is a file in the export folder of the notebook. None of them has a lock."
                )
                .size(12)
                .color(ink.muted),
                author,
                column![
                    self.format_row("ePub", "A book for an e-reader", Kind::Epub),
                    self.format_row("Word", "A .docx to edit or send on", Kind::Docx),
                    button(
                        row![
                            text("PDF book").size(15).width(Fill),
                            text("Pages at a printed size").size(12).color(ink.muted),
                        ]
                        .spacing(10)
                        .align_y(iced::Alignment::Center),
                    )
                    .width(Fill)
                    .padding([8, 10])
                    .on_press(Message::ExportBook(true))
                    .style(list_row(false)),
                    self.format_row("Web page", "Opens in your browser to print", Kind::Page),
                    self.format_row("Markdown", "Plain text, in order", Kind::Markdown),
                ]
                .spacing(2),
                row![ghost_label("Cancel", Message::CloseOverlays)],
            ]
            .spacing(12),
        )
        .width(Fill)
        .max_width(440)
        .padding(18)
        .style(card_style)
        .into()
    }

    /// The settings of a book on pages: the size it is printed at, the size of the text, and how
    /// the edges and the heads look.
    fn book_card<'a>(
        &'a self,
        name: &str,
        subject: Subject,
        author: iced::widget::TextInput<'a, Message>,
    ) -> Element<'a, Message> {
        let ink = self.ink();
        let mut sizes = column![].spacing(2);
        for trim in super::export::trims() {
            let chosen = self.book.trim == trim.key;
            sizes = sizes.push(
                button(
                    row![
                        text(trim.name).size(14).width(Fill),
                        text(trim.note).size(11).color(ink.muted),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
                )
                .width(Fill)
                .padding([5, 8])
                .on_press(Message::BookSet(BookChange::Trim(trim.key.to_owned())))
                .style(list_row(chosen)),
            );
        }
        let mut points = row![text("Text size").size(13).color(ink.muted).width(Fill)].spacing(4);
        for size in [10.0_f32, 10.5, 11.0, 12.0] {
            points = points.push(
                button(text(format!("{size}")).size(13))
                    .padding([4, 10])
                    .on_press(Message::BookSet(BookChange::Size(size)))
                    .style(list_row((self.book.size - size).abs() < 0.01)),
            );
        }
        let toggle = |label: &'static str, on: bool, make: fn(bool) -> BookChange| {
            checkbox(on)
                .label(label)
                .size(16)
                .text_size(13)
                .on_toggle(move |now| Message::BookSet(make(now)))
        };
        container(
            column![
                row![
                    ghost_label("\u{2039} Formats", Message::ExportBook(false)),
                    space().width(Fill),
                ],
                text(format!("{name} as a PDF book")).font(serif()).size(20),
                author,
                vscroll(sizes).height(190),
                points.align_y(iced::Alignment::Center),
                toggle(
                    "Straight right edge",
                    self.book.justify,
                    BookChange::Justify
                ),
                toggle(
                    "The book's name or the chapter's at the head of a page",
                    self.book.heads,
                    BookChange::Heads
                ),
                toggle(
                    "Leave a bleed round each page, for a picture to the edge",
                    self.book.bleed,
                    BookChange::Bleed
                ),
                row![
                    ghost_label("Cancel", Message::CloseOverlays),
                    ghost_label("Preview the pages", Message::PreviewOpen(subject)),
                    space().width(Fill),
                    action_label("Make the PDF", Message::ExportRun(Kind::Pdf)),
                ]
                .align_y(iced::Alignment::Center),
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(520)
        .padding(18)
        .style(card_style)
        .into()
    }
}

/// A change to what a book is made with.
#[derive(Clone, Debug)]
pub(super) enum BookChange {
    Author(String),
    Trim(String),
    Size(f32),
    Justify(bool),
    Heads(bool),
    Bleed(bool),
}
