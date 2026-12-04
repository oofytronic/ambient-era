//! The calendar: a day or a week as a timeline of hours, or a month, of the tasks that have a day
//! and the habits that have a time.
//!
//! It is a view. A task with a day is a line in a note, and a habit with a time is a line in the
//! Habits note, so nothing here is a record, and nothing in it is synced. A calendar event as its
//! own kind of thing, with a length, guests, or a repeat of its own, would be a record with a merge
//! rule and is not here ([ROADMAP.md](../../../ROADMAP.md)). A task or a habit has no length, so
//! it is drawn as a short block that starts when it is due.

use std::collections::BTreeMap;

use iced::widget::{button, column, container, mouse_area, row, space, stack, text, text_input};
use iced::{Color, Element, Fill, Length, Padding, Theme};

use super::context::Target;
use super::dates::{self, Date};
use super::habit_view::DayItem;
use super::{
    App, Message, OVERDUE, TaskRow, action_label, card_style, field_style, ghost_label, habits,
    hairline, hairline_v, markdown, serif, vscroll, vscroll_flush,
};

/// How much of the calendar is drawn at once.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum CalMode {
    Day,
    #[default]
    Week,
    Month,
}

/// One day of the timeline: the day, what has a time of day, and what has none.
type DayPlan<'a> = (Date, Vec<(u32, DayItem<'a>)>, Vec<DayItem<'a>>);

/// How tall an hour is in the timeline, and how wide the column of hours is.
pub(super) const HOUR_PX: f32 = 52.0;
const GUTTER: f32 = 54.0;
/// The height of the free place under the all-day things, to press to add one.
const ALL_DAY_FREE: f32 = 26.0;
/// A task has no length, and a habit has none either. They are drawn this long, in minutes.
const TASK_MINUTES: u32 = 30;
const HABIT_MINUTES: u32 = 20;
/// How tall a day's cell is in a month, and how wide it must be to show the words of its tasks.
const CELL_TALL: f32 = 96.0;
const CELL_SHORT: f32 = 54.0;
const CELL_WORDS: f32 = 92.0;
/// How many tasks a day in a month names before it says how many more.
const NAMED: usize = 3;
/// How wide the page has to be for the day and month buttons to sit beside the arrows.
const CONTROLS_ONE_ROW: f32 = 400.0;
/// A week narrower than this is a list of its days, not seven columns.
const WEEK_COLUMNS: f32 = 560.0;

/// Where each of some spans sits when they overlap: the lane it is in, and how many lanes there
/// are across the group of spans it overlaps. The spans are `(start, end)` in minutes, sorted by
/// start. A group is spans that overlap one another in a chain.
pub(super) fn lane_layout(spans: &[(u32, u32)]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
    let mut at = 0;
    while at < spans.len() {
        let rest = spans.get(at..).unwrap_or(&[]);
        let mut reach = rest.first().map_or(0, |span| span.1);
        let mut size = 1;
        for span in rest.iter().skip(1) {
            if span.0 >= reach {
                break;
            }
            reach = reach.max(span.1);
            size += 1;
        }
        let group = rest.get(..size).unwrap_or(&[]);
        let mut ends: Vec<u32> = Vec::new();
        let mut lanes: Vec<usize> = Vec::new();
        for span in group {
            if let Some(lane) = ends.iter().position(|end| *end <= span.0) {
                if let Some(end) = ends.get_mut(lane) {
                    *end = span.1;
                }
                lanes.push(lane);
            } else {
                lanes.push(ends.len());
                ends.push(span.1);
            }
        }
        out.extend(lanes.into_iter().map(|lane| (lane, ends.len())));
        at += size;
    }
    out
}

/// The label for an hour in the column of hours: `9 AM`, or `09:00` on a 24 hour clock.
fn hour_label(hour: u32) -> String {
    if super::clock::hour12() {
        let (twelve, suffix) = match hour {
            0 => (12, "AM"),
            1..=11 => (hour, "AM"),
            12 => (12, "PM"),
            _ => (hour - 12, "PM"),
        };
        format!("{twelve} {suffix}")
    } else {
        format!("{hour:02}:00")
    }
}

impl App {
    /// The day the calendar is on: the chosen one, or today.
    pub(super) fn cal_on(&self) -> Date {
        self.cal_day.unwrap_or(self.clock.today)
    }

