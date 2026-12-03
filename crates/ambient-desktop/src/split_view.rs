//! A second note beside the one being written, to read while writing.
//!
//! It is a reference, not a second editor: the note beside is shown quietly, as it is when a
//! group is read, and scrolls on its own. Swap puts it in the editor and the note that was being
//! written beside it. Nothing about it is kept.

use iced::widget::{column, container, row, text};
use iced::{Element, Fill};

use super::{App, Message, hairline, hairline_v, markdown, serif, vscroll};

/// How wide the page has to be for two notes to sit side by side, a half each.
const SPLIT_MIN: f32 = 800.0;
/// The room between the two.
pub(super) const SPLIT_GAP: f32 = 16.0;

/// The note beside, as the page shows it.
pub(super) struct Beside {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) prose: String,
}

impl App {
    /// Whether a note is beside the one being written, and there is room for it.
    pub(super) fn split_open(&self) -> bool {
        self.reference.is_some()
            && !self.compact()
            && self.pane_inner() >= SPLIT_MIN
            && self.screen == super::Screen::Notes
            && self.editing_note()
            && !self.reading
            && !self.group_edit
    }

    /// Read the note beside again, as it is now with what has not been saved yet.
    pub(super) fn refresh_beside(&mut self) {
        let Some(id) = self.reference.clone() else {
            self.beside = None;
            return;
        };
        if self.selected.as_deref() == Some(id.as_str()) {
            self.reference = None;
            self.beside = None;
            return;
        }
        self.beside = self.task_source(&id).map(|(body, _, title)| {
            let (prose, _) = ambient_cli::split_note_meta(&body);
            Beside {
                title: if title.is_empty() {
                    "Untitled".to_owned()
                } else {
                    title
                },
                id,
                prose,
            }
        });
        if self.beside.is_none() {
            self.reference = None;
        }
    }

    /// Open a note beside the one being written.
    pub(super) fn open_beside(&mut self, id: &str) {
        if self.compact() || self.pane_inner() < SPLIT_MIN {
            self.say("There is not room beside the note. Make the window wider.");
            return;
        }
        if self.selected.as_deref() == Some(id) {
            self.say("That is the note being written.");
            return;
        }
        self.reference = Some(id.to_owned());
        self.refresh_beside();
        if self.beside.is_none() {
            self.say("That note is not here.");
            return;
        }
        self.screen = super::Screen::Notes;
        self.sheet = super::Sheet::None;
        self.graph_open = false;
        self.deleted_open = false;
        self.history_open = false;
    }

    /// The note beside takes the place of the one being written, and that one goes beside.
    pub(super) fn swap_beside(&mut self) {
        let (Some(beside), Some(here)) = (
            self.beside.as_ref().map(|each| each.id.clone()),
            self.selected.clone(),
        ) else {
            return;
        };
        self.show_note(&beside);
        self.reference = Some(here);
        self.refresh_beside();
    }

    /// The pane for the note beside: its name, Swap and Close, and its writing, which scrolls.
    pub(super) fn beside_pane(&self) -> Element<'_, Message> {
        let Some(each) = &self.beside else {
            return container(text("")).into();
        };
        let ink = self.ink();
        markdown::set_known_links(self.known_links.clone());
        let words: usize = each.prose.split_whitespace().count();
        let body: Element<'_, Message> = if each.prose.trim().is_empty() {
            text("Not written yet.").size(14).color(ink.muted).into()
        } else {
            markdown::reading(&each.prose, self.is_dark())
        };
        column![
            row![
                text(each.title.clone()).font(serif()).size(22).width(Fill),
                text(format!("{words} words")).size(12).color(ink.muted),
                super::ghost_label("Swap", Message::SwapBeside),
                super::ghost_label("Close", Message::CloseBeside),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
            hairline(),
            vscroll(body)
                .id(iced::widget::Id::new("beside-scroll"))
                .height(Fill)
                .width(Fill),
        ]
        .spacing(10)
        .width(Fill)
        .height(Fill)
        .into()
    }

    /// The writing and the note beside it, a half of the page each.
    pub(super) fn with_beside<'a>(&'a self, writing: Element<'a, Message>) -> Element<'a, Message> {
        row![
            container(writing).width(Fill).height(Fill),
            hairline_v(),
            container(self.beside_pane())
                .width(Fill)
                .height(Fill)
                .padding(iced::Padding {
                    left: SPLIT_GAP,
                    ..iced::Padding::ZERO
                }),
        ]
        .spacing(SPLIT_GAP)
        .width(Fill)
        .height(Fill)
        .into()
    }
}
