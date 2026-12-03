//! The card that says what a group or a note can be exported as.
//!
//! It is the one way out for every format, so a new format is a row here, and the same card
//! carries what a book is set with when that is chosen.

use iced::widget::{button, column, container, row, text};
use iced::{Element, Fill};

use super::export::Kind;
use super::{App, Message, card_style, ghost_label, list_row, serif};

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

    /// The card over the window: each format a group or a note can be written as.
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
        container(
            column![
                text(format!("Export {name}")).font(serif()).size(20),
                text(
                    "Each is a file in the export folder of the notebook. None of them has a lock."
                )
                .size(12)
                .color(ink.muted),
                column![
                    self.format_row("ePub", "A book for an e-reader", Kind::Epub),
                    self.format_row("Word", "A .docx to edit or send on", Kind::Docx),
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
}