    /// The first day of the week the calendar is on.
    fn cal_week_start(&self) -> Date {
        habits::week_start(self.cal_on(), self.week_monday)
    }

    /// The days the timeline shows: the chosen day, or the week it is in.
    pub(super) fn cal_days(&self) -> Vec<Date> {
        match self.cal_mode {
            CalMode::Day => vec![self.cal_on()],
            CalMode::Week | CalMode::Month => {
                let start = self.cal_week_start();
                (0..7).filter_map(|step| start.plus_days(step)).collect()
            }
        }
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

    /// Move the calendar by a day, a week, or a month, on the same day of it where there is one.
    pub(super) fn cal_shift(&mut self, steps: i32) {
        let day = self.cal_on();
        let moved = match self.cal_mode {
            CalMode::Day => day.plus_days(i64::from(steps)),
            CalMode::Week => day.plus_days(i64::from(steps) * 7),
            CalMode::Month => day.plus_months(steps),
        };
        if let Some(moved) = moved {
            self.cal_day = Some(moved);
            self.cal_slot = None;
            self.cal_mini = None;
        }
    }

    /// Scroll the timeline to the morning, so what a day starts with is in view.
    pub(super) fn cal_to_morning(&self) -> iced::Task<Message> {
        let today = self.clock.today;
        let on_today = self.cal_days().contains(&today);
        let minutes = if on_today {
            self.clock.minutes.saturating_sub(120).clamp(360, 840)
        } else {
            420
        };
        #[allow(clippy::cast_precision_loss)]
        let y = minutes as f32 / 60.0 * HOUR_PX;
        iced::widget::operation::scroll_to(
            iced::widget::Id::new("cal-scroll"),
            iced::widget::operation::AbsoluteOffset { x: 0.0, y },
        )
    }

    /// Add the task typed under the calendar, on the chosen day. A time or a repeat in the words
    /// is kept. With no time in the words, the hour that was pressed is the time.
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
        if draft.time.is_empty()
            && let Some(minutes) = self.cal_slot
        {
            draft.time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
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
            self.cal_slot = None;
            self.cal_pop = false;
            self.rebuild_tasks();
        }
        follow
    }

