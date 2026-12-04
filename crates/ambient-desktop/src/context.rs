//! The menu that opens on a right-press, or on the small `⋯` a row shows under the pointer.
//!
//! There is one menu and one list of actions for each thing it can be opened on (`Target`). An
//! action is a message the window already understands, so nothing here does anything of its own:
//! the menu only offers what the buttons and the palette already do. Where a message acts on the
//! open note or the open group, the item first makes that one the open one (`Message::Chain`).
//!
//! Where the pointer was comes from a pair of numbers the window's mouse listener writes, not from
//! a message, so moving the mouse never goes through `update`.

use std::sync::atomic::{AtomicU32, Ordering};

use iced::widget::{button, column, container, mouse_area, row, text};
use iced::{Element, Fill, Point, Theme};

use super::{
    App, Message, OVERDUE, TABLE_ACTIONS, card_style, group_key, hairline, list_row, markdown,
    tag_path, vscroll,
};

static POINTER_X: AtomicU32 = AtomicU32::new(0);
static POINTER_Y: AtomicU32 = AtomicU32::new(0);

/// Remember where the pointer is.
pub(super) fn note_pointer(at: Point) {
    POINTER_X.store(at.x.to_bits(), Ordering::Relaxed);
    POINTER_Y.store(at.y.to_bits(), Ordering::Relaxed);
}

/// Where the pointer was last seen, in the window.
pub(super) fn pointer() -> Point {
    Point::new(
        f32::from_bits(POINTER_X.load(Ordering::Relaxed)),
        f32::from_bits(POINTER_Y.load(Ordering::Relaxed)),
    )
}

/// What the menu was opened on.
#[derive(Clone, Debug)]
pub(super) enum Target {
    Note(String),
    /// A group, by its tag as the list writes it (`Novel/Part 1`).
    Group(String),
    Task {
        id: String,
        line: usize,
    },
    /// A habit, by its key.
    Habit(String),
    Chat(String),
    /// A message in a conversation, by its words.
    /// A chat message: its words and its id.
    Bubble(String, String),
    /// The writing, where the caret is.
    Editor,
}

/// The menu while it is open.
#[derive(Clone, Debug)]
pub(super) struct Open {
    pub target: Target,
    pub at: Point,
    pub pick: usize,
}

/// One row of the menu.
pub(super) struct Item {
    pub label: String,
    pub hint: String,
    pub run: Message,
    /// Drawn in the warning color: it takes something away.
    pub danger: bool,
    /// A line is drawn above it, to set it apart from what is above.
    pub rule: bool,
}

fn item(label: &str, hint: &str, run: Message) -> Item {
    Item {
        label: label.to_owned(),
        hint: hint.to_owned(),
        run,
        danger: false,
        rule: false,
    }
}

fn danger(label: &str, hint: &str, run: Message) -> Item {
    Item {
        danger: true,
        rule: true,
        ..item(label, hint, run)
    }
}

fn after(mut item: Item) -> Item {
    item.rule = true;
    item
}

/// `first`, then `then`, as one message.
fn chain(first: Message, then: Message) -> Message {
    Message::Chain(vec![first, then])
}

/// The width of the menu, and the height of one row and of a line between rows.
const WIDTH: f32 = 252.0;
const ROW: f32 = 30.0;
const RULE: f32 = 9.0;

impl App {
    /// Open the menu on `target`, at the pointer.
    pub(super) fn open_context(&mut self, target: Target) {
        self.palette = None;
        self.capture = None;
        self.context = Some(Open {
            target,
            at: pointer(),
            pick: 0,
        });
    }

    /// What the menu offers for what it was opened on. Only what applies is listed.
    pub(super) fn context_items(&self) -> Vec<Item> {
        let Some(open) = &self.context else {
            return Vec::new();
        };
        match &open.target {
            Target::Note(id) => self.note_items(id),
            Target::Group(tag) => self.group_items(tag),
            Target::Task { id, line } => self.task_items(id, *line),
            Target::Habit(key) => self.habit_items(key),
            Target::Chat(id) => chat_items(id),
            Target::Bubble(words, id) => self.bubble_items(words, id),
            Target::Editor => self.editor_items(),
        }
    }

