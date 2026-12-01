//! How habits look: on the Today page, and on a page of their own.
//!
//! What a habit is, and how it is going, is in `habits.rs`. This only draws it, in the tone it
//! is written in: a day missed is a quiet ring and not a mark against anyone, and the page says
//! how many of the last seven days were done and not how many were failed.

use iced::widget::{button, column, container, mouse_area, row, space, text, text_input};
use iced::{Color, Element, Fill, Theme};

use super::context::Target;
use super::habits::{self, Day, Habit};
use super::{
    App, Message, Mini, TaskRow, field_style, ghost_label, ghost_style, hairline, ink_of,
    mini_button, mini_handle, serif, vscroll,
};

/// How wide the page has to be for a habit's seven dots to sit beside its name.
const HABIT_ONE_ROW: f32 = 520.0;

/// The look of a day's dot.
fn dot_style(state: Day) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let ink = ink_of(theme);
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (fill, line, words) = match state {
            Day::Done => (Some(ink.accent), ink.accent, ink.on_accent),
            // A day that was missed is a ring, as quiet as one that has not come.
            Day::Missed => (None, ink.muted, ink.muted),
            Day::Open => (None, ink.accent, ink.accent),
            Day::Ahead => (None, ink.hairline, ink.muted),
            Day::Rest => (
                Some(Color {
                    a: 0.5,
                    ..ink.hairline
                }),
                Color::TRANSPARENT,
                ink.muted,
            ),
        };
        let fill = if hovered && fill.is_none() {
            Some(ink.surface)
        } else {
            fill
        };
        button::Style {
            background: fill.map(iced::Background::Color),
            text_color: words,
            border: iced::Border {
                radius: 100.0.into(),
                width: if state == Day::Open { 2.0 } else { 1.0 },
                color: line,
            },
            ..Default::default()
        }
    }
}

/// A round button for one day of one habit.
fn dot(state: Day, label: String, size: f32, message: Message) -> Element<'static, Message> {
    button(
        container(text(label).size(11))
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .width(size)
    .height(size)
    .padding(0)
    .on_press(message)
    .style(dot_style(state))
    .into()
}

/// `5 of the last 7`, or `3 of 3 this week` for a habit of some days a week.
fn how_it_is_going(habit: &Habit, done: u32, asked: u32) -> String {
    if asked == 0 {
        return String::new();
    }
    match habit.schedule {
        habits::Schedule::PerWeek(_) => format!("{done} of {asked} this week"),
        habits::Schedule::Days(_) => format!("{done} of the last {asked} days"),
    }
}

