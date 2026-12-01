//! The calendar: a month or a week of the tasks that have a day, with the habits and tasks of the
//! chosen day under it.
//!
//! It is a view. A task with a day is a line in a note, and a habit with a time is a line in the
//! Habits note, so nothing here is a record, and nothing in it is synced. A calendar event as its
//! own kind of thing, with a length, guests, or a repeat of its own, would be a record with a merge
//! rule and is not here ([ROADMAP.md](../../../ROADMAP.md)).

use std::collections::BTreeMap;

use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Color, Element, Fill, Theme};

use super::dates::{self, Date};
use super::habit_view::DayItem;
use super::{
    App, Message, OVERDUE, TaskRow, action_label, choice_button, field_style, ghost_label, habits,
    hairline, markdown, serif, vscroll,
};

/// How much of the calendar is drawn at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CalMode {
    Month,
    Week,
}

/// How tall a day's cell is in a month, and how wide it must be to show the words of its tasks.
const CELL_TALL: f32 = 96.0;
const CELL_SHORT: f32 = 54.0;
const CELL_WORDS: f32 = 92.0;
/// How many tasks a day in a month names before it says how many more.
const NAMED: usize = 3;

impl App {
    /// The day the calendar is on: the chosen one, or today.
    pub(super) fn cal_on(&self) -> Date {
        self.cal_day.unwrap_or(self.clock.today)
    }

    /// The first day of the week the calendar is on.
    fn cal_week_start(&self) -> Date {
        habits::week_start(self.cal_on(), self.week_monday)
    }

    /// Open tasks whose day is in `from..=to`, by day, each day's by time and then by words.
    pub(super) fn tasks_by_day(&self, from: Date, to: Date) -> BTreeMap<Date, Vec<&TaskRow>> {
        let mut by_day: BTreeMap<Date, Vec<&TaskRow>> = BTreeMap::new();
        for task in self.tasks.iter().filter(|task| !task.done) {
            if let Some(due) = task.due
                && due.date >= from
                && due.date <= to
            {
                by_day.entry(due.date).or_default().push(task);
            }
        }
        for tasks in by_day.values_mut() {
            tasks.sort_by_key(|task| {
                (
                    task.due
                        .and_then(|due| due.time)
                        .map_or(u32::MAX, |time| time.hour * 60 + time.minute),
                    markdown::task_words(&task.text),
                )
            });
        }
        by_day
    }

    /// Move the calendar by a month or a week, on the same day of it where there is one.
    pub(super) fn cal_shift(&mut self, steps: i32) {
        let day = self.cal_on();
        let moved = match self.cal_mode {
            CalMode::Month => day.plus_months(steps),
            CalMode::Week => day.plus_days(i64::from(steps) * 7),
        };
        if let Some(moved) = moved {
            self.cal_day = Some(moved);
        }
    }

    /// Add the task typed under the calendar, on the chosen day. A time or a repeat in the words
    /// is kept, and the day is the one chosen.
    pub(super) fn cal_add(&mut self) -> iced::Task<Message> {
        let typed = self.cal_draft.trim().to_owned();
        if typed.is_empty() {
            self.say("Write the task first.");
            return iced::Task::none();
        }
        let day = self.cal_on();
        let mut draft = super::DueDraft {
            date: day.to_string(),
            ..super::DueDraft::default()
        };
        if let Some(read) = self.quick_reading(&typed)
            && let Some(found) = read.due
        {
            draft.time = found.time.map_or_else(String::new, |time| time.to_string());
            draft.repeat = found.repeat;
        }
        let held_draft = std::mem::replace(&mut self.task_draft, typed);
        let held_due = std::mem::replace(&mut self.new_due, draft);
        let held_cite = self.task_cite.take();
        let held_literal = std::mem::take(&mut self.quick_literal);
        let follow = self.add_loose_task();
        self.quick_literal = held_literal;
        let failed = !self.task_draft.is_empty();
        self.task_draft = held_draft;
        self.new_due = held_due;
        self.task_cite = held_cite;
        if !failed {
            self.cal_draft.clear();
            self.rebuild_tasks();
        }
        follow
    }

