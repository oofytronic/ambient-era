//! Writing a group of notes as one page.
//!
//! The group is drawn like reading it, one note after another down a single page, but the note
//! the caret is in is the real editor and the others are quiet text. Pressing in a quiet note, or
//! moving the caret past the end of the one being written, makes the next one the editor. Every
//! note is still saved as itself, by the way a note is saved, so editing here can never merge
//! two notes or lose the end of one. What cannot be done here is to select or delete across
//! the line between two notes.

use iced::widget::{column, container, mouse_area, row, space, text};
use iced::{Element, Fill, Task};

use super::group_view::thousands;
use super::{
    App, Message, Screen, Sheet, group_key, hairline, in_group, serif, tag_path, vscroll_flush,
};

/// How tall the name of a note over its writing is, and the gap between the two.
const HEAD: f32 = 44.0;
const GAP: f32 = 8.0;
/// Space above and below the line between two notes.
const SEP: f32 = 28.0;
/// How tall an empty note, and a note folded away, are.
/// The room the editor keeps under the writing, and the gap between its lines, which a quiet
/// note does not have.
const EDITOR_TAIL: f32 = 50.0;
const EMPTY: f32 = 24.0;
const FOLDED: f32 = 52.0;
/// A group with more words than this folds the notes far from the one being written, so the page
/// does not have to draw them all on every key.
const FOLD_ABOVE: usize = 120_000;
const NEAR: usize = 8;

/// A note of the group as the page shows it when it is not the one being written.
pub(super) struct Quiet {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) prose: String,
    pub(super) words: usize,
    /// How tall its writing is, `writing_width` wide.
    pub(super) height: f32,
}

impl App {
    /// Whether the page of the group in view is the one being written.
    pub(super) fn writing_group(&self) -> bool {
        self.group_edit && self.tag.is_some() && self.screen == Screen::Notes
    }

    /// Read the notes of the group again, as they are now with what has not been saved yet.
    pub(super) fn rebuild_group_quiet(&mut self) {
        let Some(tag) = self.tag.clone().filter(|_| self.group_edit) else {
            self.group_quiet.clear();
            return;
        };
        let width = self.writing_width();
        let notes: Vec<String> = self
            .group_notes(&tag)
            .iter()
            .map(|note| note.id.clone())
            .collect();
        self.group_quiet = notes
            .into_iter()
            .filter_map(|id| {
                let (body, _, title) = self.task_source(&id)?;
                let (prose, _) = ambient_cli::split_note_meta(&body);
                let height = if prose.trim().is_empty() {
                    EMPTY
                } else {
                    super::markdown::text_height(&prose, width)
                };
                Some(Quiet {
                    words: prose.split_whitespace().count(),
                    title: if title.is_empty() {
                        "Untitled".to_owned()
                    } else {
                        title
                    },
                    id,
                    prose,
                    height,
                })
            })
            .collect();
    }

    /// Whether the note at this place is folded away: the group is long, and it is far from the
    /// note being written.
    fn folded(&self, at: usize, active: usize) -> bool {
        let words: usize = self.group_quiet.iter().map(|each| each.words).sum();
        words > FOLD_ABOVE && at.abs_diff(active) > NEAR
    }

    fn active_place(&self) -> usize {
        self.selected
            .as_ref()
            .and_then(|id| self.group_quiet.iter().position(|each| each.id == *id))
            .unwrap_or(0)
    }

    /// How far down the page the note with this id begins.
    pub(super) fn group_offset(&self, id: &str) -> f32 {
        let active = self.active_place();
        let mut y = 0.0;
        for (at, each) in self.group_quiet.iter().enumerate() {
            if each.id == id {
                return y;
            }
            let body = if at == active {
                // The page does not know how tall the editor is until it is drawn. Its writing is
                // measured as it stands.
                super::markdown::text_height(&self.body.text(), self.writing_width()).max(EMPTY)
                    + EDITOR_TAIL
            } else if self.folded(at, active) {
                FOLDED
            } else {
                each.height
            };
            y += HEAD + GAP + body + SEP + 1.0 + SEP;
        }
        y
    }

    /// The scroll to bring a place `top` down the writing of the open note into view.
    pub(super) fn scroll_to_caret(&self, top: f32) -> Task<Message> {
        if !self.writing_group() {
            let y = (top - 72.0).max(0.0);
            return iced::widget::operation::scroll_to(
                iced::widget::Id::new("note-scroll"),
                iced::widget::operation::AbsoluteOffset { x: 0.0, y },
            );
        }
        let begins = self
            .selected
            .as_deref()
            .map_or(0.0, |id| self.group_offset(id));
        let y = (begins + HEAD + GAP + top - 72.0).max(0.0);
        iced::widget::operation::scroll_to(
            iced::widget::Id::new("group-scroll"),
            iced::widget::operation::AbsoluteOffset { x: 0.0, y },
        )
    }

