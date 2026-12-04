//! A group of notes as a page of its own: a corkboard of cards, or an outline in rows.
//!
//! This is a view. What a card says is in the note: its title, its synopsis, and its status are
//! the note's own, and the words are counted from its writing. The only thing kept here is how
//! many words the group is meant to come to, and that stays on this computer, like the order of
//! the notes by hand. Nothing in a group view is a record.

use iced::widget::{button, column, container, mouse_area, row, space, text, text_input};
use iced::{Element, Fill, Length, Theme};

use super::{
    App, Message, Mini, NoteSummary, STATUSES, card_style, drop_bar, field_style, ghost_label,
    group_key, hairline, in_group, is_foundation_note, list_row, mini_handle, natural_cmp, serif,
    tag_path, vscroll,
};

/// How a group is laid out.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum GroupView {
    /// Index cards: the title, the synopsis, the status, and the words.
    Board,
    /// One row for each note, with the same facts in columns.
    Outline,
    /// The files kept with the group, beside its notes.
    Research,
}

/// The width of a card on the board.
const CARD: f32 = 236.0;

/// A number of words as people write it, `12,400`.
pub(super) fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, ch) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Words typed as a target: digits, with commas and spaces ignored. Nothing for none.
pub(super) fn parse_target(typed: &str) -> Option<usize> {
    let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
    digits.parse::<usize>().ok().filter(|words| *words > 0)
}

/// The status after this one when it is pressed: down the list, then none, then the start.
pub(super) fn next_status(status: &str) -> &'static str {
    match STATUSES.iter().position(|name| *name == status) {
        Some(at) => STATUSES.get(at + 1).copied().unwrap_or(""),
        None => STATUSES.first().copied().unwrap_or(""),
    }
}

