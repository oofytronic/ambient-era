//! Research: files kept with a group, beside its notes, that are not the writing.
//!
//! A reference photograph, a map, an article saved as text. They are copied into the notebook
//! folder, listed under the group, opened with the system's own program, and text can be read
//! in the window. Which files belong to which group is kept on this computer, like the order of
//! notes set by hand. It is not a note and it is not a record: nothing is sealed or sent, so a
//! second computer does not have these files. A backup of the folder carries them.

use std::collections::BTreeMap;
use std::path::Path;

use iced::widget::{column, container, row, space, text};
use iced::{Element, Fill};

use super::{
    App, Message, action_label, card_style, danger_label, files, ghost_label, ghost_label_owned,
    group_key, tag_path, vscroll,
};

/// One file kept for a group: the name it is stored under, and the name it is shown by.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Item {
    pub stored: String,
    pub name: String,
}

/// A line of the file is tab-separated, so a tab or a line break in a name is a space.
fn tidy(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

pub(super) fn load(dir: &Path) -> BTreeMap<String, Vec<Item>> {
    let mut found: BTreeMap<String, Vec<Item>> = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join("research-list")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let mut parts = line.splitn(3, '\t');
        if let (Some(group), Some(stored), Some(name)) = (parts.next(), parts.next(), parts.next())
            && !group.is_empty()
            && !stored.is_empty()
        {
            found.entry(group.to_owned()).or_default().push(Item {
                stored: stored.to_owned(),
                name: name.to_owned(),
            });
        }
    }
    found
}

pub(super) fn store(dir: &Path, all: &BTreeMap<String, Vec<Item>>) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (group, items) in all {
        for item in items {
            for part in [tidy(group), tidy(&item.stored), tidy(&item.name)] {
                text.push_str(&part);
                text.push('\t');
            }
            text.pop();
            text.push('\n');
        }
    }
    std::fs::write(dir.join("research-list"), text)
        .map_err(|_| "could not write the research list".to_owned())
}

/// A size as people read it: bytes, KB, or MB.
fn size_words(bytes: u64) -> String {
    if bytes < 1_000 {
        format!("{bytes} bytes")
    } else if bytes < 1_000_000 {
        format!("{} KB", bytes / 1_000)
    } else {
        format!("{} MB", bytes / 1_000_000)
    }
}

impl App {
    fn research_key(&self) -> Option<String> {
        self.tag.as_ref().map(|tag| group_key(&tag_path(tag)))
    }

    /// The files kept for the group in view.
    pub(super) fn research_here(&self) -> &[Item] {
        self.research_key()
            .and_then(|key| self.research.get(&key))
            .map_or(&[][..], Vec::as_slice)
    }