/// One thing on the Day.
pub(super) enum DayItem<'a> {
    Task(&'a TaskRow),
    Habit(&'a Habit),
}

/// `7:30 AM`, the way the person reads time, for a habit with a time of day.
pub(super) fn when_label(habit: &Habit) -> Option<String> {
    habit
        .at
        .map(|minutes| super::clock::clock_text(minutes / 60, minutes % 60))
}

impl App {
    /// `38 of 56 this week` for a habit done several times a day, else nothing.
    fn week_count_line(&self, habit: &Habit, counts: &habits::Counts) -> Option<String> {
        let (done, goal) = habits::week_total(habit, counts, self.clock.today, self.week_monday);
        (goal > 0).then(|| format!("{done} of {goal} this week"))
    }

    pub(super) fn counts_of(&self, habit: &Habit) -> habits::Counts {
        self.habit_log
            .get(&habit.key())
            .cloned()
            .unwrap_or_default()
    }

    /// The habits asked for today, with the ones not done first.
    pub(super) fn habits_due_today(&self) -> Vec<&Habit> {
        let today = self.clock.today;
        let mut due: Vec<&Habit> = self
            .habits
            .iter()
            .filter(|habit| {
                habits::due_today(habit, &self.counts_of(habit), today, self.week_monday)
            })
            .collect();
        due.sort_by_key(|habit| habits::done_on(habit, &self.counts_of(habit), today));
        due
    }

    /// The habits asked for on a day, or done on it. For today that is `habits_due_today`.
    pub(super) fn habits_on(&self, day: super::dates::Date) -> Vec<&Habit> {
        if day == self.clock.today {
            return self.habits_due_today();
        }
        self.habits
            .iter()
            .filter(|habit| {
                let counts = self.counts_of(habit);
                habits::scheduled(habit, &counts, day, self.week_monday)
                    || habits::done_on(habit, &counts, day)
            })
            .collect()
    }

    /// How many habits are asked for today and not done.
    pub(super) fn habits_left(&self) -> usize {
        let today = self.clock.today;
        self.habits_due_today()
            .into_iter()
            .filter(|habit| !habits::done_on(habit, &self.counts_of(habit), today))
            .count()
    }

    /// The habits on the Today page: a round button for each, and how it is going.
    pub(super) fn today_habits(&self) -> Option<Element<'_, Message>> {
        let due = self.habits_due_today();
        if due.is_empty() {
            return None;
        }
        let ink = self.ink();
        let mut list = column![text("Habits").size(13).color(ink.muted)]
            .spacing(6)
            .width(Fill);
        for habit in due {
            list = list.push(self.habit_today_row(habit, true));
        }
        Some(list.into())
    }

    /// One habit asked for today: a round button, its name, and how it is going. `with_time`
    /// puts its time of day in front of how it is going, which the day's timeline has no need of
    /// because it shows the time beside the row.
    pub(super) fn habit_today_row(&self, habit: &Habit, with_time: bool) -> Element<'_, Message> {
        self.habit_row_on(habit, self.clock.today, with_time)
    }

    /// One habit on `day`: a round button for that day, its name, and how it is going.
    pub(super) fn habit_row_on(
        &self,
        habit: &Habit,
        day: super::dates::Date,
        with_time: bool,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let counts = self.counts_of(habit);
        let done = habits::done_on(habit, &counts, day);
        let now = habits::count_on(&counts, day);
        let state = if done { Day::Done } else { Day::Open };
        let label = if habit.target > 1 && !done && now > 0 {
            now.to_string()
        } else {
            String::new()
        };
        let (week_done, asked) = habits::last_week(habit, &counts, today, self.week_monday);
        let mut small = how_it_is_going(habit, week_done, asked);
        if habit.target > 1 {
            small = format!(
                "{now} of {} {} · {small}",
                habit.target,
                if day == today { "today" } else { "that day" }
            );
            if let Some(week) = self.week_count_line(habit, &counts) {
                small = format!("{small} · {week}");
            }
        }
        if with_time && let Some(when) = when_label(habit) {
            small = format!("{when} · {small}");
        }
        let words = if done { ink.muted } else { ink.text };
        let face = column![
            text(habit.name.clone()).size(16).color(words),
            text(small).size(12).color(ink.muted),
        ]
        .spacing(2)
        .width(Fill);
        let check = dot(
            state,
            label,
            28.0,
            Message::HabitCheck {
                key: habit.key(),
                day: day.to_string(),
            },
        );
        mouse_area(
            column![
                container(
                    row![check, face]
                        .spacing(12)
                        .align_y(iced::Alignment::Center)
                        .width(Fill),
                )
                .padding([10.0, 6.0]),
                hairline(),
            ]
            .width(Fill),
        )
        .on_right_press(Message::OpenContext(Target::Habit(habit.key())))
        .into()
    }

    /// What the Day holds: what has a time of day, earliest first and a habit before a task at
    /// the same minute, and what has none. A task is in it when it is open and its day is today,
    /// and a habit when it is asked for today.
    pub(super) fn day_items(&self) -> (Vec<(u32, DayItem<'_>)>, Vec<DayItem<'_>>) {
        self.day_items_on(self.clock.today)
    }

    /// The same for any day: the open tasks whose day it is, and the habits asked for on it.
    pub(super) fn day_items_on(
        &self,
        today: super::dates::Date,
    ) -> (Vec<(u32, DayItem<'_>)>, Vec<DayItem<'_>>) {
        let mut timed: Vec<(u32, DayItem<'_>)> = Vec::new();
        let mut anytime: Vec<DayItem<'_>> = Vec::new();
        // Not `open_tasks`: that is the list the view on the left chose, and the calendar looks at
        // other days under another view. The Day view still honors what was searched for.
        let searching = self.task_view == super::TaskView::Day;
        for task in self.tasks.iter().filter(|task| {
            !task.done
                && (!searching || self.task_hit(task))
                && task.due.is_some_and(|due| due.date == today)
        }) {
            match task
                .due
                .and_then(|due| due.time)
                .map(|time| time.hour * 60 + time.minute)
            {
                Some(minutes) => timed.push((minutes, DayItem::Task(task))),
                None => anytime.push(DayItem::Task(task)),
            }
        }
        for habit in self.habits_on(today) {
            match habit.at {
                Some(minutes) => timed.push((minutes, DayItem::Habit(habit))),
                None => anytime.push(DayItem::Habit(habit)),
            }
        }
        // Stable, so a habit and a task at one minute keep the order tasks then habits was built in.
        timed.sort_by_key(|(minutes, item)| (*minutes, matches!(item, DayItem::Task(_))));
        (timed, anytime)
    }

    /// The Day: what today holds in the order of the clock. What has a time is first, with a line
    /// where the time is now, and what has none is under it. Tasks and habits are the same rows
    /// as everywhere, so a check here is a check there.
    pub(super) fn day_list<'a>(&'a self) -> Element<'a, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let now = self.clock.minutes;
        let (timed, anytime) = self.day_items();
        let mut list = column![].spacing(6).width(Fill);
        if self.compact() {
            list = list.push(text("Day").font(serif()).size(32));
        }
        let overdue = self
            .open_tasks()
            .into_iter()
            .filter(|task| {
                task.due.is_some_and(|due| {
                    due.state(today, now) == super::due::State::Late && due.date != today
                })
            })
            .count();
        let said = if timed.is_empty() && anytime.is_empty() {
            "Nothing planned for today.".to_owned()
        } else {
            format!(
                "{} planned · {} at a time of day",
                timed.len() + anytime.len(),
                timed.len()
            )
        };
        list = list.push(text(said).size(14).color(ink.muted));
        if overdue > 0 {
            list = list.push(super::ghost_label_owned(
                format!(
                    "{overdue} overdue from before today. Look at {}",
                    if overdue == 1 { "it" } else { "them" }
                ),
                Message::ShowTaskView(super::TaskView::Overdue),
            ));
        }
        let gutter = |words: String, color: Color| {
            container(text(words).size(12).color(color))
                .width(72)
                .padding([12.0, 0.0])
        };
        let show = |item: &DayItem<'a>| -> Element<'a, Message> {
            match item {
                DayItem::Task(task) => self.task_row(task, 0),
                DayItem::Habit(habit) => self.habit_today_row(habit, false),
            }
        };
        let mut marked_now = false;
        let now_line = || {
            row![
                gutter(super::clock::clock_text(now / 60, now % 60), ink.accent),
                container(space().height(1))
                    .width(Fill)
                    .height(1)
                    .style(move |_theme: &Theme| iced::widget::container::Style {
                        background: Some(iced::Background::Color(ink.accent)),
                        ..Default::default()
                    }),
            ]
            .align_y(iced::Alignment::Center)
        };
        for (minutes, item) in &timed {
            if !marked_now && *minutes >= now {
                list = list.push(now_line());
                marked_now = true;
            }
            let past = *minutes < now;
            list = list.push(
                row![
                    gutter(
                        super::clock::clock_text(minutes / 60, minutes % 60),
                        if past { ink.muted } else { ink.text },
                    ),
                    container(show(item)).width(Fill),
                ]
                .align_y(iced::Alignment::Start),
            );
        }
        if !marked_now && !timed.is_empty() {
            list = list.push(now_line());
        }
        if !anytime.is_empty() {
            list = list.push(text("Any time today").size(13).color(ink.muted));
            for item in &anytime {
                list = list.push(show(item));
            }
        }
        list.into()
    }

    /// The page of habits: one to add, and each with its week.
    pub(super) fn habits_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut page = column![].spacing(12).width(Fill).height(Fill);
        if self.compact() {
            page = page.push(Self::detail_header("‹ Tasks", Vec::new()));
        }
        let field = text_input("Add a habit, like run 3 times a week", &self.habit_draft)
            .id(iced::widget::Id::new("habit-input"))
            .on_input(Message::HabitDraft)
            .on_submit(Message::HabitAdd)
            .padding(10)
            .width(Fill)
            .style(field_style);
        page = page.push(
            row![field, super::action_label("Add", Message::HabitAdd)]
                .spacing(8)
                .align_y(iced::Alignment::Center),
        );
        page = page.push(self.habit_preview());
        // The note the habits are lines of is opened from here, as the Tasks note is from the Tasks tab.
        if self.habits_note_id().is_some() {
            page = page.push(ghost_label("The Habits note", Message::ToggleHabitsNote));
        }
        let mut list = column![
            text("Check one off when you do it. A missed day does not undo the others.")
                .size(14)
                .color(ink.muted),
        ]
        .spacing(10)
        .width(Fill);
        // On a wide window the bar over the page says Habits. A narrow one has no bar.
        if self.compact() {
            list = column![text("Habits").font(serif()).size(32), list]
                .spacing(6)
                .width(Fill);
        }
        if self.habits.is_empty() {
            list = list.push(
                text("Try “read every weekday”, “run 3 times a week”, “stretch mon wed fri”, or “water 8 times a day”.")
                    .size(14)
                    .color(ink.muted),
            );
        }
        for habit in &self.habits {
            list = list.push(self.habit_card(habit));
        }
        let orphans = self.orphan_checkins();
        if !orphans.is_empty() {
            let days: usize = orphans
                .iter()
                .filter_map(|key| self.habit_log.get(key))
                .map(std::collections::BTreeMap::len)
                .sum();
            list = list.push(
                column![
                    text(format!(
                        "{days} {} on this computer belong to habits that are no longer in the note.",
                        if days == 1 { "check-in" } else { "check-ins" }
                    ))
                    .size(12)
                    .color(ink.muted),
                    ghost_label("Erase them", Message::HabitEraseOrphans),
                ]
                .spacing(4),
            );
        }
        let page = page.push(vscroll(list).height(Fill).width(Fill));
        if self.habits_note_open {
            return iced::widget::stack![
                page,
                container(self.habits_note_card())
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .padding(12),
            ]
            .width(Fill)
            .height(Fill)
            .into();
        }
        page.into()
    }

    /// Under the field: what the typed words will be added as.
    fn habit_preview(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let typed = self.habit_draft.trim();
        if typed.is_empty() {
            return container(text("").size(12)).into();
        }
        let read = habits::parse_typed(typed);
        let mut said = format!("“{}” · {}", read.name, read.schedule.label());
        if read.target > 1 {
            said.push_str(" · ");
            said.push_str(&read.target.to_string());
            said.push_str(" times a day");
        }
        if let Some(minutes) = read.at {
            said.push_str(" · at ");
            said.push_str(&super::clock::clock_text(minutes / 60, minutes % 60));
        }
        container(text(said).size(12).color(ink.accent)).into()
    }

    /// One habit: its name and schedule, how it is going, and its last seven days to press.
    fn habit_card(&self, habit: &Habit) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let counts = self.counts_of(habit);
        let key = habit.key();
        let (done, asked) = habits::last_week(habit, &counts, today, self.week_monday);
        let (run, _) = habits::streaks(habit, &counts, today, self.week_monday);
        let mut going = how_it_is_going(habit, done, asked);
        if let Some(week) = self.week_count_line(habit, &counts) {
            if !going.is_empty() {
                going.push_str(" · ");
            }
            going.push_str(&week);
        }
        if run >= 2 {
            if !going.is_empty() {
                going.push_str(" · ");
            }
            going.push_str(&habits::streak_label(habit, run));
        }
        let mut strip = row![].spacing(6).align_y(iced::Alignment::Center);
        for (day, state) in habits::recent_days(habit, &counts, today, 7, self.week_monday) {
            let letter = day.weekday_name().chars().take(1).collect::<String>();
            strip = strip.push(
                column![
                    text(letter).size(10).color(ink.muted),
                    dot(
                        state,
                        String::new(),
                        24.0,
                        Message::HabitCheck {
                            key: key.clone(),
                            day: day.to_string(),
                        },
                    ),
                ]
                .spacing(2)
                .align_x(iced::Alignment::Center),
            );
        }
        // The name and its schedule are a button of their own, with room round the words so its
        // wash on hover has an edge to show, and the whole habit is a padded card like the
        // settings cards, so the words do not run to the edge of the page or touch the dots.
        let name = button(
            column![
                text(habit.name.clone()).size(16),
                text(match when_label(habit) {
                    Some(when) => format!("{} · {when}", habit.schedule.label()),
                    None => habit.schedule.label(),
                })
                .size(12)
                .color(ink.muted),
            ]
            .spacing(2),
        )
        .padding([4.0, 8.0])
        .on_press(Message::HabitOpen(key.clone()))
        .style(ghost_style);
        // Not enough width for the dots beside the name, so they have the line under it.
        let head: Element<'_, Message> = if self.pane_inner() < HABIT_ONE_ROW {
            column![name, container(strip).padding([0.0, 8.0])]
                .spacing(8)
                .width(Fill)
                .into()
        } else {
            row![name, space().width(Fill), strip]
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .width(Fill)
                .into()
        };
        let mut card = column![head].spacing(6).width(Fill);
        if !going.is_empty() {
            card = card.push(container(text(going).size(12).color(ink.muted)).padding([0.0, 8.0]));
        }
        mouse_area(
            container(card)
                .padding([12.0, 12.0])
                .width(Fill)
                .style(super::section_card),
        )
        .on_right_press(Message::OpenContext(Target::Habit(habit.key())))
        .into()
    }

    /// Asking before a habit and its check-ins are erased.
    fn remove_question(habit: &Habit, days: usize) -> Element<'static, Message> {
        column![
            text(format!(
                "Remove “{}”? Its {days} {} are erased with it. This cannot be undone.",
                habit.name,
                if days == 1 { "check-in" } else { "check-ins" }
            ))
            .size(13),
            row![
                super::danger_label("Remove and erase", Message::HabitRemove(habit.key())),
                ghost_label("Keep it", Message::HabitKeep),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .into()
    }

    /// A month of a habit, a dot for each day to press, and what is kept of it.
    pub(super) fn habit_month_view(
        &self,
        habit: &Habit,
        counts: &habits::Counts,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let (year, month) = self.habit_month;
        let name = super::dates::MONTHS
            .get(usize::try_from(month.saturating_sub(1)).unwrap_or(0))
            .copied()
            .unwrap_or("");
        let step = |glyph: &'static str, delta: i32| {
            button(text(glyph).size(18))
                .padding([2, 10])
                .on_press(Message::HabitMonth(delta))
                .style(ghost_style)
        };
        let letters = if self.week_monday {
            ["M", "T", "W", "T", "F", "S", "S"]
        } else {
            ["S", "M", "T", "W", "T", "F", "S"]
        };
        let mut grid = column![
            row![
                step("‹", -1),
                text(format!("{name} {year}")).size(14).width(Fill).center(),
                step("›", 1),
            ]
            .align_y(iced::Alignment::Center),
            row(letters.iter().map(|letter| {
                container(text(*letter).size(10).color(ink.muted))
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .into()
            })),
        ]
        .spacing(4)
        .width(Fill);
        for week in super::dates::month_grid(year, month, self.week_monday) {
            let cells = week.iter().map(|cell| match cell {
                Some(day) => {
                    let state = habits::day_state(habit, counts, *day, today, self.week_monday);
                    container(dot(
                        state,
                        day.day.to_string(),
                        28.0,
                        Message::HabitCheck {
                            key: habit.key(),
                            day: day.to_string(),
                        },
                    ))
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .into()
                }
                None => space().width(Fill).height(28).into(),
            });
            grid = grid.push(row(cells).spacing(2));
        }
        let (_, best) = habits::streaks(habit, counts, today, self.week_monday);
        let total = counts
            .values()
            .filter(|count| **count >= habit.target)
            .count();
        let kept = format!(
            "{total} {} in all{}",
            if total == 1 { "day" } else { "days" },
            if best >= 2 {
                format!(" · best run {}", habits::streak_label(habit, best))
            } else {
                String::new()
            },
        );
        grid = grid.push(text(kept).size(12).color(ink.muted));
        grid = grid.push(
            row![
                ghost_label("Edit in the note", Message::HabitEdit(habit.key())),
                mini_button(
                    mini_handle(Mini::Trash, self.is_dark()),
                    "Remove this habit",
                    Message::HabitAskRemove(habit.key()),
                ),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        );
        if self.habit_confirm.as_deref() == Some(habit.key().as_str()) {
            grid = grid.push(Self::remove_question(habit, counts.len()));
        }
        container(grid).padding([6.0, 0.0]).width(Fill).into()
    }

    /// The word in the list on the left, with how many habits are left today.
    pub(super) fn habits_view_row(&self) -> Element<'_, Message> {
        self.task_view_row("Habits", self.habits_left(), 0, super::TaskView::Habits)
    }
}