impl App {
    /// The notes of a group and the groups inside it, in the order set by hand and then by title:
    /// the order the group is read in.
    pub(super) fn group_notes(&self, tag: &str) -> Vec<&NoteSummary> {
        let key = group_key(&tag_path(tag));
        let by_hand = self.orders.get(&key).map_or(&[][..], Vec::as_slice);
        let mut found: Vec<&NoteSummary> = self
            .catalog
            .iter()
            .filter(|note| !is_foundation_note(note) && in_group(&note.tags, tag))
            .collect();
        found.sort_by(|a, b| {
            let place = |id: &str| by_hand.iter().position(|have| have == id);
            match (place(&a.id), place(&b.id)) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => natural_cmp(&a.title, &b.title),
            }
        });
        found
    }

    /// How many words are in a group, counting every note in it and in the groups inside it.
    pub(super) fn group_words(&self, tag: &str) -> usize {
        self.group_notes(tag).iter().map(|note| note.words).sum()
    }

    /// The page of the group in view, as a board or an outline.
    pub(super) fn group_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let (Some(tag), Some(view)) = (&self.tag, self.group_view) else {
            return space().into();
        };
        let notes = self.group_notes(tag);
        let words: usize = notes.iter().map(|note| note.words).sum();
        let name = self.group_display(&group_key(&tag_path(tag)));
        let head = row![
            text(name).font(serif()).size(24).width(Fill),
            Self::view_button("Board", GroupView::Board, view),
            Self::view_button("Outline", GroupView::Outline, view),
            Self::view_button("Research", GroupView::Research, view),
            ghost_label("Back to the note", Message::ShowGroupView(None)),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let head: Element<'_, Message> = if self.compact() {
            head.wrap().vertical_spacing(4).into()
        } else {
            head.into()
        };
        let said = format!(
            "{} {} · {} {}",
            notes.len(),
            if notes.len() == 1 { "note" } else { "notes" },
            thousands(words),
            if words == 1 { "word" } else { "words" },
        );
        let mut page = column![
            head,
            text(said).size(13).color(ink.muted),
            self.target_row(words)
        ]
        .spacing(10)
        .width(Fill)
        .height(Fill);
        if view == GroupView::Research {
            page = page.push(self.research_pane());
        } else if notes.is_empty() {
            page = page.push(
                text("No notes in this group yet.")
                    .size(14)
                    .color(ink.muted),
            );
        } else {
            page = page.push(match view {
                GroupView::Board => self.board(&notes),
                GroupView::Outline | GroupView::Research => self.outline(&notes),
            });
        }
        page.into()
    }

    fn view_button(
        label: &'static str,
        view: GroupView,
        on: GroupView,
    ) -> Element<'static, Message> {
        button(text(label).size(13))
            .padding([4, 10])
            .on_press(Message::ShowGroupView(Some(view)))
            .style(list_row(on == view))
            .into()
    }

    /// The words the group is meant to come to, how far along it is, and a field to set it.
    fn target_row(&self, words: usize) -> Element<'_, Message> {
        let ink = self.ink();
        let key = self
            .tag
            .as_ref()
            .map(|tag| group_key(&tag_path(tag)))
            .unwrap_or_default();
        let target = self.targets.get(&key).copied();
        let field = text_input("Target, in words", &self.target_draft)
            .id(iced::widget::Id::new("group-target"))
            .on_input(Message::TargetDraft)
            .on_submit(Message::SetTarget)
            .padding([4, 8])
            .size(13)
            .width(150)
            .style(field_style);
        let Some(target) = target else {
            return row![
                field,
                text("Say how many words this is meant to come to.")
                    .size(12)
                    .color(ink.muted)
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center)
            .into();
        };
        // The bar is in hundredths, with at least a sliver of each side.
        let done = u16::try_from(
            words
                .saturating_mul(100)
                .checked_div(target)
                .unwrap_or(100)
                .min(100),
        )
        .unwrap_or(100);
        let bar = |share: u16, filled: bool| -> Element<'_, Message> {
            container(space().height(6))
                .width(Length::FillPortion(share.max(1)))
                .style(move |_theme: &Theme| container::Style {
                    background: Some(iced::Background::Color(if filled {
                        ink.accent
                    } else {
                        ink.surface
                    })),
                    border: iced::Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into()
        };
        let left = target.saturating_sub(words);
        let line = if left == 0 {
            format!(
                "{} of {} words. The target is met.",
                thousands(words),
                thousands(target)
            )
        } else {
            format!(
                "{} of {} words · {} to go",
                thousands(words),
                thousands(target),
                thousands(left)
            )
        };
        column![
            row![field, text(line).size(13).color(ink.muted)]
                .spacing(10)
                .align_y(iced::Alignment::Center),
            row![bar(done, true), bar(100 - done, false)].width(Fill),
        ]
        .spacing(6)
        .into()
    }

    /// Index cards, as many across as there is room for.
    fn board(&self, notes: &[&NoteSummary]) -> Element<'_, Message> {
        let cards = notes.iter().map(|note| self.card(note));
        vscroll(row(cards).spacing(12).wrap().vertical_spacing(12))
            .height(Fill)
            .width(Fill)
            .into()
    }

    /// The handle on a card or a row. Pressing it starts moving the note among the others.
    fn page_grip(&self, id: &str) -> Element<'static, Message> {
        let group = self
            .tag
            .as_ref()
            .map(|tag| group_key(&tag_path(tag)))
            .unwrap_or_default();
        mouse_area(
            container(
                iced::widget::image(mini_handle(Mini::Grip, self.is_dark()))
                    .width(16)
                    .height(16),
            )
            .padding(3),
        )
        .on_press(Message::DragStartPage {
            group,
            id: id.to_owned(),
        })
        .interaction(iced::mouse::Interaction::Grab)
        .into()
    }

    /// Whether the note being moved would land beside this one.
    fn landing_on(&self, id: &str) -> bool {
        self.list_drag
            .as_ref()
            .is_some_and(|drag| drag.page && drag.over.as_deref() == Some(id) && drag.id != id)
    }

    /// The synopsis on a card: its words, which start being written when they are pressed, or
    /// the field they are written in.
    fn card_synopsis(&self, note: &NoteSummary) -> Element<'_, Message> {
        let ink = self.ink();
        if let Some((id, draft)) = &self.card_edit
            && *id == note.id
        {
            return text_input("What happens in this note", draft)
                .id(iced::widget::Id::new("card-synopsis"))
                .on_input(Message::CardSynopsis)
                .on_submit(Message::CardSynopsisDone)
                .padding([4, 6])
                .size(12)
                .style(field_style)
                .into();
        }
        let words: Element<'_, Message> = if note.synopsis.is_empty() {
            text("Add a synopsis").size(12).color(ink.muted).into()
        } else {
            text(note.synopsis.clone()).size(12).into()
        };
        button(container(words).width(Fill))
            .padding(0)
            .width(Fill)
            .on_press(Message::CardSynopsisStart(note.id.clone()))
            .style(list_row(false))
            .into()
    }

    fn card(&self, note: &NoteSummary) -> Element<'_, Message> {
        let ink = self.ink();
        let title = if note.title.is_empty() {
            "Untitled".to_owned()
        } else {
            note.title.clone()
        };
        let status = if note.status.is_empty() {
            "No status".to_owned()
        } else {
            note.status.clone()
        };
        let face = button(text(title).font(serif()).size(16).width(Fill))
            .padding(0)
            .width(Fill)
            .on_press(Message::Select(note.id.clone()))
            .style(list_row(false));
        let card = container(
            column![
                row![face, self.page_grip(&note.id)].align_y(iced::Alignment::Start),
                container(self.card_synopsis(note))
                    .width(Fill)
                    .height(Length::Fixed(78.0)),
                hairline(),
                row![
                    button(text(status).size(12))
                        .padding([2, 6])
                        .on_press(Message::CycleStatus(note.id.clone()))
                        .style(list_row(!note.status.is_empty())),
                    space().width(Fill),
                    text(format!("{} words", thousands(note.words)))
                        .size(12)
                        .color(ink.muted),
                ]
                .align_y(iced::Alignment::Center),
            ]
            .spacing(6),
        )
        .padding(12)
        .width(Length::Fixed(CARD))
        .style(card_style);
        let hit = mouse_area(card)
            .on_enter(Message::RowHover(note.id.clone(), true))
            .on_exit(Message::RowHover(note.id.clone(), false));
        // While a card is being moved, a bar over the one it would land beside shows the place.
        if self.landing_on(&note.id) {
            return column![drop_bar(), hit].spacing(4).into();
        }
        hit.into()
    }

    /// One row for each note, with the title, the synopsis, the status, the words, and when it
    /// was changed, under a row of what each column is.
    fn outline(&self, notes: &[&NoteSummary]) -> Element<'_, Message> {
        let ink = self.ink();
        let tz = super::clock::load_zone().0;
        let now = super::clock::now_ms();
        let cells = |a: String, b: String, c: String, d: String, e: String, muted: bool| {
            let each = move |words: String, share: u16| -> Element<'_, Message> {
                let words = text(words).size(13);
                container(if muted { words.color(ink.muted) } else { words })
                    .width(Length::FillPortion(share))
                    .padding([0, 6])
                    .into()
            };
            row![each(a, 4), each(b, 7), each(c, 3), each(d, 2), each(e, 3)]
                .align_y(iced::Alignment::Center)
        };
        let mut table = column![
            cells(
                "TITLE".to_owned(),
                "SYNOPSIS".to_owned(),
                "STATUS".to_owned(),
                "WORDS".to_owned(),
                "CHANGED".to_owned(),
                true,
            ),
            hairline(),
        ]
        .spacing(4)
        .width(Fill);
        for note in notes {
            let changed = note
                .modified
                .map(|at| super::clock::when(Some(at), &tz, now).day)
                .unwrap_or_default();
            let line = button(cells(
                if note.title.is_empty() {
                    "Untitled".to_owned()
                } else {
                    note.title.clone()
                },
                note.synopsis.clone(),
                note.status.clone(),
                thousands(note.words),
                changed,
                false,
            ))
            .width(Fill)
            .padding([6, 4])
            .on_press(Message::Select(note.id.clone()))
            .style(list_row(false));
            let line = mouse_area(row![line, self.page_grip(&note.id)])
                .on_enter(Message::RowHover(note.id.clone(), true))
                .on_exit(Message::RowHover(note.id.clone(), false));
            if self.landing_on(&note.id) {
                table = table.push(drop_bar());
            }
            table = table.push(line);
        }
        vscroll(table).height(Fill).width(Fill).into()
    }

    /// Show the group in view as a board or an outline, or go back to the note.
    pub(super) fn show_group_view(&mut self, view: Option<GroupView>) {
        let view = match view {
            Some(view) if self.tag.is_some() => Some(view),
            Some(_) => {
                self.say("Open a group first.");
                None
            }
            None => None,
        };
        self.group_view = view;
        self.research_read = None;
        self.research_confirm = None;
        if view.is_some() {
            self.screen = super::Screen::Notes;
            self.sheet = super::Sheet::None;
            self.graph_open = false;
            self.deleted_open = false;
            self.history_open = false;
            if self.compact() {
                self.detail = true;
            }
            self.sync_target_draft();
        } else if self.compact() && self.screen == super::Screen::Notes {
            self.detail = false;
        }
    }

    /// The field for the target shows the one the group in view has, or nothing.
    pub(super) fn sync_target_draft(&mut self) {
        let key = self
            .tag
            .as_ref()
            .map(|tag| group_key(&tag_path(tag)))
            .unwrap_or_default();
        self.target_draft = self
            .targets
            .get(&key)
            .map(|words| thousands(*words))
            .unwrap_or_default();
    }

    /// Keep what was typed as the target of the group in view, or take the target away when
    /// nothing is typed. It is kept on this computer.
    pub(super) fn set_target(&mut self) {
        let Some(tag) = self.tag.clone() else {
            return;
        };
        let key = group_key(&tag_path(&tag));
        if self.target_draft.trim().is_empty() {
            self.targets.remove(&key);
        } else if let Some(words) = parse_target(&self.target_draft) {
            self.targets.insert(key, words);
        } else {
            self.say("Write the target as a number of words.");
            return;
        }
        self.sync_target_draft();
        if let Err(err) = super::profile::store_targets(&self.dir, &self.targets) {
            self.say(&err);
        }
    }

    /// Press a card's status: the next one down the list, and none after the last.
    pub(super) fn cycle_status(&mut self, id: &str) -> iced::Task<Message> {
        let current = if self.selected.as_deref() == Some(id) {
            self.status.clone()
        } else {
            self.catalog
                .iter()
                .find(|note| note.id == id)
                .map(|note| note.status.clone())
                .unwrap_or_default()
        };
        let next = next_status(&current).to_owned();
        if self.selected.as_deref() == Some(id) {
            self.status = next;
            self.arm_pause();
            return iced::Task::none();
        }
        let Some((body, conflict, title)) = self.task_source(id) else {
            return iced::Task::none();
        };
        if conflict {
            self.say("Two versions. Open it and keep the one you want first.");
            return iced::Task::none();
        }
        let (prose, mut meta) = ambient_cli::split_note_meta(&body);
        meta.status = next;
        let sealed = ambient_cli::join_meta(&prose, &meta);
        self.write_note(id, &title, &sealed)
    }

    /// Start writing the synopsis on a card. What was being written on another card is kept first.
    pub(super) fn start_card_synopsis(&mut self, id: &str) -> iced::Task<Message> {
        let kept = self.finish_card_synopsis();
        let current = if self.selected.as_deref() == Some(id) {
            self.synopsis.clone()
        } else {
            self.catalog
                .iter()
                .find(|note| note.id == id)
                .map(|note| note.synopsis.clone())
                .unwrap_or_default()
        };
        self.card_edit = Some((id.to_owned(), current));
        iced::Task::batch([
            kept,
            iced::widget::operation::focus(iced::widget::Id::new("card-synopsis")),
        ])
    }

    /// Keep the synopsis written on a card as the synopsis of its note, which is where it is
    /// read everywhere else, and stop writing it.
    pub(super) fn finish_card_synopsis(&mut self) -> iced::Task<Message> {
        let Some((id, words)) = self.card_edit.take() else {
            return iced::Task::none();
        };
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.selected.as_deref() == Some(id.as_str()) {
            if words != self.synopsis {
                self.synopsis = words;
                self.arm_pause();
            }
            return iced::Task::none();
        }
        let Some((body, conflict, title)) = self.task_source(&id) else {
            return iced::Task::none();
        };
        if conflict {
            self.say("Two versions. Open it and keep the one you want first.");
            return iced::Task::none();
        }
        let (prose, mut meta) = ambient_cli::split_note_meta(&body);
        if meta.synopsis == words {
            return iced::Task::none();
        }
        meta.synopsis = words;
        let sealed = ambient_cli::join_meta(&prose, &meta);
        self.write_note(&id, &title, &sealed)
    }

    /// Leave the board or the outline.
    pub(super) fn leave_group_view(&mut self) {
        self.group_view = None;
        self.preview = None;
        self.card_edit = None;
    }

    /// Leave the group written as one page.
    pub(super) fn leave_group_edit(&mut self) {
        self.group_edit = false;
        self.group_quiet.clear();
    }
}