    fn note_items(&self, id: &str) -> Vec<Item> {
        let held = self.pinned.iter().any(|have| have == id);
        let open = |then: Message| chain(Message::Select(id.to_owned()), then);
        vec![
            item("Open", "", Message::Select(id.to_owned())),
            item(
                if held { "Unpin" } else { "Pin to the top" },
                "",
                Message::TogglePin(id.to_owned()),
            ),
            item(
                "Open beside the note",
                "To read while writing",
                Message::OpenBeside(id.to_owned()),
            ),
            item("Send to a chat", "", open(Message::SendNoteToChat)),
            item("Version history", "", open(Message::ToggleHistory)),
            after(item(
                "Export…",
                "ePub, Word, web page",
                open(Message::ExportOpen(super::export_view::Subject::Note)),
            )),
            danger(
                "Delete",
                "Asks first",
                Message::AskDeleteNote(id.to_owned()),
            ),
        ]
    }

    fn group_items(&self, tag: &str) -> Vec<Item> {
        let viewing = self.tag.as_deref() == Some(tag);
        // Reading and exporting act on the group in view, so the group is put in view first.
        let in_view = |then: Message| {
            if viewing {
                then
            } else {
                chain(Message::PickTag(Some(tag.to_owned())), then)
            }
        };
        let folded = self.folded.contains(tag);
        vec![
            item(
                if viewing {
                    "Show all notes"
                } else {
                    "Show only this group"
                },
                "",
                Message::PickTag(Some(tag.to_owned())),
            ),
            item("Read as one", "", in_view(Message::ToggleRead)),
            after(item(
                "Export…",
                "ePub, Word, web page",
                Message::ExportOpen(super::export_view::Subject::Group),
            )),
            item(
                "View group note",
                "Its links and notes",
                Message::ViewGroupNote(tag.to_owned()),
            ),
            after(item(
                "Rename or merge",
                "Every note in it",
                Message::RenameGroupOpen(group_key(&tag_path(tag))),
            )),
            item(
                if folded { "Open it" } else { "Fold it" },
                "",
                Message::Fold(tag.to_owned()),
            ),
        ]
    }

    fn task_items(&self, id: &str, line: usize) -> Vec<Item> {
        let Some(task) = self
            .tasks
            .iter()
            .find(|task| task.note_id == id && task.line == line)
        else {
            return Vec::new();
        };
        let at = |make: fn(String, usize) -> Message| make(id.to_owned(), line);
        let mut items = vec![item(
            if task.done { "Uncheck" } else { "Check" },
            "",
            Message::SetTask {
                id: id.to_owned(),
                line,
                done: !task.done,
            },
        )];
        items.push(item(
            "Rename",
            "",
            at(|id, line| Message::BeginTaskEdit { id, line }),
        ));
        if !task.done {
            items.push(item(
                "Change the priority",
                task.priority.map_or("", |p| p.token()),
                at(|id, line| Message::CyclePriority { id, line }),
            ));
            items.push(item(
                "Snooze…",
                "Later, tomorrow, next week",
                at(|id, line| Message::SnoozeToggle { id, line }),
            ));
            items.push(item(
                "Add a subtask",
                "",
                at(|id, line| Message::SubtaskOpen { id, line }),
            ));
        }
        let mut moves = Vec::new();
        for (up, label) in [(true, "Move up"), (false, "Move down")] {
            if self.task_neighbor(task, up) {
                moves.push(item(
                    label,
                    "",
                    Message::MoveTask {
                        id: id.to_owned(),
                        line,
                        up,
                    },
                ));
            }
        }
        if let Some(first) = moves.first_mut() {
            first.rule = true;
        }
        items.extend(moves);
        items.push(after(item(
            "Show in its note",
            &task.note_title,
            Message::OpenAt {
                id: id.to_owned(),
                line,
            },
        )));
        items.push(danger(
            "Remove",
            "",
            Message::RemoveTask {
                id: id.to_owned(),
                line,
            },
        ));
        items
    }