    /// The page: a line about the group, the formatting bar, and the notes one after another.
    pub(super) fn group_page<'a>(
        &'a self,
        mut page: iced::widget::Column<'a, Message>,
    ) -> iced::widget::Column<'a, Message> {
        let ink = self.ink();
        let Some(tag) = &self.tag else {
            return page;
        };
        let name = self.group_display(&group_key(&tag_path(tag)));
        let words = self.group_words(tag);
        page = page.push(
            row![
                text(name).font(serif()).size(22).width(Fill),
                text(format!("{} words", thousands(words)))
                    .size(13)
                    .color(ink.muted),
                super::ghost_label("Done", Message::ShowGroupEdit(false)),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        );
        if self.find_open {
            page = page.push(self.find_bar());
        }
        if !self.compact() {
            page = page.push(self.format_slot());
        }
        super::markdown::set_known_links(self.known_links.clone());
        super::markdown::set_misspellings(std::sync::Arc::clone(&self.misspellings));
        let active = self.active_place();
        let mut notes = column![].width(Fill);
        for (at, each) in self.group_quiet.iter().enumerate() {
            if at > 0 {
                notes = notes.push(column![
                    space().height(SEP),
                    hairline(),
                    space().height(SEP)
                ]);
            }
            notes = notes.push(self.group_section(at, active, each));
        }
        page.push(
            vscroll_flush(notes)
                .id(iced::widget::Id::new("group-scroll"))
                .height(Fill),
        )
    }

    fn group_section<'a>(
        &'a self,
        at: usize,
        active: usize,
        each: &'a Quiet,
    ) -> Element<'a, Message> {
        let ink = self.ink();
        let head = |words: &str| -> Element<'a, Message> {
            container(text(words.to_owned()).font(serif()).size(28))
                .height(HEAD)
                .align_y(iced::alignment::Vertical::Center)
                .into()
        };
        if at == active {
            // The title is in the bar over the page on a wide window.
            let title: Element<'a, Message> = if self.compact() {
                container(
                    iced::widget::text_input("Title", &self.title_text)
                        .id(iced::widget::Id::new("note-title"))
                        .on_input(Message::TitleChanged)
                        .on_submit(Message::TitleSubmit)
                        .font(serif())
                        .size(28)
                        .padding([2.0, 0.0])
                        .style(super::title_style),
                )
                .height(HEAD)
                .align_y(iced::alignment::Vertical::Center)
                .into()
            } else {
                head(&each.title)
            };
            return column![title, self.editor_page()].spacing(GAP).into();
        }
        let body: Element<'a, Message> = if self.folded(at, active) {
            container(
                text(format!(
                    "{} words. Press to write here.",
                    thousands(each.words)
                ))
                .size(13)
                .color(ink.muted),
            )
            .height(FOLDED)
            .into()
        } else if each.prose.trim().is_empty() {
            container(text("Not written yet.").size(14).color(ink.muted))
                .height(EMPTY)
                .into()
        } else {
            super::markdown::reading(&each.prose, self.is_dark())
        };
        mouse_area(column![head(&each.title), body].spacing(GAP).width(Fill))
            .on_press(Message::GroupOpenNote(each.id.clone()))
            .into()
    }

    /// Write the group in view as one page, or go back to the note.
    pub(super) fn show_group_edit(&mut self, on: bool) -> Task<Message> {
        if !on {
            self.group_edit = false;
            self.group_quiet.clear();
            return Task::none();
        }
        let Some(tag) = self.tag.clone() else {
            self.say("Open a group first.");
            return Task::none();
        };
        let first = self.group_notes(&tag).first().map(|note| note.id.clone());
        let Some(first) = first else {
            self.say("No notes in this group yet.");
            return Task::none();
        };
        self.leave_group_view();
        self.reading = false;
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.graph_open = false;
        self.deleted_open = false;
        self.history_open = false;
        self.group_edit = true;
        if self.compact() {
            self.detail = true;
        }
        let open_here = self.selected.as_ref().is_some_and(|id| {
            self.catalog
                .iter()
                .any(|note| note.id == *id && in_group(&note.tags, &tag))
        });
        if !open_here {
            self.show_note(&first);
        }
        self.rebuild_group_quiet();
        let id = self.selected.clone().unwrap_or(first);
        self.group_arrive(&id, false)
    }

    /// Make this note of the group the one being written, with the caret at its start, or at its
    /// end when coming back from the note after it.
    pub(super) fn group_open(&mut self, id: &str, at_end: bool) -> Task<Message> {
        if self.selected.as_deref() == Some(id) {
            return super::focus_named("note-body");
        }
        self.show_note(id);
        self.rebuild_group_quiet();
        self.group_arrive(id, at_end)
    }

    fn group_arrive(&mut self, id: &str, at_end: bool) -> Task<Message> {
        let len = self.body.text().len();
        self.body.place_byte(if at_end { len } else { 0 });
        let top = if at_end {
            self.body.reveal(self.writing_width())
        } else {
            0.0
        };
        let begins = self.group_offset(id);
        let y = (begins + if at_end { HEAD + GAP + top - 72.0 } else { 0.0 }).max(0.0);
        Task::batch([
            super::focus_named("note-body"),
            iced::widget::operation::scroll_to(
                iced::widget::Id::new("group-scroll"),
                iced::widget::operation::AbsoluteOffset { x: 0.0, y },
            ),
        ])
    }

    /// Step on to the note before or after the one being written, if the group has one.
    pub(super) fn group_step(&mut self, step: isize) -> Task<Message> {
        let here = self.active_place();
        let Some(next) = here.checked_add_signed(step) else {
            return Task::none();
        };
        let Some(id) = self.group_quiet.get(next).map(|each| each.id.clone()) else {
            return Task::none();
        };
        self.group_open(&id, step < 0)
    }
}