    /// The Calendar page: the month or week, and under it the chosen day.
    pub(super) fn calendar_pane(&self) -> Element<'_, Message> {
        let mut page = column![].spacing(12).width(Fill);
        if self.compact() {
            page = page.push(Self::detail_header("‹ Tasks", Vec::new()));
        }
        page = page.push(self.cal_controls());
        page = page.push(self.cal_grid());
        page = page.push(hairline());
        page = page.push(self.cal_day_panel());
        vscroll(page).height(Fill).width(Fill).into()
    }

    /// What the calendar is on, in words: `November 2026`, or `Nov 16 – 22, 2026`.
    pub(super) fn cal_title(&self) -> String {
        let day = self.cal_on();
        match self.cal_mode {
            CalMode::Month => format!(
                "{} {}",
                dates::MONTHS
                    .get(usize::try_from(day.month.saturating_sub(1)).unwrap_or(0))
                    .copied()
                    .unwrap_or(""),
                day.year
            ),
            CalMode::Week => {
                let first = self.cal_week_start();
                let last = first.plus_days(6).unwrap_or(first);
                let short = |each: Date| {
                    let name = dates::MONTHS
                        .get(usize::try_from(each.month.saturating_sub(1)).unwrap_or(0))
                        .map_or("", |name| name.get(..3).unwrap_or(name));
                    format!("{name} {}", each.day)
                };
                if first.month == last.month {
                    format!("{} – {}, {}", short(first), last.day, last.year)
                } else if first.year == last.year {
                    format!("{} – {}, {}", short(first), short(last), last.year)
                } else {
                    format!(
                        "{}, {} – {}, {}",
                        short(first),
                        first.year,
                        short(last),
                        last.year
                    )
                }
            }
        }
    }

    fn cal_controls(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let step = |glyph: &'static str, by: i32| {
            button(text(glyph).size(18))
                .padding([2, 10])
                .on_press(Message::CalShift(by))
                .style(super::ghost_style)
        };
        let nav = row![
            step("‹", -1),
            ghost_label("Today", Message::CalToday),
            step("›", 1),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        let modes = row![
            choice_button(
                "Month",
                self.cal_mode == CalMode::Month,
                Message::CalMode(CalMode::Month)
            ),
            choice_button(
                "Week",
                self.cal_mode == CalMode::Week,
                Message::CalMode(CalMode::Week)
            ),
        ]
        .spacing(6);
        let title = text(self.cal_title())
            .font(serif())
            .size(22)
            .color(ink.text);
        if self.pane_inner() >= 520.0 {
            row![title, space().width(Fill), nav, modes]
                .spacing(14)
                .align_y(iced::Alignment::Center)
                .width(Fill)
                .into()
        } else {
            column![
                title,
                row![nav, space().width(Fill), modes]
                    .spacing(8)
                    .align_y(iced::Alignment::Center)
                    .width(Fill),
            ]
            .spacing(6)
            .width(Fill)
            .into()
        }
    }

    /// The weekday letters over the grid, from the day the week begins on.
    fn cal_heads(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let names = if self.week_monday {
            ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        } else {
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        };
        row(names.iter().map(|name| {
            container(text(*name).size(11).color(ink.muted))
                .width(Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .into()
        }))
        .spacing(3)
        .into()
    }

    fn cal_grid(&self) -> Element<'_, Message> {
        let day = self.cal_on();
        let mut grid = column![self.cal_heads()].spacing(3).width(Fill);
        match self.cal_mode {
            CalMode::Month => {
                let rows = dates::month_grid(day.year, day.month, self.week_monday);
                let first = rows
                    .first()
                    .and_then(|row| row.iter().flatten().next())
                    .copied()
                    .unwrap_or(day);
                // The cells before and after the month are the days of the months beside it.
                let start = habits::week_start(first, self.week_monday);
                let weeks = i64::try_from(rows.len()).unwrap_or(5);
                let end = start.plus_days(weeks * 7 - 1).unwrap_or(start);
                let by_day = self.tasks_by_day(start, end);
                // Each cell is a seventh of the page, less the gaps.
                let wide = (self.pane_inner() - 18.0) / 7.0 >= CELL_WORDS;
                let height = if wide { CELL_TALL } else { CELL_SHORT };
                for week in 0..weeks {
                    let mut cells = row![].spacing(3);
                    for step in 0..7 {
                        let each = start.plus_days(week * 7 + step).unwrap_or(start);
                        let tasks = by_day.get(&each).map_or(&[][..], Vec::as_slice);
                        cells = cells.push(self.cal_cell(
                            each,
                            tasks,
                            each.month == day.month,
                            wide,
                            height,
                        ));
                    }
                    grid = grid.push(cells);
                }
            }
            CalMode::Week => {
                let start = self.cal_week_start();
                let end = start.plus_days(6).unwrap_or(start);
                let by_day = self.tasks_by_day(start, end);
                let wide = (self.pane_inner() - 18.0) / 7.0 >= CELL_WORDS;
                let mut cells = row![].spacing(3);
                for step in 0..7 {
                    let each = start.plus_days(step).unwrap_or(start);
                    let tasks = by_day.get(&each).map_or(&[][..], Vec::as_slice);
                    cells = cells.push(self.cal_cell(each, tasks, true, wide, CELL_TALL * 1.6));
                }
                grid = grid.push(cells);
            }
        }
        grid.into()
    }

    /// One day: its number, and its tasks by name when there is room or how many when there is
    /// not. A press chooses it.
    fn cal_cell<'a>(
        &'a self,
        day: Date,
        tasks: &[&'a TaskRow],
        in_month: bool,
        wide: bool,
        height: f32,
    ) -> Element<'a, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let chosen = self.cal_on() == day;
        let is_today = day == today;
        let number_color = if is_today {
            ink.on_accent
        } else if in_month {
            ink.text
        } else {
            ink.muted
        };
        let number = container(text(day.day.to_string()).size(12).color(number_color))
            .padding([1.0, 6.0])
            .style(move |_theme: &Theme| container::Style {
                background: is_today.then_some(iced::Background::Color(ink.accent)),
                border: iced::Border {
                    radius: 9.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });
        let mut inside = column![number].spacing(3).width(Fill);
        let limit = if self.cal_mode == CalMode::Week {
            usize::MAX
        } else {
            NAMED
        };
        if wide {
            for task in tasks.iter().take(limit) {
                let late = task.due.is_some_and(|due| {
                    due.state(today, self.clock.minutes) == super::due::State::Late
                });
                let words = markdown::task_words(&task.text);
                let label = match task.due.and_then(|due| due.time) {
                    Some(time) => format!(
                        "{} {words}",
                        super::clock::clock_text(time.hour, time.minute)
                    ),
                    None => words,
                };
                inside = inside.push(
                    container(
                        text(label)
                            .size(11)
                            .color(if late { OVERDUE } else { ink.text })
                            .wrapping(iced::advanced::text::Wrapping::None),
                    )
                    .width(Fill)
                    .clip(true),
                );
            }
            if tasks.len() > limit {
                inside = inside.push(
                    text(format!("+{} more", tasks.len() - limit))
                        .size(10)
                        .color(ink.muted),
                );
            }
        } else if !tasks.is_empty() {
            let late = tasks.iter().any(|task| {
                task.due.is_some_and(|due| {
                    due.state(today, self.clock.minutes) == super::due::State::Late
                })
            });
            inside = inside.push(text(tasks.len().to_string()).size(11).color(if late {
                OVERDUE
            } else {
                ink.accent
            }));
        }
        button(inside)
            .width(Fill)
            .height(height)
            .padding(4)
            .on_press(Message::CalPick(day))
            .style(move |_theme: &Theme, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(iced::Background::Color(if hovered || chosen {
                        ink.surface
                    } else if in_month {
                        Color {
                            a: 0.5,
                            ..ink.surface
                        }
                    } else {
                        Color::TRANSPARENT
                    })),
                    text_color: ink.text,
                    border: iced::Border {
                        radius: 8.0.into(),
                        width: if chosen { 2.0 } else { 1.0 },
                        color: if chosen { ink.accent } else { ink.hairline },
                    },
                    ..Default::default()
                }
            })
            .into()
    }

    /// The chosen day: what is on it in the order of the clock, and a field to add a task to it.
    fn cal_day_panel(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let day = self.cal_on();
        let (timed, anytime) = self.day_items_on(day);
        let head = format!("{}, {}", day.weekday_full(), day.short(today));
        let said = match timed.len() + anytime.len() {
            0 => "Nothing on this day.".to_owned(),
            1 => "1 thing on this day.".to_owned(),
            many => format!("{many} things on this day."),
        };
        let mut list = column![
            text(head).font(serif()).size(20),
            text(said).size(13).color(ink.muted),
            row![
                text_input(
                    &format!("Add a task on {}", day.short(today)),
                    &self.cal_draft
                )
                .id(iced::widget::Id::new("cal-input"))
                .on_input(Message::CalDraft)
                .on_submit(Message::CalAdd)
                .padding(10)
                .width(Fill)
                .style(field_style),
                action_label("Add", Message::CalAdd),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(8)
        .width(Fill);
        let show = |item: &DayItem<'_>| -> Element<'_, Message> {
            match item {
                DayItem::Task(task) => self.task_row(task, 0),
                DayItem::Habit(habit) => self.habit_row_on(habit, day, false),
            }
        };
        let muted = ink.muted;
        let gutter = move |words: String| {
            container(text(words).size(12).color(muted))
                .width(72)
                .padding([12.0, 0.0])
        };
        for (minutes, item) in &timed {
            list = list.push(
                row![
                    gutter(super::clock::clock_text(minutes / 60, minutes % 60)),
                    container(show(item)).width(Fill),
                ]
                .align_y(iced::Alignment::Start),
            );
        }
        if !anytime.is_empty() {
            list = list.push(text("Any time").size(13).color(ink.muted));
            for item in &anytime {
                list = list.push(show(item));
            }
        }
        list.into()
    }
}