    fn habit_items(&self, key: &str) -> Vec<Item> {
        let Some(habit) = self.habits.iter().find(|habit| habit.key() == key) else {
            return Vec::new();
        };
        let today = self.clock.today.to_string();
        let showing = self.habit_open.as_deref() == Some(key);
        let open = |then: Message| {
            if showing {
                then
            } else {
                chain(Message::HabitOpen(key.to_owned()), then)
            }
        };
        vec![
            item(
                "Check in today",
                "",
                Message::HabitCheck {
                    key: key.to_owned(),
                    day: today,
                },
            ),
            item(
                if showing {
                    "Hide its month"
                } else {
                    "Show its month"
                },
                "",
                Message::HabitOpen(key.to_owned()),
            ),
            item("Edit in the note", "", Message::HabitEdit(key.to_owned())),
            danger(
                "Remove",
                &habit.name,
                open(Message::HabitAskRemove(key.to_owned())),
            ),
        ]
    }

    /// The marks the menu offers for a reaction, and what each means.
    const REACTIONS: &[(&str, &str)] = &[
        ("♥", "Love it"),
        ("✓", "Done, or yes"),
        ("★", "Important"),
        ("?", "A question"),
        ("!", "Look at this"),
    ];

    /// A chat message can be copied, made a task, or put in the open note as a quotation.
    fn bubble_items(&self, words: &str, id: &str) -> Vec<Item> {
        let mut items = vec![item("Copy", "", Message::CopyChat(words.to_owned()))];
        // The marks to react with: set in the text fonts, so they draw anywhere. A mark you have
        // given is offered as taking it back.
        let mine: Vec<&str> = self
            .chat
            .iter()
            .find(|line| line.id == id)
            .map(|line| {
                line.reactions
                    .iter()
                    .filter(|reaction| reaction.mine)
                    .map(|reaction| reaction.mark.as_str())
                    .collect()
            })
            .unwrap_or_default();
        if !id.is_empty() {
            for (mark, name) in Self::REACTIONS {
                let given = mine.contains(mark);
                let label = if given {
                    format!("Take back {mark}")
                } else {
                    format!("React {mark}")
                };
                items.push(item(
                    &label,
                    name,
                    Message::React {
                        id: id.to_owned(),
                        mark: (*mark).to_owned(),
                        on: !given,
                    },
                ));
            }
        }
        items.push(after(item(
            "Make a task",
            "In your tasks",
            Message::TaskFromChat(words.to_owned()),
        )));
        if self.selected.is_some() {
            items.push(item(
                "Add to the open note",
                "As a quotation",
                Message::QuoteIntoNote(words.to_owned()),
            ));
        }
        items
    }

