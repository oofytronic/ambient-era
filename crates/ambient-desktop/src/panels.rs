//! What the right panel holds on the Tasks and Chat tabs. On the Notes tab it holds the note's
//! facts and links, which is in `main.rs`. The panel is the same place on every tab: the details
//! of the one thing that is open or picked, with the controls that would crowd a list.
//!
//! Nothing here changes how a task or a conversation is stored. Each control sends a message
//! the window already understands.

use iced::widget::{button, checkbox, column, container, row, text, text_input};
use iced::{Color, Element, Fill};

use super::taskmeta::Priority;
use super::{
    App, DueTo, Message, TaskRow, TaskView, action_fill, choice_button, field_style, ghost_label,
    ghost_label_owned, ghost_style, hairline, list_row, markdown, vscroll,
};

/// A small heading over a part of the panel.
fn caption(words: &'static str, color: Color) -> Element<'static, Message> {
    text(words.to_uppercase()).size(11).color(color).into()
}

impl App {
    /// The panel with its title and what is in it, in the one frame every tab uses.
    fn panel_frame<'a>(
        &'a self,
        title: &'static str,
        body: iced::widget::Column<'a, Message>,
    ) -> Element<'a, Message> {
        let block = column![
            self.panel_header(title),
            vscroll(body.spacing(14)).height(Fill)
        ]
        .spacing(14)
        .padding(iced::Padding {
            top: 18.0,
            right: 20.0,
            bottom: 18.0,
            left: 20.0,
        })
        .width(Fill)
        .height(Fill);
        container(block)
            .width(super::CONTEXT_WIDTH)
            .height(Fill)
            .style(super::surface_pane)
            .into()
    }

    /// The task that is picked, whether by the arrows or a press.
    pub(super) fn picked_task(&self) -> Option<&TaskRow> {
        let (id, line) = self.task_pick.as_ref()?;
        self.tasks
            .iter()
            .find(|task| &task.note_id == id && task.line == *line)
    }

    /// The panel on the Tasks tab: the picked task, or the habit that is open, or where the tasks
    /// stand when nothing is picked.
    pub(super) fn task_panel(&self) -> Element<'_, Message> {
        if self.task_mode == crate::TaskMode::Habits {
            return self.habit_panel();
        }
        let body = match self.picked_task() {
            Some(task) => self.task_details(task),
            None => self.task_summary(),
        };
        self.panel_frame("This task", body)
    }

    /// Where the tasks stand, for the view that is open. A word on how to pick one.
    fn task_summary(&self) -> iced::widget::Column<'_, Message> {
        let ink = self.ink();
        let open = self.open_tasks();
        let late = open
            .iter()
            .filter(|task| {
                task.due.is_some_and(|due| {
                    due.state(self.clock.today, self.clock.minutes) == super::due::State::Late
                })
            })
            .count();
        let mut body = column![
            text(format!(
                "{} {} in {}",
                open.len(),
                if open.len() == 1 { "task" } else { "tasks" },
                self.task_view_name()
            ))
            .size(15),
        ]
        .spacing(8);
        if late > 0 {
            body = body.push(
                text(format!("{late} overdue"))
                    .size(13)
                    .color(super::OVERDUE),
            );
        }
        if self.task_view == TaskView::Today {
            let done = self.done_tasks().len();
            body = body.push(text(format!("{done} done today")).size(13).color(ink.muted));
            let left = self.habits_left();
            if left > 0 {
                body = body.push(
                    text(format!(
                        "{left} {} left today",
                        if left == 1 { "habit" } else { "habits" }
                    ))
                    .size(13)
                    .color(ink.muted),
                );
            }
        }
        body.push(
            text("Press a task to see it here: its day, its priority, its subtasks, and the note it is in.")
                .size(13)
                .color(ink.muted)
                .line_height(1.4),
        )
    }

    /// The picked task, with what can be changed about it.
    fn task_details<'a>(&'a self, task: &'a TaskRow) -> iced::widget::Column<'a, Message> {
        let ink = self.ink();
        let (id, line) = (task.note_id.clone(), task.line);
        let key = (task.note_id.clone(), task.line);
        let words = match &self.panel_edit {
            Some((held, typed)) if *held == key => typed.clone(),
            _ => markdown::task_words(&task.text),
        };
        let done_id = id.clone();
        let mut body = column![
            row![
                checkbox(task.done).on_toggle(move |done| Message::SetTask {
                    id: done_id.clone(),
                    line,
                    done,
                }),
                text_input("The task", &words)
                    .on_input(Message::PanelTaskWords)
                    .on_submit(Message::PanelTaskCommit)
                    .padding(10)
                    .width(Fill)
                    .style(field_style),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(14);
        body = body.push(Self::priority_block(task, ink.muted));
        body = body.push(self.tag_block(task, ink.muted));
        body = body.push(self.due_block(task, ink.muted));
        body = body.push(self.task_subtasks(task));
        let cites = markdown::task_cites(&task.text);
        if !cites.is_empty() {
            let mut list = column![caption("Cites", ink.muted)].spacing(2);
            for (target, title) in cites {
                list = list.push(
                    button(text(title).size(14).width(Fill))
                        .width(Fill)
                        .padding([6, 8])
                        .on_press(Message::OpenCited(target))
                        .style(list_row(false)),
                );
            }
            body = body.push(list);
        }
        let title = if task.note_title.is_empty() {
            "Untitled".to_owned()
        } else {
            task.note_title.clone()
        };
        body = body.push(hairline());
        body = body.push(
            column![
                caption("In the note", ink.muted),
                text(title).size(15),
                action_fill(
                    "Open the note",
                    Message::OpenAt {
                        id: id.clone(),
                        line
                    }
                ),
            ]
            .spacing(6),
        );
        body.push(ghost_label_owned(
            "Remove this task".to_owned(),
            Message::RemoveTask { id, line },
        ))
    }

    /// Tags: the ones written in the task's words, to take off, and the ones already used
    /// elsewhere, to put on. A tag here sorts the task into that group in the views without its
    /// note being in it.
    fn tag_block<'a>(&'a self, task: &'a TaskRow, muted: Color) -> Element<'a, Message> {
        let (id, line) = (task.note_id.clone(), task.line);
        let own = markdown::task_tags(&task.text);
        let mut known: Vec<String> = Vec::new();
        for each in &self.tasks {
            known.extend(markdown::task_tags(&each.text));
        }
        known.sort_by_key(|tag| tag.to_lowercase());
        known.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let chip = |tag: &str, on: bool| -> Element<'a, Message> {
            button(text(format!("#{tag}")).size(13))
                .padding([4, 10])
                .on_press(Message::ToggleTaskTag {
                    id: id.clone(),
                    line,
                    tag: tag.to_owned(),
                })
                .style(list_row(on))
                .into()
        };
        let mut chips = row![].spacing(6);
        for tag in &own {
            chips = chips.push(chip(tag, true));
        }
        for tag in known
            .iter()
            .filter(|tag| !own.iter().any(|have| have.eq_ignore_ascii_case(tag)))
            .take(8)
        {
            chips = chips.push(chip(tag, false));
        }
        let add = Message::TaskTagAdd {
            id: task.note_id.clone(),
            line: task.line,
        };
        column![
            caption("Groups", muted),
            chips.wrap().vertical_spacing(6),
            row![
                text_input("Add a group, like work/tech", &self.task_tag_draft)
                    .on_input(Message::TaskTagDraft)
                    .on_submit(add.clone())
                    .padding([6, 8])
                    .size(13)
                    .width(Fill),
                ghost_label("Add", add),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(6)
        .into()
    }

    /// Priority: the four choices, the one it has marked.
    fn priority_block(task: &TaskRow, muted: Color) -> Element<'_, Message> {
        let (id, line) = (task.note_id.clone(), task.line);
        let priority = |label: &'static str, level: Option<Priority>| {
            choice_button(
                label,
                task.priority == level,
                Message::SetTaskPriority {
                    id: id.clone(),
                    line,
                    priority: level,
                },
            )
        };
        column![
            caption("Priority", muted),
            row![
                priority("None", None),
                priority("1", Some(Priority::One)),
                priority("2", Some(Priority::Two)),
                priority("3", Some(Priority::Three)),
            ]
            .spacing(6),
        ]
        .spacing(6)
        .into()
    }

    /// The day: what it is, and the quick ways to change it.
    fn due_block<'a>(&'a self, task: &'a TaskRow, muted: Color) -> Element<'a, Message> {
        let (id, line) = (task.note_id.clone(), task.line);
        let due_line = task.due.map_or_else(
            || "No day".to_owned(),
            |found| self.due_words(&found, false),
        );
        let when = |label: &'static str, to: DueTo| {
            ghost_label(
                label,
                Message::SetTaskDue {
                    id: id.clone(),
                    line,
                    to,
                },
            )
        };
        column![
            caption("Due", muted),
            text(due_line).size(15),
            row![
                when("Today", DueTo::Today),
                when("Tomorrow", DueTo::Tomorrow),
                when("Next week", DueTo::NextWeek),
                when("No day", DueTo::Clear),
            ]
            .spacing(2)
            .wrap()
            .vertical_spacing(2),
            ghost_label(
                "Pick a day, a time, or a repeat",
                Message::BeginTaskEdit {
                    id: id.clone(),
                    line,
                },
            ),
        ]
        .spacing(4)
        .into()
    }

    /// The tasks directly under this one, each with its box, and a field to add another.
    fn task_subtasks<'a>(&'a self, task: &'a TaskRow) -> Element<'a, Message> {
        let ink = self.ink();
        let mut list = column![caption("Subtasks", ink.muted)].spacing(6);
        let kids: Vec<&TaskRow> = self
            .tasks
            .iter()
            .filter(|kid| kid.note_id == task.note_id && kid.parent == Some(task.line))
            .collect();
        for kid in kids {
            let (kid_id, kid_line) = (kid.note_id.clone(), kid.line);
            list = list.push(
                row![
                    checkbox(kid.done).on_toggle(move |done| Message::SetTask {
                        id: kid_id.clone(),
                        line: kid_line,
                        done,
                    }),
                    button(
                        text(markdown::task_words(&kid.text))
                            .size(14)
                            .color(if kid.done { ink.muted } else { ink.text })
                            .width(Fill),
                    )
                    .width(Fill)
                    .padding(0)
                    .on_press(Message::PickTaskRow {
                        id: kid.note_id.clone(),
                        line: kid.line,
                    })
                    .style(ghost_style),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );
        }
        list = list.push(
            row![
                text_input("Add a subtask", &self.subtask_text)
                    .on_input(Message::SubtaskText)
                    .on_submit(Message::SubtaskAdd)
                    .padding(8)
                    .size(14)
                    .width(Fill)
                    .style(field_style),
                ghost_label("Add", Message::SubtaskAdd),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        );
        list.into()
    }

    /// The habit that is open in the Habits view, with its month, or a word on opening one.
    fn habit_panel(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let open = self
            .habit_open
            .as_ref()
            .and_then(|key| self.habits.iter().find(|habit| habit.key() == *key));
        let body = if let Some(habit) = open {
            let counts = self.counts_of(habit);
            column![
                text(habit.name.clone()).size(18),
                text(habit.schedule.label()).size(13).color(ink.muted),
                self.habit_month_view(habit, &counts),
            ]
            .spacing(8)
        } else {
            column![
                text("Press a habit to see its month here, to fill in a day you missed or to look back.")
                    .size(13)
                    .color(ink.muted)
                    .line_height(1.4),
            ]
        };
        self.panel_frame("This habit", body)
    }

    /// The panel on the Chat tab: the conversation's name and people, who can be added, what has
    /// been shared in it, and the facts of it.
    pub(super) fn chat_panel(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let open = self
            .chat_id
            .as_ref()
            .and_then(|id| self.chats.iter().find(|chat| &chat.id == id))
            .cloned();
        let Some(chat) = open else {
            return self.panel_frame(
                "This conversation",
                column![
                    text("Open a conversation to see who is in it, what has been shared, and to add someone.")
                        .size(13)
                        .color(ink.muted)
                        .line_height(1.4),
                ],
            );
        };
        let group = chat.members > 2;
        let id = chat.id.clone();
        let draft = self.aliases.get(&chat.id).cloned().unwrap_or_default();
        let mut body = column![
            caption("Name", ink.muted),
            text_input(
                if group {
                    "This conversation"
                } else {
                    "What do you call them?"
                },
                &draft,
            )
            .id(iced::widget::Id::new("chat-alias"))
            .on_input(move |text| Message::AliasDraft(id.clone(), text))
            .on_submit(Message::FinishAlias)
            .padding(10)
            .width(Fill)
            .style(field_style),
            text("Only this computer remembers these names.")
                .size(12)
                .color(ink.muted),
        ]
        .spacing(6);
        body = body.push(hairline());
        body = body.push(self.chat_people(&chat));
        if let Some(add) = self.add_row(&chat) {
            body = body.push(add);
        }
        body = body.push(hairline());
        body = body.push(self.chat_shared());
        body = body.push(hairline());
        body = body.push(
            column![
                caption("About", ink.muted),
                text(if group {
                    format!("{} people", chat.members)
                } else {
                    "Two people".to_owned()
                })
                .size(14),
                text(if chat.started {
                    "Started on this computer."
                } else {
                    "Started by the other person."
                })
                .size(13)
                .color(ink.muted),
            ]
            .spacing(4),
        );
        self.panel_frame("This conversation", body)
    }

    /// The other people: a name field for each in a group, and what can be done about each.
    fn chat_people(&self, chat: &ambient_cli::ConversationSummary) -> Element<'_, Message> {
        let ink = self.ink();
        let mut people = column![caption("People", ink.muted)].spacing(8);
        for key in &chat.others {
            let short: String = key.chars().take(8).collect();
            if chat.members > 2 {
                let draft = self.people.get(key).cloned().unwrap_or_default();
                let shown = key.clone();
                people = people.push(text(short).size(12).color(ink.muted));
                people = people.push(
                    text_input("A name on this computer", &draft)
                        .on_input(move |text| Message::PersonDraft(shown.clone(), text))
                        .padding(10)
                        .style(field_style),
                );
            } else {
                people = people.push(text(self.person_name(key)).size(15));
            }
            if let Some(line) = self.card_lines.get(key) {
                people = people.push(text(line.clone()).size(12).color(ink.muted));
            }
            people = people.push(self.member_actions(key, chat.started));
        }
        people.into()
    }

    /// The files and pictures sent in this conversation, and the notes cited in it, newest first.
    fn chat_shared(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let conversation = self.chat_id.clone().unwrap_or_default();
        let mut files: Vec<(String, Option<std::path::PathBuf>)> = Vec::new();
        let mut notes: Vec<(String, String)> = Vec::new();
        for line in self.chat.iter().rev() {
            for piece in super::files::pieces(&self.dir, &conversation, &line.text) {
                match piece {
                    super::files::Piece::Picture { name, path }
                    | super::files::Piece::Video { name, path }
                    | super::files::Piece::File { name, path } => files.push((name, path)),
                    super::files::Piece::Text(_) => {}
                }
            }
            if let Some(cited) = &line.cite
                && !notes.iter().any(|(held, _)| held == cited)
                && let Some(note) = self.catalog.iter().find(|note| &note.id == cited)
            {
                notes.push((
                    note.id.clone(),
                    if note.title.is_empty() {
                        "Untitled".to_owned()
                    } else {
                        note.title.clone()
                    },
                ));
            }
        }
        files.truncate(30);
        notes.truncate(30);
        let mut shared = column![caption("Shared here", ink.muted)].spacing(4);
        if files.is_empty() && notes.is_empty() {
            return shared
                .push(
                    text("Nothing yet. Files and cited notes show here.")
                        .size(13)
                        .color(ink.muted),
                )
                .into();
        }
        for (name, path) in files {
            shared = shared.push(match path {
                Some(path) => button(text(name).size(14).width(Fill))
                    .width(Fill)
                    .padding([6, 8])
                    .on_press(Message::OpenPath(path))
                    .style(list_row(false))
                    .into(),
                None => Element::from(
                    text(format!("{name} · not on this computer"))
                        .size(13)
                        .color(ink.muted),
                ),
            });
        }
        for (id, title) in notes {
            shared = shared.push(
                button(text(format!("Note: {title}")).size(14).width(Fill))
                    .width(Fill)
                    .padding([6, 8])
                    .on_press(Message::OpenCited(id))
                    .style(list_row(false)),
            );
        }
        shared.into()
    }
}