    /// The Calendar page: the day or week as a timeline, or the month.
    pub(super) fn calendar_pane(&self) -> Element<'_, Message> {
        let mut page = column![].spacing(10).width(Fill).height(Fill);
        if self.compact() {
            page = page.push(Self::detail_header("‹ Tasks", Vec::new()));
            page = page.push(
                container(
                    text(self.cal_title())
                        .font(serif())
                        .size(20)
                        .color(self.ink().text),
                )
                .width(Fill)
                .clip(true),
            );
            page = page.push(self.cal_controls());
        }
        match self.cal_mode {
            CalMode::Month => {
                page = page.push(
                    vscroll(
                        column![self.cal_grid(), hairline(), self.cal_day_panel()]
                            .spacing(12)
                            .width(Fill),
                    )
                    .height(Fill)
                    .width(Fill),
                );
            }
            CalMode::Day | CalMode::Week => {
                if self.cal_mode == CalMode::Week && self.pane_inner() < WEEK_COLUMNS {
                    // The agenda has no free places to press, so it keeps its field.
                    page = page.push(self.cal_add_bar());
                    page = page.push(vscroll(self.cal_agenda()).height(Fill).width(Fill));
                } else {
                    page = page.push(self.cal_timeline(&self.cal_days()));
                }
            }
        }
        page.into()
    }

    /// What the calendar is on, in words: `November 2026`, `Nov 15 – 21, 2026`, `Friday, Nov 20`.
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
            CalMode::Day => format!("{}, {}", day.weekday_full(), day.short(self.clock.today)),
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

    /// The title, `‹ Today ›`, and Day, Week, Month. In the bar on a wide window, and at the top
    /// of the page on a narrow one.
    pub(super) fn cal_controls(&self) -> Element<'_, Message> {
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
            self.cal_pill("Day", CalMode::Day),
            self.cal_pill("Week", CalMode::Week),
            self.cal_pill("Month", CalMode::Month),
        ]
        .spacing(4);
        // Both groups are always the same width, whatever the title says, so they never move. When
        // the page cannot hold the two side by side they have a line each.
        if self.pane_inner() >= CONTROLS_ONE_ROW {
            row![nav, modes]
                .spacing(14)
                .align_y(iced::Alignment::Center)
                .into()
        } else {
            column![nav, modes].spacing(6).into()
        }
    }

    fn cal_pill(&self, label: &'static str, mode: CalMode) -> Element<'_, Message> {
        button(text(label).size(13))
            .padding([4.0, 10.0])
            .on_press(Message::CalMode(mode))
            .style(super::segment_style(self.cal_mode == mode))
            .into()
    }

    /// A field over the timeline that adds a task on the chosen day, at the hour last pressed.
    fn cal_add_bar(&self) -> Element<'_, Message> {
        let today = self.clock.today;
        let day = self.cal_on();
        let place = match self.cal_slot {
            Some(minutes) => format!(
                "Add a task on {} at {}",
                day.short(today),
                super::clock::clock_text(minutes / 60, minutes % 60)
            ),
            None => format!("Add a task on {}", day.short(today)),
        };
        row![
            text_input(&place, &self.cal_draft)
                .id(iced::widget::Id::new("cal-input"))
                .on_input(Message::CalDraft)
                .on_submit(Message::CalAdd)
                .padding(10)
                .width(Fill)
                .style(field_style),
            action_label("Add", Message::CalAdd),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// The card for adding a task, over the calendar: the day and the time already chosen by where
    /// the press was, each one to change, and the words.
    pub(super) fn cal_pop_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let day = self.cal_on();
        let step = |label: &'static str, message: Message| {
            button(text(label).size(14))
                .padding([4, 10])
                .on_press(message)
                .style(super::list_row(false))
        };
        let when = match self.cal_slot {
            Some(minutes) => super::clock::clock_text(minutes / 60, minutes % 60),
            None => "All day".to_owned(),
        };
        let earlier = self.cal_slot.map(|minutes| minutes.saturating_sub(30));
        let later = self
            .cal_slot
            .map(|minutes| (minutes + 30).min(24 * 60 - 30));
        let day_row = row![
            text("Day").size(12).color(ink.muted).width(52),
            step("‹", Message::CalPopDay(-1)),
            container(text(format!("{}, {}", day.weekday_name(), day.short(today))).size(13))
                .width(Fill)
                .align_x(iced::alignment::Horizontal::Center),
            step("›", Message::CalPopDay(1)),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let all_day = self.cal_slot.is_none();
        let time_row = row![
            text("Time").size(12).color(ink.muted).width(52),
            button(text("All day").size(13))
                .padding([4, 10])
                .on_press(Message::CalPopTime(None))
                .style(super::list_row(all_day)),
            button(text("At a time").size(13))
                .padding([4, 10])
                .on_press(Message::CalPopTime(Some(self.cal_slot.unwrap_or(9 * 60))))
                .style(super::list_row(!all_day)),
            space().width(Fill),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let mut card =
            column![text("Add a task").font(serif()).size(18), day_row, time_row,].spacing(10);
        if !all_day {
            card = card.push(
                row![
                    space().width(52),
                    step("−", Message::CalPopTime(earlier)),
                    container(text(when).size(13))
                        .width(Fill)
                        .align_x(iced::alignment::Horizontal::Center),
                    step("+", Message::CalPopTime(later)),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            );
        }
        container(
            card.push(
                text_input("What needs doing?", &self.cal_draft)
                    .id(iced::widget::Id::new("cal-pop-input"))
                    .on_input(Message::CalDraft)
                    .on_submit(Message::CalAdd)
                    .padding(10)
                    .width(Fill)
                    .style(field_style),
            )
            .push(
                text("A time or a repeat in the words, like “friday 3pm” or “every week”, wins.")
                    .size(12)
                    .color(ink.muted),
            )
            .push(
                row![
                    ghost_label("Cancel", Message::CloseOverlays),
                    space().width(Fill),
                    action_label("Add", Message::CalAdd),
                ]
                .align_y(iced::Alignment::Center),
            ),
        )
        .width(Fill)
        .max_width(380)
        .padding(18)
        .style(card_style)
        .into()
    }

    /// The face of a task or a habit as a small block or chip: the words, and what pressing it
    /// does. Right-pressing it opens its menu.
    fn cal_item<'a>(
        &'a self,
        item: &DayItem<'a>,
        label: String,
        height: Length,
    ) -> Element<'a, Message> {
        let ink = self.ink();
        let (press, target, late, habit) = match item {
            DayItem::Task(task) => (
                Message::PickTaskRow {
                    id: task.note_id.clone(),
                    line: task.line,
                },
                Target::Task {
                    id: task.note_id.clone(),
                    line: task.line,
                },
                task.due.is_some_and(|due| {
                    due.state(self.clock.today, self.clock.minutes) == super::due::State::Late
                }),
                false,
            ),
            DayItem::Habit(habit) => (
                Message::HabitOpen(habit.key()),
                Target::Habit(habit.key()),
                false,
                true,
            ),
        };
        let tint = if late {
            OVERDUE
        } else if habit {
            ink.muted
        } else {
            ink.accent
        };
        let face = button(
            container(
                text(label)
                    .size(11)
                    .color(ink.text)
                    .wrapping(iced::advanced::text::Wrapping::Word),
            )
            .clip(true)
            .width(Fill),
        )
        .padding([2, 5])
        .height(height)
        .width(Fill)
        .on_press(press)
        .style(move |_theme: &Theme, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(iced::Background::Color(Color {
                    a: if hovered { 0.30 } else { 0.18 },
                    ..tint
                })),
                text_color: ink.text,
                border: iced::Border {
                    radius: 5.0.into(),
                    width: 1.0,
                    color: Color { a: 0.55, ..tint },
                },
                ..Default::default()
            }
        });
        mouse_area(face)
            .on_right_press(Message::OpenContext(target))
            .into()
    }

    /// The words on a task or a habit in the calendar.
    fn cal_words(item: &DayItem<'_>) -> String {
        match item {
            DayItem::Task(task) => markdown::task_words(&task.text),
            DayItem::Habit(habit) => habit.name.clone(),
        }
    }

    /// The timeline of some days: their names over it, what has no time in a row of its own, and
    /// the hours, in a scroll. A press on an hour chooses that day and that hour for adding.
    fn cal_timeline(&self, days: &[Date]) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let per_day: Vec<DayPlan<'_>> = days
            .iter()
            .map(|day| {
                let (timed, any) = self.day_items_on(*day);
                (*day, timed, any)
            })
            .collect();
        // The names of the days.
        let mut names = row![space().width(GUTTER)].spacing(1);
        for (day, _, _) in &per_day {
            let chosen = self.cal_on() == *day;
            let is_today = *day == today;
            let number_color = if is_today { ink.on_accent } else { ink.text };
            let number = container(text(day.day.to_string()).size(16).color(number_color))
                .padding([2.0, 8.0])
                .style(move |_theme: &Theme| container::Style {
                    background: is_today.then_some(iced::Background::Color(ink.accent)),
                    border: iced::Border {
                        radius: 12.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            let face = column![text(day.weekday_name()).size(11).color(ink.muted), number]
                .spacing(2)
                .align_x(iced::Alignment::Center)
                .width(Fill);
            names = names.push(
                button(face)
                    .width(Fill)
                    .padding([4.0, 2.0])
                    .on_press(Message::CalPick(*day))
                    .style(move |_theme: &Theme, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: (chosen || hovered)
                                .then_some(iced::Background::Color(ink.surface)),
                            text_color: ink.text,
                            border: iced::Border {
                                radius: 8.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    }),
            );
        }
        // What has a day and no time, and the habits with no time.
        let mut all_day = row![
            container(text("all day").size(10).color(ink.muted))
                .width(GUTTER)
                .padding([4.0, 0.0])
        ]
        .spacing(1);
        for (day, _, any) in &per_day {
            let mut chips = column![].spacing(2).width(Fill);
            for item in any.iter().take(4) {
                chips = chips.push(self.cal_item(item, Self::cal_words(item), Length::Shrink));
            }
            if any.len() > 4 {
                chips = chips.push(
                    text(format!("+{} more", any.len() - 4))
                        .size(10)
                        .color(ink.muted),
                );
            }
            // Under the last one is a free place, as tall as a chip, to press to add a task on
            // this day that has no time.
            chips = chips.push(self.free_place(*day, None, Length::Fixed(ALL_DAY_FREE)));
            all_day = all_day.push(chips);
        }
        // The hours.
        let mut hours = column![].width(GUTTER);
        for hour in 0..24_u32 {
            hours = hours.push(
                container(if hour == 0 {
                    text("")
                } else {
                    text(hour_label(hour)).size(10).color(ink.muted)
                })
                .height(HOUR_PX)
                .padding([0.0, 6.0])
                .align_x(iced::alignment::Horizontal::Right),
            );
        }
        let mut grid = row![hours].spacing(0);
        for (day, timed, _) in &per_day {
            grid = grid.push(hairline_v());
            grid = grid.push(self.cal_column(*day, timed));
        }
        let page = column![names].spacing(2).width(Fill).height(Fill);
        page.push(all_day)
            .push(hairline())
            .push(
                vscroll_flush(grid)
                    .id(iced::widget::Id::new("cal-scroll"))
                    .height(Fill),
            )
            .into()
    }

    /// A place with nothing in it that adds a task when pressed: the card opens on this day, with
    /// this time or with none.
    fn free_place(&self, day: Date, minutes: Option<u32>, height: Length) -> Element<'_, Message> {
        let ink = self.ink();
        button(space())
            .width(Fill)
            .height(height)
            .padding(0)
            .on_press(Message::CalSlot { day, minutes })
            .style(move |_theme: &Theme, status| button::Style {
                background: matches!(status, button::Status::Hovered).then_some(
                    iced::Background::Color(Color {
                        a: 0.5,
                        ..ink.surface
                    }),
                ),
                border: iced::Border {
                    radius: 5.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    }

    /// One day's hours: the lines, a button for each hour, the things that have a time, and the
    /// line for now on today.
    fn cal_column<'a>(&'a self, day: Date, timed: &[(u32, DayItem<'a>)]) -> Element<'a, Message> {
        let ink = self.ink();
        let mut lines = column![].width(Fill);
        let mut slots = column![].width(Fill);
        for hour in 0..24_u32 {
            lines = lines.push(column![hairline(), space().height(HOUR_PX - 1.0)]);
            slots = slots.push(self.free_place(day, Some(hour * 60), Length::Fixed(HOUR_PX)));
        }
        let mut layers = stack![lines, slots].width(Fill);
        let spans: Vec<(u32, u32)> = timed
            .iter()
            .map(|(start, item)| {
                let long = match item {
                    DayItem::Task(_) => TASK_MINUTES,
                    DayItem::Habit(_) => HABIT_MINUTES,
                };
                (*start, (start + long).min(24 * 60))
            })
            .collect();
        for (((start, item), (_, end)), (lane, lanes)) in
            timed.iter().zip(&spans).zip(lane_layout(&spans))
        {
            #[allow(clippy::cast_precision_loss)]
            let (top, height) = (
                *start as f32 / 60.0 * HOUR_PX,
                ((*end - *start) as f32 / 60.0 * HOUR_PX).max(22.0),
            );
            let time = super::clock::clock_text(start / 60, start % 60);
            let label = format!("{time} {}", Self::cal_words(item));
            let block = self.cal_item(item, label, Length::Fixed(height));
            let before = u16::try_from(lane).unwrap_or(0);
            let after = u16::try_from(lanes.saturating_sub(lane + 1)).unwrap_or(0);
            let mut across = row![].width(Fill);
            if before > 0 {
                across = across.push(space().width(Length::FillPortion(before)));
            }
            across = across.push(container(block).width(Length::FillPortion(1)));
            if after > 0 {
                across = across.push(space().width(Length::FillPortion(after)));
            }
            layers = layers.push(
                container(across)
                    .padding(Padding {
                        top,
                        right: 3.0,
                        left: 2.0,
                        bottom: 0.0,
                    })
                    .width(Fill)
                    .height(Fill),
            );
        }
        if day == self.clock.today {
            #[allow(clippy::cast_precision_loss)]
            let top = self.clock.minutes as f32 / 60.0 * HOUR_PX;
            layers =
                layers.push(
                    container(container(space()).width(Fill).height(2).style(
                        move |_theme: &Theme| container::Style {
                            background: Some(iced::Background::Color(ink.accent)),
                            ..Default::default()
                        },
                    ))
                    .padding(Padding {
                        top,
                        ..Padding::ZERO
                    })
                    .width(Fill)
                    .height(Fill),
                );
        }
        container(layers).width(Fill).height(24.0 * HOUR_PX).into()
    }

    /// A week on a narrow window: each day, and what is on it, one under another.
    fn cal_agenda(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let mut list = column![].spacing(10).width(Fill);
        for day in self.cal_days() {
            let (timed, any) = self.day_items_on(day);
            let chosen = self.cal_on() == day;
            list = list.push(
                button(
                    text(format!("{}, {}", day.weekday_full(), day.short(today)))
                        .size(14)
                        .color(if day == today { ink.accent } else { ink.text }),
                )
                .padding([4.0, 6.0])
                .on_press(Message::CalPick(day))
                .style(super::list_row(chosen)),
            );
            if timed.is_empty() && any.is_empty() {
                list = list.push(text("Nothing.").size(12).color(ink.muted));
            }
            for (minutes, item) in &timed {
                list = list.push(
                    row![
                        container(
                            text(super::clock::clock_text(minutes / 60, minutes % 60))
                                .size(12)
                                .color(ink.muted)
                        )
                        .width(72)
                        .padding([12.0, 0.0]),
                        container(self.cal_agenda_row(item, day)).width(Fill),
                    ]
                    .align_y(iced::Alignment::Start),
                );
            }
            for item in &any {
                list = list.push(self.cal_agenda_row(item, day));
            }
        }
        list.into()
    }

    fn cal_agenda_row<'a>(&'a self, item: &DayItem<'a>, day: Date) -> Element<'a, Message> {
        match item {
            DayItem::Task(task) => self.task_row(task, 0),
            DayItem::Habit(habit) => self.habit_row_on(habit, day, false),
        }
    }

    /// The month on the left: day numbers and nothing else. Pressing one goes to that day. The
    /// week the calendar is on is shaded when it is on a week.
    pub(super) fn cal_sidebar(&self) -> iced::widget::Column<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let on = self.cal_on();
        let (year, month) = self.cal_mini.unwrap_or((on.year, on.month));
        let name = dates::MONTHS
            .get(usize::try_from(month.saturating_sub(1)).unwrap_or(0))
            .copied()
            .unwrap_or("");
        let step = |glyph: &'static str, by: i32| {
            button(text(glyph).size(16))
                .padding([0, 8])
                .on_press(Message::CalMiniShift(by))
                .style(super::ghost_style)
        };
        let letters = if self.week_monday {
            ["M", "T", "W", "T", "F", "S", "S"]
        } else {
            ["S", "M", "T", "W", "T", "F", "S"]
        };
        let mut panel = column![
            row![
                text(format!("{name} {year}")).size(14).width(Fill),
                step("‹", -1),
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
        let week = self.cal_week_start();
        for cells in dates::month_grid(year, month, self.week_monday) {
            let mut line = row![].spacing(1);
            for cell in cells {
                let Some(day) = cell else {
                    line = line.push(space().width(Fill).height(28));
                    continue;
                };
                let is_today = day == today;
                let chosen = day == on;
                let in_week = self.cal_mode == CalMode::Week
                    && day >= week
                    && day <= week.plus_days(6).unwrap_or(week);
                let words = if is_today { ink.on_accent } else { ink.text };
                line = line.push(
                    button(
                        text(day.day.to_string())
                            .size(12)
                            .color(words)
                            .width(Fill)
                            .align_x(iced::alignment::Horizontal::Center),
                    )
                    .width(Fill)
                    .height(28)
                    .padding([5, 0])
                    .on_press(Message::CalPick(day))
                    .style(move |_theme: &Theme, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);
                        button::Style {
                            background: if is_today {
                                Some(iced::Background::Color(ink.accent))
                            } else if in_week || hovered {
                                Some(iced::Background::Color(ink.surface))
                            } else {
                                None
                            },
                            text_color: words,
                            border: iced::Border {
                                radius: 14.0.into(),
                                width: if chosen && !is_today { 2.0 } else { 0.0 },
                                color: ink.accent,
                            },
                            ..Default::default()
                        }
                    }),
                );
            }
            panel = panel.push(line);
        }
        panel.push(ghost_label("Today", Message::CalToday))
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

    /// The month as a grid of days, each with its tasks.
    fn cal_grid(&self) -> Element<'_, Message> {
        let day = self.cal_on();
        let mut grid = column![self.cal_heads()].spacing(3).width(Fill);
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
                cells =
                    cells.push(self.cal_cell(each, tasks, each.month == day.month, wide, height));
            }
            grid = grid.push(cells);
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