    /// Ask for a file to keep with the group in view.
    pub(super) fn pick_research(&mut self) -> iced::Task<Message> {
        if self.tag.is_none() {
            self.say("Open a group first.");
            return iced::Task::none();
        }
        iced::Task::perform(
            async {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(files::choose());
                });
                rx.recv()
                    .unwrap_or_else(|_| Err("No file chosen.".to_owned()))
            },
            Message::ResearchPicked,
        )
    }

    /// Copy the chosen file in and list it under the group.
    pub(super) fn add_research(&mut self, path: &Path) {
        let Some(key) = self.research_key() else {
            return;
        };
        match files::store_research(&self.dir, path) {
            Ok((stored, name)) => {
                self.research
                    .entry(key)
                    .or_default()
                    .push(Item { stored, name });
                if let Err(err) = store(&self.dir, &self.research) {
                    self.say(&err);
                } else {
                    self.say("Kept with this group, on this computer.");
                }
            }
            Err(err) => self.say(&err),
        }
    }

    /// Open a research file with the system's own program.
    pub(super) fn open_research(&mut self, stored: &str) {
        match files::research_path(&self.dir, stored) {
            Some(path) => {
                if let Err(err) = files::open_with_system(&path) {
                    self.say(&err);
                }
            }
            None => self.say("That file is not there any more."),
        }
    }

    /// Read a text file in the window.
    pub(super) fn read_research(&mut self, stored: &str) {
        let name = self
            .research_here()
            .iter()
            .find(|item| item.stored == stored)
            .map(|item| item.name.clone());
        let words =
            files::research_path(&self.dir, stored).and_then(|path| files::read_text(&path));
        match (name, words) {
            (Some(name), Some(words)) => self.research_read = Some((name, words)),
            _ => self.say("That file cannot be read as text here. Open it instead."),
        }
    }

    /// Take a file off the group and delete the copy kept here. The original is not touched.
    pub(super) fn remove_research(&mut self, stored: &str) {
        let Some(key) = self.research_key() else {
            return;
        };
        self.research_confirm = None;
        if let Some(items) = self.research.get_mut(&key) {
            items.retain(|item| item.stored != stored);
            if items.is_empty() {
                self.research.remove(&key);
            }
        }
        if let Some(path) = files::research_path(&self.dir, stored) {
            let _ = std::fs::remove_file(path);
        }
        if let Err(err) = store(&self.dir, &self.research) {
            self.say(&err);
        }
    }

    /// The research page of the group in view: its files, with what can be done to each.
    pub(super) fn research_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        if let Some((name, words)) = &self.research_read {
            return column![
                row![
                    iced::widget::text(name.clone())
                        .font(super::serif())
                        .size(20)
                        .width(Fill),
                    ghost_label("Back to the files", Message::CloseResearch),
                ]
                .align_y(iced::Alignment::Center),
                vscroll(iced::widget::text(words.clone()).size(14)).height(Fill),
            ]
            .spacing(10)
            .into();
        }
        let items = self.research_here();
        let mut list = column![].spacing(8).width(Fill);
        if items.is_empty() {
            list = list.push(
                text("No files kept with this group yet. A photograph, a map, an article saved as text: add it here and it stays beside the notes.")
                    .size(14)
                    .color(ink.muted),
            );
        }
        for item in items {
            list = list.push(self.research_row(item));
        }
        column![
            row![
                text("Kept on this computer. A second computer does not get these files.")
                    .size(12)
                    .color(ink.muted)
                    .width(Fill),
                action_label("Add a file", Message::AddResearch),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
            vscroll(list).height(Fill).width(Fill),
        ]
        .spacing(10)
        .into()
    }

    fn research_row(&self, item: &Item) -> Element<'_, Message> {
        let ink = self.ink();
        let path = files::research_path(&self.dir, &item.stored);
        let (kind, readable) = files::research_kind(&item.name);
        let size = path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map_or_else(|| "missing".to_owned(), |meta| size_words(meta.len()));
        let mut actions = row![ghost_label_owned(
            "Open".to_owned(),
            Message::OpenResearch(item.stored.clone())
        )]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        if readable {
            actions = actions.push(ghost_label_owned(
                "Read".to_owned(),
                Message::ReadResearch(item.stored.clone()),
            ));
        }
        actions = if self.research_confirm.as_deref() == Some(item.stored.as_str()) {
            actions
                .push(danger_label(
                    "Delete the copy",
                    Message::RemoveResearch(item.stored.clone()),
                ))
                .push(ghost_label("Keep it", Message::AskRemoveResearch(None)))
        } else {
            actions.push(ghost_label_owned(
                "Remove".to_owned(),
                Message::AskRemoveResearch(Some(item.stored.clone())),
            ))
        };
        container(
            row![
                column![
                    text(item.name.clone()).size(16),
                    text(format!("{kind} · {size}")).size(12).color(ink.muted),
                ]
                .spacing(2)
                .width(Fill),
                space().width(8),
                actions,
            ]
            .align_y(iced::Alignment::Center),
        )
        .padding(12)
        .width(Fill)
        .style(card_style)
        .into()
    }
}
