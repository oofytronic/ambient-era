//! Reference entries in the window: the index, the card that shows when a name is pointed at,
//! and the form that adds and revises an entry without writing its Markdown by hand.
//!
//! The format and the reading of it are in [`crate::entries`].

use std::collections::BTreeSet;
use std::sync::Arc;

use iced::widget::{button, column, container, row, text, text_input};
use iced::{Element, Fill, Task};

use super::entries::{self, Entry};
use super::{
    App, Burst, Message, action_label, card_style, field_style, ghost_label, hairline, list_row,
    markdown, serif,
};

/// What the form shows for the entry at the caret while it is being typed in. Typing a comma or
/// a space must not be taken back by reading the text again, so the typed words are kept here
/// until the text no longer matches what was last written.
#[derive(Clone, Debug, Default)]
pub(super) struct EntryDraft {
    /// The heading's line, and its name when the draft was made.
    pub line: usize,
    pub name: String,
    pub aliases: String,
    pub fields: Vec<(String, String)>,
    /// What was last written to the note from this draft.
    pub written: (Vec<String>, Vec<(String, String)>),
}

/// The aliases of a typed line: split at commas, trimmed, none empty.
fn split_aliases(typed: &str) -> Vec<String> {
    typed
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

impl App {
    /// A note was left behind: it has no synopsis, it is no list, and nothing of its entries stays on
    /// screen.
    pub(super) fn drop_entries(&mut self) {
        self.synopsis.clear();
        self.is_list = false;
        self.entries.clear();
        self.entry_hover = None;
        self.entry_draft = None;
    }

    /// Read every reference list again: the notes marked as lists, and the open one as it is now.
    pub(super) fn refresh_entries(&mut self) {
        let lists: Vec<String> = self
            .catalog
            .iter()
            .filter(|note| note.entries)
            .map(|note| note.id.clone())
            .chain(self.selected.iter().filter(|_| self.is_list).cloned())
            .collect();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut index = Vec::new();
        for id in lists {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some((body, _, _)) = self.task_source(&id) else {
                continue;
            };
            // The open note is read as it is in the editor, which has no hidden lines.
            let prose = if self.selected.as_deref() == Some(id.as_str()) {
                body
            } else {
                ambient_cli::split_note_meta(&body).0
            };
            index.extend(entries::parse(&prose, &id));
        }
        self.entries = index;
        self.refresh_entry_words();
    }

    /// The words the open note shows entries for: those of the lists that apply to it. A note that
    /// is itself a list shows none, so its own page is not full of underlines.
    pub(super) fn refresh_entry_words(&mut self) {
        let applying = self.entries_for_note();
        let words = if self.is_list {
            BTreeSet::new()
        } else {
            entries::word_set(applying)
        };
        self.entry_words = Arc::new(words);
        markdown::set_entry_words(Arc::clone(&self.entry_words));
    }

    /// The entries of the lists that apply to the open note.
    fn entries_for_note(&self) -> Vec<&Entry> {
        self.entries
            .iter()
            .filter(|entry| {
                self.catalog
                    .iter()
                    .find(|note| note.id == entry.list)
                    .is_none_or(|list| entries::applies(&list.tags, &self.tags))
            })
            .collect()
    }

    /// The entries a word brings up in the open note, at most three.
    pub(super) fn entries_named(&self, word: &str) -> Vec<&Entry> {
        self.entries_for_note()
            .into_iter()
            .filter(|entry| entry.words().iter().any(|have| have == word))
            .take(3)
            .collect()
    }

    /// The card over the writing for the name the pointer is on.
    pub(super) fn entry_layer(&self) -> Option<Element<'_, Message>> {
        let (word, at) = self.entry_hover.as_ref()?;
        let found = self.entries_named(word);
        if found.is_empty() {
            return None;
        }
        let ink = self.ink();
        let mut cards = column![].spacing(10).width(Fill);
        for (index, entry) in found.iter().enumerate() {
            if index > 0 {
                cards = cards.push(hairline());
            }
            let mut card = column![text(entry.name.clone()).font(serif()).size(17)].spacing(4);
            if !entry.aliases.is_empty() {
                card = card.push(
                    text(format!("Also {}", entry.aliases.join(", ")))
                        .size(12)
                        .color(ink.muted),
                );
            }
            for (key, value) in &entry.fields {
                card = card.push(
                    row![
                        text(key.clone()).size(12).color(ink.muted).width(84),
                        text(value.clone()).size(13).width(Fill),
                    ]
                    .spacing(8),
                );
            }
            if !entry.body.is_empty() {
                let mut body: String = entry.body.chars().take(500).collect();
                if body.len() < entry.body.len() {
                    body.push('…');
                }
                card = card.push(text(body).size(13));
            }
            cards = cards.push(card);
        }
        let (wide, high) = (self.size.width, self.size.height);
        let x = (at.x + 14.0).min(wide - 336.0).max(8.0);
        let y = (at.y + 22.0).min(high - 160.0).max(8.0);
        Some(
            container(
                container(cards)
                    .width(320)
                    .max_height(high - 24.0)
                    .padding(12)
                    .clip(true)
                    .style(card_style),
            )
            .width(Fill)
            .height(Fill)
            .padding(iced::Padding {
                left: x,
                top: y,
                ..iced::Padding::ZERO
            })
            .into(),
        )
    }

    /// The panel's part for reference lists: the switch that makes the open note a list, and, when
    /// the caret is in an entry of one, the form to revise it.
    pub(super) fn entry_panel(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut panel = column![
            text("REFERENCE LIST").size(11).color(ink.muted),
            text(
                "Headings in a list are entries. A name in another note, shown underlined, \
                 brings its entry up when pointed at."
            )
            .size(12)
            .color(ink.muted),
            button(
                text(if self.is_list {
                    "This note is a reference list"
                } else {
                    "Make this note a reference list"
                })
                .size(13)
            )
            .padding([5, 10])
            .on_press(Message::ToggleReferenceList)
            .style(list_row(self.is_list)),
        ]
        .spacing(6)
        .padding([0, 8]);
        if self.is_list {
            panel = panel.push(self.entry_form());
        }
        panel.into()
    }

    /// The form for the entry the caret is in, and the field for a new one.
    fn entry_form(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let prose = self.body.text();
        let id = self.selected.clone().unwrap_or_default();
        let found = entries::parse(&prose, &id);
        let line = markdown::line_index(&prose, self.body.caret_byte());
        let mut form = column![].spacing(6);
        match entries::entry_at_line(&found, line) {
            Some(entry) => {
                let (aliases, fields) = match &self.entry_draft {
                    Some(draft)
                        if draft.line == entry.line
                            && draft.name == entry.name
                            && draft.written == (entry.aliases.clone(), entry.fields.clone()) =>
                    {
                        (draft.aliases.clone(), draft.fields.clone())
                    }
                    _ => (entry.aliases.join(", "), entry.fields.clone()),
                };
                form = form.push(text("ENTRY").size(11).color(ink.muted));
                form = form.push(
                    text_input("Name", &entry.name)
                        .on_input(Message::EntryName)
                        .padding([6, 8])
                        .size(13)
                        .style(field_style),
                );
                form = form.push(
                    text("Other words for it, with commas")
                        .size(11)
                        .color(ink.muted),
                );
                form = form.push(
                    text_input("Maya, Chen", &aliases)
                        .on_input(Message::EntryAliases)
                        .padding([6, 8])
                        .size(13)
                        .style(field_style),
                );
                for (at, (key, value)) in fields.iter().enumerate() {
                    form = form.push(
                        row![
                            text_input("Field", key)
                                .on_input(move |typed| Message::EntryFieldKey(at, typed))
                                .padding([6, 8])
                                .size(13)
                                .width(Fill)
                                .style(field_style),
                            text_input("Value", value)
                                .on_input(move |typed| Message::EntryFieldValue(at, typed))
                                .padding([6, 8])
                                .size(13)
                                .width(Fill)
                                .style(field_style),
                            ghost_label("×", Message::EntryRemoveField(at)),
                        ]
                        .spacing(4)
                        .align_y(iced::Alignment::Center),
                    );
                }
                form = form.push(ghost_label("Add a field", Message::EntryAddField));
            }
            None => {
                form = form.push(
                    text("Put the caret under a heading to revise its entry, or add one.")
                        .size(12)
                        .color(ink.muted),
                );
            }
        }
        form = form.push(hairline());
        form = form.push(
            row![
                text_input("A new entry", &self.entry_new)
                    .on_input(Message::EntryNewDraft)
                    .on_submit(Message::EntryNew)
                    .padding([6, 8])
                    .size(13)
                    .width(Fill)
                    .style(field_style),
                action_label("Add", Message::EntryNew),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        );
        form.into()
    }

    /// Change the entry the caret is in by a form edit, and write it back as Markdown. The caret
    /// and the typed words stay where they are.
    pub(super) fn entry_edit(&mut self, change: impl FnOnce(&mut EntryDraft)) -> Task<Message> {
        let prose = self.body.text();
        let id = self.selected.clone().unwrap_or_default();
        let found = entries::parse(&prose, &id);
        let line = markdown::line_index(&prose, self.body.caret_byte());
        let Some(entry) = entries::entry_at_line(&found, line) else {
            return Task::none();
        };
        let mut draft = match &self.entry_draft {
            Some(draft)
                if draft.line == entry.line
                    && draft.name == entry.name
                    && draft.written == (entry.aliases.clone(), entry.fields.clone()) =>
            {
                draft.clone()
            }
            _ => EntryDraft {
                line: entry.line,
                name: entry.name.clone(),
                aliases: entry.aliases.join(", "),
                fields: entry.fields.clone(),
                written: (entry.aliases.clone(), entry.fields.clone()),
            },
        };
        let renamed_from = draft.name.clone();
        change(&mut draft);
        let aliases = split_aliases(&draft.aliases);
        let Some(mut next) = entries::set_fields(&prose, entry.line, &aliases, &draft.fields)
        else {
            return Task::none();
        };
        if draft.name != renamed_from
            && let Some(renamed) = entries::rename(&next, entry.line, &draft.name)
        {
            next = renamed;
        }
        // What a read of the text will give back, to tell later whether the text was edited by
        // hand and the draft is out of date.
        let after = entries::parse(&next, &id);
        draft.written = after
            .iter()
            .find(|each| each.line == entry.line)
            .map(|each| (each.aliases.clone(), each.fields.clone()))
            .unwrap_or_default();
        if let Some(each) = after.iter().find(|each| each.line == entry.line) {
            draft.name.clone_from(&each.name);
        }
        let caret = self.body.caret_byte();
        self.revise(Burst::Type, |app| {
            app.body.load(&next);
            app.body.place_byte(caret.min(next.len()));
            true
        });
        self.entry_draft = Some(draft);
        self.refresh_entries();
        Task::none()
    }

    /// Add an entry with this name to the end of the open list, and put the caret under it.
    pub(super) fn entry_new(&mut self) -> Task<Message> {
        let Some((next, line)) = entries::add(&self.body.text(), &self.entry_new) else {
            self.say("Write the entry's name first.");
            return Task::none();
        };
        self.entry_new.clear();
        self.revise(Burst::Break, |app| {
            app.body.load(&next);
            app.body.place_line(line);
            true
        });
        self.refresh_entries();
        self.note_follow(true)
    }

    /// Make the open note a reference list, or a plain note again. Its entries are kept as text.
    pub(super) fn toggle_reference_list(&mut self) {
        self.is_list = !self.is_list;
        self.entry_draft = None;
        self.arm_pause();
        self.refresh_entries();
        self.say(if self.is_list {
            "This note is a reference list. Its headings are entries."
        } else {
            "This note is a plain note again."
        });
    }

    /// Make an entry from words picked in a note, in the first list that applies to it. The list
    /// is opened with the caret on the new entry so its fields can be filled in.
    pub(super) fn entry_from_words(&mut self, words: &str) -> Task<Message> {
        let name = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(list) = self
            .catalog
            .iter()
            .find(|note| note.entries && entries::applies(&note.tags, &self.tags))
            .map(|note| note.id.clone())
        else {
            self.say("There is no reference list for this note. Make one in the panel first.");
            return Task::none();
        };
        let Some((body, _, title)) = self.task_source(&list) else {
            return Task::none();
        };
        let (prose, meta) = ambient_cli::split_note_meta(&body);
        let Some((next, line)) = entries::add(&prose, &name) else {
            return Task::none();
        };
        let sealed = ambient_cli::join_meta(&next, &meta);
        let saved = self.put_note_text(&list, &title, &sealed);
        let opened = self.update(Message::OpenAt { id: list, line });
        self.refresh_entries();
        Task::batch([saved, opened])
    }
}