    fn editor_items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        // A name that brings up an entry opens it, and picked words can become one.
        let text = self.body.text();
        if let Some(word) = markdown::word_at(&text, self.body.caret_byte())
            && let Some(entry) = self.entries_named(&word.to_lowercase()).into_iter().next()
        {
            items.push(after(item(
                &format!("Open entry: {}", entry.name),
                "In its list",
                Message::OpenAt {
                    id: entry.list.clone(),
                    line: entry.line,
                },
            )));
        }
        if let Some(words) = self
            .body
            .selection()
            .filter(|words| !self.is_list && words.lines().count() == 1 && !words.trim().is_empty())
        {
            items.push(item(
                "Make an entry from this",
                "In a reference list",
                Message::EntryFromWords(words),
            ));
        }
        if self.body.selection().is_some() {
            items.push(item("Cut", "Ctrl+X", Message::CutNote));
            items.push(item("Copy", "Ctrl+C", Message::CopyNote));
        }
        items.push(item("Paste", "Ctrl+V", Message::PasteNote));
        let marks = [
            ("Bold", "Ctrl+B", markdown::FormatKind::Bold),
            ("Italic", "Ctrl+I", markdown::FormatKind::Italic),
            ("Code", "Ctrl+E", markdown::FormatKind::Code),
            ("Link", "Ctrl+K", markdown::FormatKind::Link),
        ];
        for (at, (label, hint, kind)) in marks.into_iter().enumerate() {
            let mut each = item(label, hint, Message::Format(kind));
            each.rule = at == 0;
            items.push(each);
        }
        items.push(item("Link to a group", "[[#", Message::StartGroupLink));
        let text = self.body.text();
        if markdown::word_at(&text, self.body.caret_byte()).is_some() {
            items.push(after(item(
                "Add the word to your dictionary",
                "",
                Message::AddWord,
            )));
        }
        if markdown::in_table(&text, &self.body.cursor()) {
            for (at, (label, hint, op)) in TABLE_ACTIONS.iter().enumerate() {
                let mut each = item(label, hint, Message::TableOp(*op));
                each.rule = at == 0;
                items.push(each);
            }
        }
        items
    }

    /// The menu, over everything, at the pointer and kept inside the window. A press outside it
    /// closes it, and so does a right-press.
    pub(super) fn context_layer(&self) -> Option<Element<'_, Message>> {
        let open = self.context.as_ref()?;
        let items = self.context_items();
        if items.is_empty() {
            return None;
        }
        let ink = self.ink();
        let mut list = column![].spacing(0).width(Fill);
        for (at, each) in items.iter().enumerate() {
            if each.rule && at > 0 {
                list = list.push(container(hairline()).padding([4.0, 6.0]));
            }
            let label = text(each.label.clone()).size(14).width(Fill);
            let label = if each.danger {
                label.color(OVERDUE)
            } else {
                label
            };
            list = list.push(
                button(
                    row![label, text(each.hint.clone()).size(12).color(ink.muted)]
                        .spacing(10)
                        .align_y(iced::Alignment::Center),
                )
                .width(Fill)
                .padding([6.0, 10.0])
                .on_press(Message::ContextRun(at))
                .style(list_row(at == open.pick)),
            );
        }
        let (high, wide) = (self.size.height, self.size.width);
        #[allow(clippy::cast_precision_loss)]
        let natural = 12.0
            + items.len() as f32 * ROW
            + items.iter().skip(1).filter(|each| each.rule).count() as f32 * RULE;
        let height = natural.min((high - 16.0).max(80.0));
        let x = open.at.x.min(wide - WIDTH - 8.0).max(8.0);
        let y = if open.at.y + height > high - 8.0 {
            (high - height - 8.0).max(8.0)
        } else {
            open.at.y
        };
        let card = mouse_area(
            container(vscroll(list))
                .width(WIDTH)
                .max_height(height)
                .padding(6)
                .style(card_style),
        )
        .on_press(Message::FieldDone)
        .on_right_press(Message::FieldDone);
        Some(
            mouse_area(
                container(card)
                    .width(Fill)
                    .height(Fill)
                    .padding(iced::Padding {
                        left: x,
                        top: y,
                        ..iced::Padding::ZERO
                    })
                    .align_x(iced::alignment::Horizontal::Left)
                    .align_y(iced::alignment::Vertical::Top)
                    .style(|_theme: &Theme| iced::widget::container::Style::default()),
            )
            .on_press(Message::CloseOverlays)
            .on_right_press(Message::CloseOverlays)
            .into(),
        )
    }

    /// Run row `at`, and close the menu.
    pub(super) fn context_run(&mut self, at: usize) -> iced::Task<Message> {
        let run = self
            .context_items()
            .into_iter()
            .nth(at)
            .map(|each| each.run);
        self.context = None;
        match run {
            Some(message) => self.update(message),
            None => iced::Task::none(),
        }
    }

    /// Move the highlight.
    pub(super) fn context_move(&mut self, step: i32) {
        let last = self.context_items().len().saturating_sub(1);
        if let Some(open) = &mut self.context {
            let next = i64::try_from(open.pick)
                .unwrap_or(0)
                .saturating_add(i64::from(step))
                .clamp(0, i64::try_from(last).unwrap_or(0));
            open.pick = usize::try_from(next).unwrap_or(0);
        }
    }

    /// The Menu key, or Shift and F10: the menu for what is chosen on the tab that is up.
    pub(super) fn context_for_choice(&mut self) {
        let target = match self.screen {
            super::Screen::Notes => self.selected.clone().map(Target::Note),
            super::Screen::Tasks => self
                .task_pick
                .clone()
                .map(|(id, line)| Target::Task { id, line })
                .or_else(|| self.habit_open.clone().map(Target::Habit)),
            super::Screen::Chat => self.chat_id.clone().map(Target::Chat),
        };
        if let Some(target) = target {
            self.open_context(target);
        }
    }
}

fn chat_items(id: &str) -> Vec<Item> {
    let open = |then: Message| chain(Message::SelectChat(id.to_owned()), then);
    vec![
        item("Open", "", Message::SelectChat(id.to_owned())),
        item("Names and people", "", open(Message::EditAlias)),
        item(
            "Search this conversation",
            "",
            open(Message::ToggleChatSearch),
        ),
    ]
}
