//! Real frames, without a window.
//!
//! The other tests in this crate build the views and look at the state. They cannot tell a menu
//! that is drawn from one that is not, or a button that is on screen from one off its edge. These
//! lay out, draw, and click the whole window on the software renderer, at a size they choose.
//!
//! Text is measured with the fonts the program ships. Almost nothing is rasterized, so this checks
//! where things are and what a press does, not how they look. Look at the window for that. The
//! one place a frame is read back is the caret, which is there or it is not.

use std::borrow::Cow;

use iced::advanced::clipboard;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer;
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{Operation, Tree};
use iced::{Color, Event, Font, Pixels, Point, Rectangle, Size, Vector, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

use super::app_tests::{folder, open_app, pinned, summary, wide};
use super::{App, Message, Screen, TaskView};

/// A software renderer that has the program's fonts.
pub(super) struct Headless {
    renderer: iced::Renderer,
}

impl Headless {
    pub(super) fn new() -> Self {
        let renderer =
            iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(Font::DEFAULT, Pixels(16.0)));
        for bytes in [
            super::SANS_BYTES,
            super::SANS_BOLD_BYTES,
            super::SANS_ITALIC_BYTES,
            super::SERIF_BYTES,
            super::SERIF_BOLD_BYTES,
            super::SERIF_ITALIC_BYTES,
            super::SERIF_BOLD_ITALIC_BYTES,
        ] {
            iced::advanced::graphics::text::font_system()
                .write()
                .expect("the font system")
                .load_font(Cow::Borrowed(bytes));
        }
        Self { renderer }
    }

    /// Lay out and draw one frame at `size`.
    pub(super) fn draw(&mut self, app: &App, size: Size) {
        let theme = super::theme(app);
        let mut ui = UserInterface::build(app.view(), size, Cache::new(), &mut self.renderer);
        ui.draw(
            &mut self.renderer,
            &theme,
            &renderer::Style {
                text_color: Color::BLACK,
            },
            mouse::Cursor::Unavailable,
        );
    }

    /// Press and release the left button at `at`, and give back the messages that made.
    pub(super) fn click(&mut self, app: &App, size: Size, at: Point) -> Vec<Message> {
        let theme = super::theme(app);
        let mut ui = UserInterface::build(app.view(), size, Cache::new(), &mut self.renderer);
        let mut messages = Vec::new();
        let cursor = mouse::Cursor::Available(at);
        // Draw first, as the window does, so what floats has been laid out.
        ui.draw(
            &mut self.renderer,
            &theme,
            &renderer::Style {
                text_color: Color::BLACK,
            },
            cursor,
        );
        let events = [
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ];
        let _ = ui.update(
            &events,
            cursor,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    }

    /// Press and release the right button at `at`, and give back the messages that made.
    pub(super) fn right_click(&mut self, app: &App, size: Size, at: Point) -> Vec<Message> {
        let theme = super::theme(app);
        let mut ui = UserInterface::build(app.view(), size, Cache::new(), &mut self.renderer);
        let mut messages = Vec::new();
        let cursor = mouse::Cursor::Available(at);
        ui.draw(
            &mut self.renderer,
            &theme,
            &renderer::Style {
                text_color: Color::BLACK,
            },
            cursor,
        );
        let events = [
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
        ];
        let _ = ui.update(
            &events,
            cursor,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    }

    /// Layout of the whole window, and the content areas of its scroll areas, which are allowed
    /// to be bigger than what shows.
    pub(super) fn layout(&mut self, app: &App, size: Size) -> (Node, Vec<Rectangle>) {
        let mut element = app.view();
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &self.renderer,
            &Limits::new(Size::ZERO, size),
        );
        let mut scrollers = Scrollers(Vec::new());
        element.as_widget_mut().operate(
            &mut tree,
            iced::advanced::Layout::new(&node),
            &self.renderer,
            &mut scrollers,
        );
        (node, scrollers.0)
    }
}

/// Collects where the scroll areas of a window put their content.
struct Scrollers(Vec<Rectangle>);

impl Operation for Scrollers {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        _bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.0.push(content_bounds);
    }
}

/// Boxes in the layout that end to the right of the window, as `x..right` and how deep they are.
/// A scroll area's content is allowed to, so this reports the first box on each branch that does,
/// and the caller decides which of them matter.
fn past_the_right_edge(
    node: &Node,
    at: Point,
    window: f32,
    scrollers: &[Rectangle],
    depth: usize,
    out: &mut Vec<String>,
) {
    let bounds = node.bounds();
    let (x, y) = (at.x + bounds.x, at.y + bounds.y);
    let inside_a_scroll_area = scrollers.iter().any(|area| {
        x >= area.x - 1.0
            && x + bounds.width <= area.x + area.width + 1.0
            && y >= area.y - 1.0
            && y + bounds.height <= area.y + area.height + 1.0
    });
    if x + bounds.width > window + 1.0 && bounds.width > 0.0 && !inside_a_scroll_area {
        out.push(format!(
            "depth {depth}: {:.0}..{:.0} of {window:.0}, {:.0} high, {} children, first child {:?}",
            x,
            x + bounds.width,
            bounds.height,
            node.children().len(),
            node.children()
                .first()
                .map(|child| (child.bounds().width.round(), child.children().len()))
        ));
        return;
    }
    for child in node.children() {
        past_the_right_edge(child, Point::new(x, y), window, scrollers, depth + 1, out);
    }
}

const WIDTHS: [f32; 9] = [
    1400.0, 1100.0, 1019.0, 900.0, 760.0, 719.0, 600.0, 420.0, 340.0,
];

fn app_in(name: &str) -> (App, std::path::PathBuf) {
    let dir = folder(name);
    let mut app = open_app(&dir);
    pinned(&mut app, 10 * 60);
    app.catalog = vec![summary("a", &["Novel"]), summary("b", &[])];
    let _ = app.update(Message::TitleChanged("A note".to_owned()));
    (app, dir)
}

/// The Tasks tab with its task states, and the habits, drawn as the sweep's page at this size.
fn draw_tasks_and_habits(app: &mut App, screen: &mut Headless, size: Size) {
    // The Tasks tab with a late task, a priority, a task with subtasks, and the tools out.
    let row = |line: usize, depth: usize, parent: Option<usize>, text: &str| super::TaskRow {
        note_id: "tasks".to_owned(),
        note_title: "Tasks".to_owned(),
        line,
        done: false,
        due: super::due::Due::of(text),
        priority: super::markdown::task_priority(text),
        depth,
        parent,
        kids: (0, usize::from(line == 0) * 2),
        text: text.to_owned(),
    };
    app.tasks = vec![
        row(
            0,
            0,
            None,
            "plan a trip with a rather long name to wrap !1 2026-01-01",
        ),
        row(1, 1, Some(0), "book the hotel"),
        row(2, 1, Some(0), "pack !2"),
        row(3, 0, None, "water plants !3 2099-01-01 repeat:weekly"),
    ];
    for view in [super::TaskView::Today, super::TaskView::Open] {
        let _ = app.update(Message::ShowTaskView(view));
        let _ = app.update(Message::ShowTasks);
        screen.draw(app, size);
        let _ = app.update(Message::RowHover("tasks:0".to_owned(), true));
        let _ = app.update(Message::SnoozeToggle {
            id: "tasks".to_owned(),
            line: 0,
        });
        let _ = app.update(Message::SubtaskOpen {
            id: "tasks".to_owned(),
            line: 0,
        });
        screen.draw(app, size);
        let _ = app.update(Message::SubtaskCancel);
        let _ = app.update(Message::SnoozeToggle {
            id: "tasks".to_owned(),
            line: 0,
        });
        let _ = app.update(Message::RowHover("tasks:0".to_owned(), false));
    }
    // Habits: on the Today page, and on their own page with one month open.
    app.habits = vec![
        super::habits::Habit {
            name: "Meditate".to_owned(),
            schedule: super::habits::Schedule::DAILY,
            target: 1,
            at: None,
            id: String::new(),
            line: 0,
        },
        super::habits::Habit {
            name: "Water".to_owned(),
            schedule: super::habits::Schedule::PerWeek(3),
            target: 8,
            at: None,
            id: String::new(),
            line: 1,
        },
    ];
    let today = app.clock.today;
    let mut counts = std::collections::BTreeMap::new();
    for back in [1_i64, 2, 4] {
        if let Some(day) = today.plus_days(-back) {
            counts.insert(day.to_string(), 1);
        }
    }
    app.habit_log.insert("meditate".to_owned(), counts);
    for mode in [super::TaskMode::List, super::TaskMode::Habits] {
        let _ = app.update(Message::ShowTaskMode(mode));
        let _ = app.update(Message::ShowTasks);
        screen.draw(app, size);
    }
    let _ = app.update(Message::HabitOpen("meditate".to_owned()));
    screen.draw(app, size);
    let _ = app.update(Message::HabitOpen("meditate".to_owned()));
    app.habits.clear();
    app.habit_log.clear();
}

/// The chat's message box with its add menu, the backup choices and notice, the welcome step, and
/// the controls at the bottom of the left panel, drawn at this size.
fn draw_backup_and_status(app: &mut App, screen: &mut Headless, size: Size) {
    // The right panel on the Tasks and Chat tabs: a picked task, a habit, and a conversation.
    app.show_context = true;
    app.detail = true;
    app.tasks = vec![super::TaskRow {
        note_id: "tasks".to_owned(),
        note_title: "Tasks".to_owned(),
        line: 0,
        done: false,
        due: super::due::Due::of("plan 2026-01-01"),
        priority: Some(super::taskmeta::Priority::One),
        depth: 0,
        parent: None,
        kids: (0, 0),
        text: "plan !1 2026-01-01".to_owned(),
    }];
    app.task_pick = Some(("tasks".to_owned(), 0));
    let _ = app.update(Message::ShowTaskView(super::TaskView::Open));
    let _ = app.update(Message::ShowTasks);
    screen.draw(app, size);
    app.task_pick = None;
    screen.draw(app, size);
    app.chats = vec![ambient_cli::ConversationSummary {
        id: "g".to_owned(),
        label: "Key 99".to_owned(),
        other: String::new(),
        members: 3,
        started: true,
        others: vec!["k1xxxxxxxx".to_owned(), "k2xxxxxxxx".to_owned()],
    }];
    app.chat_id = Some("g".to_owned());
    let _ = app.update(Message::ShowChat);
    screen.draw(app, size);
    let _ = app.update(Message::ShowNotes);
    // The message box in the chat, one box, with its add menu open and then showing the notes.
    app.catalog = vec![summary("a", &[]), summary("b", &[])];
    let _ = app.update(Message::ShowChat);
    screen.draw(app, size);
    let _ = app.update(Message::ToggleAddMenu);
    screen.draw(app, size);
    let _ = app.update(Message::AddMenuCite);
    screen.draw(app, size);
    let _ = app.update(Message::ToggleAddMenu);
    let _ = app.update(Message::ShowNotes);
    // The backup choices in Settings, the notice at the corner, and the welcome step.
    app.backup_plan = super::backups::Plan::RECOMMENDED;
    app.backup_problem =
        "The drive is not there, or it has no room. Plug it in, or choose another place."
            .to_owned();
    for show in [
        Message::ShowNotes,
        Message::ShowTasks,
        Message::ShowChat,
        Message::ShowSettings,
    ] {
        let _ = app.update(show);
        screen.draw(app, size);
    }
    app.keep_custom = true;
    let _ = app.update(Message::ShowSettings);
    screen.draw(app, size);
    app.keep_custom = false;
    app.backup_problem.clear();
    app.welcome = Some(super::WelcomeStep::Backup);
    screen.draw(app, size);
    app.welcome = None;
    // The controls at the bottom of the left panel, with the list shown and hidden, and the
    // panel's tabs with Settings open.
    for show_list in [true, false] {
        app.show_list = show_list;
        let _ = app.update(Message::ShowNotes);
        screen.draw(app, size);
        let _ = app.update(Message::ShowSettings);
        screen.draw(app, size);
        // The globe's card, from the panel and from the pill.
        let _ = app.update(Message::ShowNotes);
        app.sync_open = true;
        screen.draw(app, size);
        app.sync_open = false;
    }
    app.show_list = true;
    let _ = app.update(Message::ShowNotes);
}

#[test]
fn every_screen_lays_out_and_draws_at_every_width() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-draw");
    let mut screen = Headless::new();
    for width in WIDTHS {
        let size = Size::new(width, 760.0);
        let _ = app.update(Message::Resized(size));
        for show in [
            Message::ShowNotes,
            Message::ShowTasks,
            Message::ShowChat,
            Message::ShowSettings,
            Message::ShowInvite,
        ] {
            let _ = app.update(show);
            screen.draw(&app, size);
        }
        // The cards that take the keyboard, over whichever page is behind them.
        for open in [
            Message::PaletteOpen,
            Message::CaptureOpen,
            Message::TemplatesOpen,
            Message::RenameGroupOpen("novel".to_owned()),
        ] {
            let _ = app.update(Message::ShowNotes);
            let _ = app.update(open);
            assert!(app.overlay_open());
            screen.draw(&app, size);
            let _ = app.update(Message::CloseOverlays);
        }
        draw_tasks_and_habits(&mut app, &mut screen, size);
        // A group in view, with its export buttons in the list.
        app.catalog = vec![summary("a", &["Novel"]), summary("b", &["Novel/Part 1"])];
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::PickTag(Some("novel".to_owned())));
        screen.draw(&app, size);
        let _ = app.update(Message::PickTag(None));
        // A table, with the caret in it, drawn in a fixed-width font.
        let _ = app.update(Message::ShowNotes);
        app.body
            .load("| name  | qty |\n| ----- | --- |\n| apple | 3   |\n| fig   | 12  |");
        app.body.place(iced::widget::text_editor::Cursor {
            position: iced::widget::text_editor::Position { line: 2, column: 4 },
            selection: None,
        });
        screen.draw(&app, size);
        // The page set large and in the serif, then small and compact, at this width.
        for (writing, text) in [
            (
                super::profile::Writing {
                    font: super::profile::WriteFont::Serif,
                    size: super::profile::WriteSize::Largest,
                    width: super::profile::WriteWidth::Wide,
                    density: super::profile::Density::Compact,
                },
                "# A heading\n\nSome **bold** and *italic* words in a paragraph that is long enough to wrap around a narrow page.\n\n- [ ] a task\n",
            ),
            (super::profile::Writing::default(), "plain"),
        ] {
            app.writing = writing;
            app.apply_writing();
            app.body.load(text);
            screen.draw(&app, size);
        }
        draw_backup_and_status(&mut app, &mut screen, size);
        // The graph, with a group in view and zoomed in, and the panel with its list of facts.
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::ToggleGraph);
        screen.draw(&app, size);
        let _ = app.update(Message::GraphCamera(super::GraphCam {
            zoom: 2.5,
            pan: (40.0, -30.0),
        }));
        screen.draw(&app, size);
        let _ = app.update(Message::ToggleGraph);
        let _ = app.update(Message::ToggleProps);
        screen.draw(&app, size);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_menu_under_a_button_is_drawn_and_a_press_elsewhere_closes_it() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-anchored");
    let mut screen = Headless::new();
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    let nowhere = Point::new(400.0, 300.0);

    // The sync card hangs under the globe. It is an overlay, so a press that is not on it is the
    // overlay's to take and send `ToggleSyncPop`. Before overlays were passed up through the
    // wheel wrapper, nothing took the press, and nothing was drawn.
    let _ = app.update(Message::ToggleSyncPop);
    assert!(app.sync_open);
    screen.draw(&app, size);
    let sent = screen.click(&app, size, nowhere);
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::ToggleSyncPop)),
        "the sync card was not there to be dismissed: {sent:?}"
    );
    let _ = app.update(Message::ToggleSyncPop);

    // The same for the Cite menu of the add row and for the calendar.
    let _ = app.update(Message::ShowTasks);
    let _ = app.update(Message::ToggleTaskCite);
    screen.draw(&app, size);
    let sent = screen.click(&app, size, nowhere);
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::ToggleTaskCite)),
        "{sent:?}"
    );
    let _ = app.update(Message::ToggleTaskCite);
    let _ = app.update(Message::OpenCalendar(super::CalFor::New));
    screen.draw(&app, size);
    let sent = screen.click(&app, size, nowhere);
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::CloseCalendar)),
        "{sent:?}"
    );

    // With nothing open, the same press does none of those.
    let _ = app.update(Message::CloseCalendar);
    let sent = screen.click(&app, size, nowhere);
    assert!(
        !sent.iter().any(|message| matches!(
            message,
            Message::ToggleSyncPop | Message::ToggleTaskCite | Message::CloseCalendar
        )),
        "{sent:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_card_over_the_page_closes_on_a_press_beside_it_and_not_on_it() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-modal");
    let mut screen = Headless::new();
    let size = Size::new(420.0, 760.0);
    let _ = app.update(Message::Resized(size));
    let _ = app.update(Message::ShowTasks);
    let _ = app.update(Message::ShowTaskView(TaskView::Open));
    let _ = app.update(Message::OpenCalendar(super::CalFor::New));
    assert!(app.modal().is_some());
    screen.draw(&app, size);
    // The corner is the dimmed page, and a press on it closes the card.
    let sent = screen.click(&app, size, Point::new(4.0, 4.0));
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::CloseCalendar)),
        "the dimmed page did not close the card: {sent:?}"
    );
    // The middle is the card, and a press there is the card's own.
    let sent = screen.click(&app, size, Point::new(210.0, 380.0));
    assert!(
        !sent
            .iter()
            .any(|message| matches!(message, Message::CloseCalendar)),
        "a press on the card closed it: {sent:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_right_panel_closes_from_the_dimmed_page_when_it_is_a_sheet() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-sheet");
    let mut screen = Headless::new();
    let size = Size::new(900.0, 760.0);
    let _ = app.update(Message::Resized(size));
    let _ = app.update(Message::ShowNotes);
    let _ = app.update(Message::ToggleContext);
    assert!(app.context_sheet().is_some());
    screen.draw(&app, size);
    let sent = screen.click(&app, size, Point::new(300.0, 300.0));
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::ToggleContext)),
        "{sent:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_important_runs_past_the_right_edge_of_the_window() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-overflow");
    let mut screen = Headless::new();
    let mut found: Vec<String> = Vec::new();
    for width in WIDTHS {
        let size = Size::new(width, 760.0);
        let _ = app.update(Message::Resized(size));
        wide_or_not(&mut app, width);
        for (name, show) in [
            ("notes", Message::ShowNotes),
            ("tasks", Message::ShowTasks),
            ("chat", Message::ShowChat),
            ("settings", Message::ShowSettings),
        ] {
            let _ = app.update(show);
            let (root, scrollers) = screen.layout(&app, size);
            let mut edge = Vec::new();
            past_the_right_edge(&root, Point::ORIGIN, width, &scrollers, 0, &mut edge);
            for line in edge {
                found.push(format!("{name} at {width:.0}: {line}"));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        found.is_empty(),
        "past the right edge:\n{}",
        found.join("\n")
    );
}

fn wide_or_not(app: &mut App, width: f32) {
    if width >= 720.0 {
        wide(app);
        let _ = app.update(Message::Resized(Size::new(width, 760.0)));
    }
}

#[test]
fn the_screens_are_the_ones_the_sweep_names() {
    // The sweep above shows these by name. If a screen is added, add it there too.
    let _ = (Screen::Notes, Screen::Tasks, Screen::Chat);
}

#[test]
fn the_edge_check_sees_a_box_that_runs_off_and_lets_a_scroll_area_have_its_content() {
    let wide_child = Node::with_children(
        Size::new(100.0, 10.0),
        vec![Node::new(Size::new(300.0, 10.0))],
    );
    let mut found = Vec::new();
    past_the_right_edge(&wide_child, Point::ORIGIN, 100.0, &[], 0, &mut found);
    assert_eq!(found.len(), 1, "{found:?}");
    // The same box inside what a scroll area says is its content is allowed.
    let mut found = Vec::new();
    let content = Rectangle::new(Point::ORIGIN, Size::new(300.0, 10.0));
    past_the_right_edge(&wide_child, Point::ORIGIN, 100.0, &[content], 0, &mut found);
    assert!(found.is_empty(), "{found:?}");
}

/// A task indented under another, long enough to wrap, with the caret in it. The row it is drawn
/// in held the checkbox and nothing else, and the words began on a row below.
#[test]
fn a_long_subtask_with_the_caret_in_it_starts_its_words_beside_its_checkbox() {
    fn rows(node: &Node, at: Point, out: &mut Vec<(f32, f32, f32)>) {
        let b = node.bounds();
        let (x, y) = (at.x + b.x, at.y + b.y);
        if b.width > 600.0 && b.height > 20.0 && b.height < 200.0 && y > 140.0 {
            let first = node.children().first().map_or(0.0, |c| c.bounds().width);
            out.push((y, b.height, first));
        }
        for child in node.children() {
            rows(child, Point::new(x, y), out);
        }
    }
    fn boxes(node: &Node, at: Point, out: &mut Vec<f32>) {
        let b = node.bounds();
        let (x, y) = (at.x + b.x, at.y + b.y);
        if (b.width - 16.0).abs() < 0.5 && (b.height - 16.0).abs() < 0.5 && y > 140.0 {
            out.push(x);
        }
        for child in node.children() {
            boxes(child, Point::new(x, y), out);
        }
    }
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-subtask-wrap");
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    let _ = app.update(Message::ShowNotes);
    app.body.load(
        "- [ ] parent task\n  - [ ] book hotel 2026-11-21 and also a much longer line that has to wrap around the width of the page\n- [ ] other",
    );
    app.body.place(iced::widget::text_editor::Cursor {
        position: iced::widget::text_editor::Position {
            line: 1,
            column: 12,
        },
        selection: None,
    });
    let _ = app.update(Message::Resized(size));
    let mut screen = Headless::new();
    let (node, _) = screen.layout(&app, size);
    // Every box the width of the page, in the editor, and the first box inside it that has a
    // checkbox beside words: the words must not be on a row of their own below it.
    let mut found = Vec::new();
    rows(&node, Point::ORIGIN, &mut found);
    assert!(!found.is_empty());
    // The line of the subtask is two text rows tall, and not three: no row of only a checkbox.
    // The checkbox of the subtask is moved in from its task's.
    let mut lefts = Vec::new();
    boxes(&node, Point::ORIGIN, &mut lefts);
    let least = lefts.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        lefts.iter().any(|x| *x > least + 10.0),
        "the subtask's box is not moved in: {lefts:?}"
    );
    let tallest = found
        .iter()
        .map(|(_, height, _)| *height)
        .fold(0.0_f32, f32::max);
    assert!(tallest < 60.0, "the subtask is {tallest} tall: {found:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each link on the left of Settings finds its section, and the sections are in the order the
/// links are, so a press scrolls down the page and not somewhere else.
#[test]
fn the_settings_links_find_their_sections_in_order() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-settings-links");
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    let _ = app.update(Message::ShowSettings);
    let mut screen = Headless::new();
    screen.draw(&app, size);
    let mut tops = Vec::new();
    for (name, _) in super::SETTINGS_SECTIONS {
        let mut find = super::SectionTop {
            scroller: iced::widget::Id::new("settings-scroll"),
            target: iced::widget::Id::new(name),
            content_top: None,
            target_top: None,
        };
        let mut element = app.view();
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &screen.renderer,
            &Limits::new(Size::ZERO, size),
        );
        element.as_widget_mut().operate(
            &mut tree,
            iced::advanced::Layout::new(&node),
            &screen.renderer,
            &mut find,
        );
        match find.found() {
            Some(top) => tops.push((name, top)),
            None => panic!("{name} was not found"),
        }
    }
    assert!(tops.first().is_some_and(|(_, top)| *top >= 0.0), "{tops:?}");
    assert!(
        tops.windows(2).all(|pair| pair[0].1 < pair[1].1),
        "in the order of the links: {tops:?}"
    );
    // The left panel and the narrow page both draw with the links.
    for width in [1100.0, 420.0] {
        let size = Size::new(width, 760.0);
        let _ = app.update(Message::Resized(size));
        screen.draw(&app, size);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bar over a page spans the page, whether the left panel is shown or hidden: the last
/// control in it stays at its end. With the panel hidden the bar once kept to half the width, and
/// the controls were pressed together.
#[test]
fn the_bar_over_a_page_keeps_its_ends_with_the_left_panel_shown_or_hidden() {
    // Every box in a band of the window, as where it starts and ends across, and how wide it is.
    fn boxes(node: &Node, at: Point, band: (f32, f32), out: &mut Vec<(f32, f32)>) {
        let b = node.bounds();
        let (x, y) = (at.x + b.x, at.y + b.y);
        if y >= band.0 && y + b.height <= band.1 && b.width > 0.0 {
            out.push((x + b.width, b.width));
        }
        for child in node.children() {
            boxes(child, Point::new(x, y), band, out);
        }
    }
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-bar-ends");
    let size = Size::new(1400.0, 760.0);
    let _ = app.update(Message::Resized(size));
    app.chats = vec![ambient_cli::ConversationSummary {
        id: "c".to_owned(),
        label: "Key 12ab".to_owned(),
        other: String::new(),
        members: 2,
        started: true,
        others: vec!["aabbccdd11".to_owned()],
    }];
    let mut screen = Headless::new();
    for open in [Message::ShowNotes, Message::ShowTasks, Message::ShowChat] {
        let mut ends = Vec::new();
        for show_list in [true, false] {
            app.show_list = show_list;
            app.show_context = false;
            app.chat_id = Some("c".to_owned());
            let _ = app.update(open.clone());
            let (node, _) = screen.layout(&app, size);
            // The bar is the band at the top of the page, the page the band under it. A spacer
            // reaches the end by itself, so only boxes that are small, like buttons, are counted.
            let (mut bar, mut page) = (Vec::new(), Vec::new());
            boxes(&node, Point::ORIGIN, (0.0, 56.0), &mut bar);
            boxes(&node, Point::ORIGIN, (90.0, 700.0), &mut page);
            let last_control = bar
                .iter()
                .filter(|(_, width)| *width <= 140.0)
                .map(|(right, _)| *right)
                .fold(0.0_f32, f32::max);
            let page_end = page.iter().map(|(right, _)| *right).fold(0.0_f32, f32::max);
            ends.push((page_end, last_control));
        }
        for (page_end, last_control) in &ends {
            assert!(
                page_end - last_control < 100.0,
                "the last control is not at the end of the bar: {ends:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// One busy screen: a name for the failure message, and what puts the app in it.
type Busy = (&'static str, Box<dyn Fn(&mut App)>);

fn busy_note(app: &mut App) {
    app.show_list = true;
    app.show_context = true;
    let _ = app.update(Message::ShowNotes);
    app.title_text = "A note with a rather long title that keeps going".to_owned();
    app.tags = [
        "Novel/Part 1",
        "research",
        "follow-up",
        "people/clinic",
        "later",
    ]
    .iter()
    .map(|tag| (*tag).to_owned())
    .collect();
    app.link = "https://example.org/a/long/address/to/read".to_owned();
    app.links_to = vec![("b".to_owned(), "Beta".to_owned())];
    app.cached_backlinks = vec![("c".to_owned(), "Gamma".to_owned())];
    app.body
        .load("| a | b |\n| --- | --- |\n| 1 | 2 |\n\nA paragraph of words.");
}

fn busy_tasks(app: &mut App) {
    app.show_context = true;
    app.tasks = vec![super::TaskRow {
        note_id: "tasks".to_owned(),
        note_title: "Tasks".to_owned(),
        line: 0,
        done: false,
        due: super::due::Due::of("plan 2026-01-01"),
        priority: Some(super::taskmeta::Priority::One),
        depth: 0,
        parent: None,
        kids: (0, 0),
        text: "plan a trip with a very long name !1 2026-01-01".to_owned(),
    }];
    app.task_pick = Some(("tasks".to_owned(), 0));
    app.task_search = true;
    let _ = app.update(Message::ShowTaskView(super::TaskView::Open));
    let _ = app.update(Message::ShowTasks);
}

fn busy_habits(app: &mut App) {
    app.show_context = true;
    app.habits = vec![super::habits::Habit {
        name: "Meditate for a good while every day".to_owned(),
        schedule: super::habits::Schedule::DAILY,
        target: 1,
        at: None,
        id: String::new(),
        line: 0,
    }];
    app.habit_open = Some("meditate for a good while every day".to_owned());
    // Asking about removing it, which is a line of words in the right panel.
    app.habit_confirm = app.habit_open.clone();
    let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
    let _ = app.update(Message::ShowTasks);
}

fn busy_chat(app: &mut App) {
    app.show_context = true;
    app.catalog = vec![summary("a", &[]), summary("b", &[])];
    app.chats = vec![ambient_cli::ConversationSummary {
        id: "g".to_owned(),
        label: "A group with a long name for everyone".to_owned(),
        other: String::new(),
        members: 4,
        started: true,
        others: vec![
            "k1xxxxxxxx".to_owned(),
            "k2xxxxxxxx".to_owned(),
            "k3xxxxxxxx".to_owned(),
        ],
    }];
    app.chat_id = Some("g".to_owned());
    app.chat_search = true;
    app.add_menu_open = true;
    let _ = app.update(Message::ShowChat);
}

fn busy_settings(app: &mut App) {
    app.backup_plan = super::backups::Plan::RECOMMENDED;
    app.keep_custom = true;
    app.backup_plan.sealed = true;
    app.restore_from = "/media/a/long/path/to/a/backup/folder/that/goes/on/and/on".to_owned();
    app.restore_phrase = "word ".repeat(24);
    app.backup_problem =
        "The drive is not there, or it has no room. Plug it in, or choose another place."
            .to_owned();
    let _ = app.update(Message::ShowSettings);
}

fn busy_day(app: &mut App) {
    app.show_context = true;
    let today = app.clock.today.to_string();
    let task = |line: usize, due: &str| super::TaskRow {
        note_id: "t".to_owned(),
        note_title: "Tasks".to_owned(),
        line,
        done: false,
        due: super::due::Due::of(due),
        priority: None,
        depth: 0,
        parent: None,
        kids: (0, 0),
        text: format!("a task with a long name that goes on {due}"),
    };
    app.tasks = vec![
        task(0, &format!("{today} 09:00")),
        task(1, &format!("{today} 17:45")),
        task(2, &today),
    ];
    app.habits = vec![super::habits::Habit {
        name: "Meditate for a good while every day".to_owned(),
        schedule: super::habits::Schedule::DAILY,
        target: 8,
        at: Some(7 * 60 + 30),
        id: String::new(),
        line: 0,
    }];
    let _ = app.update(Message::Chain(vec![
        Message::ShowTaskMode(super::TaskMode::Calendar),
        Message::CalMode(super::calendar::CalMode::Day),
    ]));
    let _ = app.update(Message::ShowTasks);
}

fn busy_habits_note(app: &mut App) {
    app.show_context = true;
    app.habits_note_open = true;
    let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
    app.habits_note_open = true;
    let _ = app.update(Message::ShowTasks);
    app.habits_note_open = true;
}

fn busy_calendar(app: &mut App) {
    app.show_context = true;
    let today = app.clock.today.to_string();
    let task = |line: usize, due: &str| super::TaskRow {
        note_id: "t".to_owned(),
        note_title: "Tasks".to_owned(),
        line,
        done: false,
        due: super::due::Due::of(due),
        priority: None,
        depth: 0,
        parent: None,
        kids: (0, 0),
        text: format!("a task with a rather long name that goes on {due}"),
    };
    app.tasks = (0..9)
        .map(|line| task(line, &format!("{today} 0{}:30", line % 9)))
        .collect();
    app.cal_day = None;
    let _ = app.update(Message::ShowTaskMode(super::TaskMode::Calendar));
    let _ = app.update(Message::ShowTasks);
}

fn busy_calendar_week(app: &mut App) {
    busy_calendar(app);
    app.cal_mode = super::calendar::CalMode::Week;
}

/// A group in view as a board, with long titles and synopses, many notes, and a target.
fn busy_group_board(app: &mut App) {
    app.catalog = (0..14)
        .map(|n| {
            let mut note =
                super::app_tests::summary(&format!("n{n}"), &["Legendarium/Stories/Epic 1"]);
            note.title = format!("Chapter {n} with a rather long title that keeps going on");
            note.synopsis = "Maya finds the lantern in the old tower and does not tell anyone, \
                which she will regret when the lights go out in the valley below."
                .to_owned();
            note.status = "Revised".to_owned();
            note.words = 1_234 * (n + 1);
            note
        })
        .collect();
    app.tag = Some("legendarium".to_owned());
    app.targets.insert("legendarium".to_owned(), 500_000);
    app.refresh_shown();
    app.show_group_view(Some(super::group_view::GroupView::Board));
}

/// A group written as one page, with long notes and a long title.
fn busy_group_edit(app: &mut App) {
    busy_group_board(app);
    app.show_group_view(None);
    let _ = app.update(Message::ShowGroupEdit(true));
}

/// A note written with another beside it, both long.
fn busy_split(app: &mut App) {
    busy_group_board(app);
    app.show_group_view(None);
    app.tag = None;
    app.reference = Some("n3".to_owned());
    let _ = app.update(Message::ShowNotes);
    app.body
        .load(&"A long paragraph of the note being written. ".repeat(40));
    app.beside = Some(super::split_view::Beside {
        id: "n3".to_owned(),
        title: "A note with a rather long title that is read beside the writing".to_owned(),
        prose: "A long paragraph of the note read beside. ".repeat(60),
    });
}

/// A book's pages in the preview, with a long name.
fn busy_preview(app: &mut App) {
    busy_group_board(app);
    app.show_group_view(None);
    app.tag = Some("legendarium".to_owned());
    app.refresh_shown();
    let _ = app.update(Message::PreviewOpen(super::export_view::Subject::Group));
}

fn busy_group_outline(app: &mut App) {
    busy_group_board(app);
    app.show_group_view(Some(super::group_view::GroupView::Outline));
}

fn busy_menu(app: &mut App) {
    // At the far corner, so the menu has to be kept inside the window to stay clear of its edge.
    super::context::note_pointer(Point::new(5000.0, 5000.0));
    app.open_context(super::context::Target::Note("a".to_owned()));
}

fn busy_spelling(app: &mut App) {
    app.my_words = (0..150)
        .map(|n| format!("wordnumber{}", "x".repeat(n % 40 + 3)))
        .collect();
    app.words_find = "word".to_owned();
    let _ = app.update(Message::ShowSettings);
}

fn busy_welcome(app: &mut App) {
    app.backup_plan = super::backups::Plan::RECOMMENDED;
    app.welcome = Some(super::WelcomeStep::Backup);
}

/// Busy states: the screens with plenty in them, which is when a layout that works when it is
/// empty runs out of room.
fn busy_states() -> Vec<Busy> {
    vec![
        (
            "a note with a long title, many tags, a link, and links",
            Box::new(busy_note),
        ),
        (
            "tasks with one picked and the panel open",
            Box::new(busy_tasks),
        ),
        ("habits with one open", Box::new(busy_habits)),
        ("a group chat with the add menu open", Box::new(busy_chat)),
        (
            "settings with the backup choices and a notice",
            Box::new(busy_settings),
        ),
        ("the day with tasks and a habit by time", Box::new(busy_day)),
        (
            "the Habits note card over the Habits view",
            Box::new(busy_habits_note),
        ),
        (
            "the calendar by the month, with a crowded day",
            Box::new(busy_calendar),
        ),
        (
            "the calendar by the week, with a crowded day",
            Box::new(busy_calendar_week),
        ),
        (
            "a group as a board, with many notes and a target",
            Box::new(busy_group_board),
        ),
        (
            "a group as an outline, with many notes",
            Box::new(busy_group_outline),
        ),
        ("a group written as one page", Box::new(busy_group_edit)),
        ("a note with another beside it", Box::new(busy_split)),
        ("a book's pages in the preview", Box::new(busy_preview)),
        ("a right-press menu in the far corner", Box::new(busy_menu)),
        ("settings with many personal words", Box::new(busy_spelling)),
        ("the welcome backup step", Box::new(busy_welcome)),
    ]
}

#[test]
fn the_busy_screens_do_not_run_past_the_right_edge_at_any_width() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-busy");
    let mut screen = Headless::new();
    let mut found: Vec<String> = Vec::new();
    for width in WIDTHS {
        let size = Size::new(width, 760.0);
        let _ = app.update(Message::Resized(size));
        wide_or_not(&mut app, width);
        for (name, set) in busy_states() {
            set(&mut app);
            let (root, scrollers) = screen.layout(&app, size);
            let mut edge = Vec::new();
            past_the_right_edge(&root, Point::ORIGIN, width, &scrollers, 0, &mut edge);
            for line in edge {
                found.push(format!("{name} at {width:.0}: {line}"));
            }
            // Put it back for the next state.
            app.welcome = None;
            app.add_menu_open = false;
            app.chat_search = false;
            app.task_search = false;
            app.backup_problem.clear();
            app.habit_open = None;
            app.habit_confirm = None;
            app.habits_note_open = false;
            app.cal_mode = super::calendar::CalMode::Month;
            app.group_view = None;
            app.leave_group_edit();
            app.reference = None;
            app.beside = None;
            app.preview = None;
            app.export_open = None;
            app.tag = None;
            app.cal_day = None;
            app.context = None;
            app.task_pick = None;
            let _ = app.update(Message::ShowNotes);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        found.is_empty(),
        "past the right edge:\n{}",
        found.join("\n")
    );
}

/// How far down the line under the bar of a page is. A bar that is much taller than a line or two
/// has run out of room for what is in it.
fn bar_height(screen: &mut Headless, app: &App, size: Size) -> f32 {
    fn rule_y(node: &Node, at: Point, out: &mut Vec<f32>) {
        let b = node.bounds();
        let (x, y) = (at.x + b.x, at.y + b.y);
        if b.height <= 1.5 && b.width > 400.0 && x > 200.0 && y > 20.0 {
            out.push(y);
        }
        for child in node.children() {
            rule_y(child, Point::new(x, y), out);
        }
    }
    let (root, _) = screen.layout(app, size);
    let mut ys = Vec::new();
    rule_y(&root, Point::ORIGIN, &mut ys);
    ys.iter().copied().fold(f32::MAX, f32::min)
}

/// The bar over a note goes to two lines when the page is narrow, and its title keeps room to be
/// a title. With a few tags it is a line or two, and with many it is still not a tower.
#[test]
fn the_bars_stay_a_line_or_two_tall_and_the_note_title_keeps_its_room() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-bar-heights");
    let mut screen = Headless::new();
    for width in [1400.0_f32, 1100.0, 1019.0, 900.0, 760.0, 720.0] {
        let size = Size::new(width, 760.0);
        let _ = app.update(Message::Resized(size));
        wide_or_not(&mut app, width);
        let states = busy_states();
        for (at, limit) in [(0_usize, 150.0_f32), (1, 100.0), (3, 100.0)] {
            states[at].1(&mut app);
            if at == 0 {
                // A note with two tags is a line or two.
                app.tags.truncate(2);
                // Wide enough for one line it is one line. Narrower, the tags have a line under the
                // title and may wrap once there, which is still a bar and not a tower.
                let one_line = app.pane_inner() >= super::BAR_ONE_ROW;
                let most = if one_line { 80.0 } else { 125.0 };
                let bar = bar_height(&mut screen, &app, size);
                assert!(bar <= most, "two tags at {width}: the bar is {bar} tall");
                // The title field has room to show a title.
                app.tags = [
                    "Novel/Part 1",
                    "research",
                    "follow-up",
                    "people/clinic",
                    "later",
                ]
                .iter()
                .map(|tag| (*tag).to_owned())
                .collect();
            }
            let bar = bar_height(&mut screen, &app, size);
            assert!(bar <= limit, "state {at} at {width}: the bar is {bar} tall");
            app.add_menu_open = false;
            app.chat_search = false;
            app.task_search = false;
            app.task_pick = None;
            let _ = app.update(Message::ShowNotes);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// While a page fades in, a veil is drawn over it, and over the page only: the left panel is
/// not covered, and nothing past the right edge appears.
#[test]
fn a_page_fading_in_is_drawn_without_covering_the_left_panel_or_running_over() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-fade");
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1100.0);
    app.motion = super::profile::Motion::On;
    let _ = app.update(Message::ShowNotes);
    let _ = app.update(Message::ShowTasks);
    assert!(app.veil().is_some());
    let mut screen = Headless::new();
    let (root, scrollers) = screen.layout(&app, size);
    let mut edge = Vec::new();
    past_the_right_edge(&root, Point::ORIGIN, 1100.0, &scrollers, 0, &mut edge);
    assert!(edge.is_empty(), "{edge:?}");
    screen.draw(&app, size);
    let _ = std::fs::remove_dir_all(&dir);
}

/// How far down each single line of text in the middle of the window is, from the top: the
/// title, then the lines of writing.
fn line_ys(screen: &mut Headless, app: &App, size: Size) -> Vec<i32> {
    #[allow(clippy::cast_possible_truncation)]
    fn find(node: &Node, at: Point, out: &mut Vec<i32>) {
        let b = node.bounds();
        let (x, y) = (at.x + b.x, at.y + b.y);
        if b.width > 250.0 && (18.0..34.0).contains(&b.height) && y > 60.0 && x > 200.0 {
            out.push(y as i32);
        }
        for child in node.children() {
            find(child, Point::new(x, y), out);
        }
    }
    let (root, _) = screen.layout(app, size);
    let mut found = Vec::new();
    find(&root, Point::ORIGIN, &mut found);
    found.sort_unstable();
    found.dedup();
    found
}

/// The note suggestions after `[[` float over the page. They used to sit in the flow above it
/// and move the writing down while typing.
#[test]
fn the_link_suggestions_float_and_do_not_move_the_page() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-link-menu");
    let size = Size::new(1400.0, 800.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1400.0);
    app.catalog = vec![summary("alpha", &[]), summary("beta", &[])];
    let _ = app.update(Message::NewNote);
    let text = "First line of writing\n\nsee [[al";
    app.body.load(text);
    let mut screen = Headless::new();
    // The caret at the end of an open `[[`: the menu is up.
    app.body.place_byte(text.len());
    assert!(super::markdown::open_wiki(&app.body.text(), app.body.caret_byte()).is_some());
    let open = line_ys(&mut screen, &app, size);
    screen.draw(&app, size);
    // The caret on the first line: no menu.
    app.body.place_byte(2);
    assert!(super::markdown::open_wiki(&app.body.text(), app.body.caret_byte()).is_none());
    let closed = line_ys(&mut screen, &app, size);
    assert!(open.len() >= 2, "{open:?}");
    // The lines above the one being typed in are where they were.
    assert_eq!(
        open.iter().take(2).collect::<Vec<_>>(),
        closed.iter().take(2).collect::<Vec<_>>(),
        "the writing does not move when the menu opens"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The menu on a right-press: what it offers, that it opens on a real right-press of a row, that
/// it stays inside the window, and that a press on an item runs it and a press elsewhere closes it.
#[test]
fn the_right_press_menu_opens_on_a_row_stays_in_the_window_and_runs_an_item() {
    use super::context::Target;
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-context");
    let size = Size::new(1400.0, 800.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1400.0);
    let mut notes = Vec::new();
    for title in ["Alpha", "Bravo"] {
        notes = super::write_snapshot(&dir, None, title, "words")
            .expect("write")
            .1;
    }
    let _ = app.update(Message::Applied(Ok(notes)));
    let _ = app.update(Message::ShowNotes);
    let mut screen = Headless::new();
    // A real right-press somewhere down the list opens the menu for a note.
    let mut opened = None;
    let mut y = 110.0;
    while y < 500.0 && opened.is_none() {
        let sent = screen.right_click(&app, size, Point::new(120.0, y));
        opened = sent.into_iter().find_map(|message| match message {
            Message::OpenContext(Target::Note(id)) => Some(id),
            _ => None,
        });
        y += 8.0;
    }
    let id = opened.expect("a right-press on a note row opens its menu");
    // At the far corner it is kept inside the window.
    super::context::note_pointer(Point::new(5000.0, 5000.0));
    let _ = app.update(Message::OpenContext(Target::Note(id.clone())));
    let (root, scrollers) = screen.layout(&app, size);
    let mut edge = Vec::new();
    past_the_right_edge(&root, Point::ORIGIN, size.width, &scrollers, 0, &mut edge);
    assert!(edge.is_empty(), "{edge:?}");
    // At a place, the first item is just inside its top left corner, and pressing it runs it.
    super::context::note_pointer(Point::new(300.0, 200.0));
    let _ = app.update(Message::OpenContext(Target::Note(id.clone())));
    let sent = screen.click(&app, size, Point::new(330.0, 222.0));
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::ContextRun(0))),
        "{sent:?}"
    );
    let _ = app.update(Message::ContextRun(0));
    assert!(app.context.is_none(), "the menu closes");
    assert_eq!(
        app.selected.as_deref(),
        Some(id.as_str()),
        "Open opened the note"
    );
    // A press outside the menu closes it.
    let _ = app.update(Message::OpenContext(Target::Note(id)));
    let sent = screen.click(&app, size, Point::new(1000.0, 700.0));
    assert!(
        sent.iter()
            .any(|message| matches!(message, Message::CloseOverlays)),
        "{sent:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pixels of a frame with the note's editor focused, or not, to see whether a caret is drawn.
fn frame_pixels(
    app: &App,
    size: Size,
    whole: Size<u32>,
    focus: bool,
    renderer: &mut iced::Renderer,
) -> Vec<u8> {
    use iced::advanced::renderer::Headless as _;
    let theme = super::theme(app);
    let mut ui = UserInterface::build(app.view(), size, Cache::new(), renderer);
    if focus {
        let mut op =
            iced::advanced::widget::operation::focusable::focus(iced::widget::Id::new("note-body"));
        ui.operate(renderer, &mut op);
    }
    ui.draw(
        renderer,
        &theme,
        &renderer::Style {
            text_color: Color::BLACK,
        },
        mouse::Cursor::Unavailable,
    );
    renderer.screenshot(whole, 1.0, Color::WHITE)
}

/// The writing page can be focused, and a focused page draws its caret. The line being typed in is
/// inside a wrapper, and when the wrapper did not pass an operation to what is in it, `focus` never
/// found the editor: it was never focused, and there was no caret until a key was pressed.
#[test]
fn the_caret_is_drawn_in_the_note_on_an_empty_line_a_word_and_an_empty_note() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-caret");
    let mut screen = Headless::new();
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1100.0);
    let _ = app.update(Message::NewNote);
    for (label, text, line, column) in [
        ("an empty line", "hello\n\nworld", 1_usize, 0_usize),
        ("the end of a word", "hello world", 0, 11),
        ("the middle of a word", "hello world", 0, 3),
        ("an empty note", "", 0, 0),
    ] {
        app.body.load(text);
        app.body.place(iced::widget::text_editor::Cursor {
            position: iced::widget::text_editor::Position { line, column },
            selection: None,
        });
        let off = frame_pixels(
            &app,
            size,
            Size::new(1100, 760),
            false,
            &mut screen.renderer,
        );
        let on = frame_pixels(&app, size, Size::new(1100, 760), true, &mut screen.renderer);
        let differ = off.iter().zip(&on).filter(|(a, b)| a != b).count();
        assert!(differ > 0, "no caret is drawn on {label}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The suggestions after `[[` and `[[#` are drawn. They are an overlay of something deep in the
/// writing page, and one wrapper on the way up did not pass overlays on, so they were never seen.
#[test]
fn the_suggestions_after_a_double_bracket_are_drawn_for_notes_and_for_groups() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-menu-drawn");
    let mut screen = Headless::new();
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1100.0);
    app.catalog = vec![
        summary("alpha", &["Legendarium/Stories"]),
        summary("beta", &["short-stories"]),
    ];
    let _ = app.update(Message::NewNote);
    let shot = |app: &mut App, screen: &mut Headless, text: &str| {
        app.body.load(text);
        app.body.place_byte(text.len());
        frame_pixels(app, size, Size::new(1100, 760), true, &mut screen.renderer)
    };
    let closed = shot(&mut app, &mut screen, "see x");
    for text in ["see [[", "see [[#", "see [[al"] {
        let open = shot(&mut app, &mut screen, text);
        // Under the line the text is on, where the card floats, the page is not as it was.
        let mut differ = 0_usize;
        for y in 215..600_usize {
            for x in 330..800_usize {
                let at = (y * 1100 + x) * 4;
                if open[at..at + 3] != closed[at..at + 3] {
                    differ += 1;
                }
            }
        }
        assert!(
            differ > 1_000,
            "no suggestions are drawn after {text:?}: {differ}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tags and the links of a note are two dropdowns in the bar, and each draws a card when it is
/// open, with the field and what the note has in it.
#[test]
fn the_tag_and_link_dropdowns_in_the_note_bar_are_drawn_when_open() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-meta-drawn");
    let mut screen = Headless::new();
    let size = Size::new(1100.0, 760.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1100.0);
    let _ = app.update(Message::NewNote);
    app.tags = vec!["Novel/Part 1".to_owned(), "research".to_owned()];
    let shot = |app: &App, screen: &mut Headless| {
        frame_pixels(app, size, Size::new(1100, 760), false, &mut screen.renderer)
    };
    let closed = shot(&app, &mut screen);
    for kind in [
        super::MetaMenu::Tags,
        super::MetaMenu::Links,
        super::MetaMenu::About,
    ] {
        let _ = app.update(Message::ToggleMetaMenu(kind));
        let open = shot(&app, &mut screen);
        let differ = open
            .chunks(4)
            .zip(closed.chunks(4))
            .filter(|(a, b)| a[..3] != b[..3])
            .count();
        assert!(differ > 500, "{kind:?} draws no card: {differ}");
        let _ = app.update(Message::CloseMetaMenu);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A group written as one page knows where each note begins, so the scroll can go to the caret.
/// The offset it works out is the real distance down the page, found by laying the page out.
#[test]
fn a_group_written_as_one_page_knows_where_each_note_begins() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-group-edit");
    let mut screen = Headless::new();
    let size = Size::new(1200.0, 800.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1200.0);
    let para = "A paragraph of words that is long enough to wrap around the page more than once, \
        and another sentence so it wraps a few more times before it stops.";
    let mut ids = Vec::new();
    for n in 0..6 {
        let body = ambient_cli::join_note_tags(
            &format!(
                "# Heading {n}\n\n{para}\n\n- one\n- two\n\n{}",
                para.repeat(n + 1)
            ),
            &["Novel/Part 1".to_owned()],
        );
        let (id, _) =
            super::write_snapshot(&dir, None, &format!("Chapter {n}"), &body).expect("note");
        ids.push(id);
    }
    app.adopt_open_book(ambient_cli::Notebook::open(&dir).expect("open"));
    let _ = app.update(Message::PickTag(Some("novel".to_owned())));
    let _ = app.update(Message::ShowGroupEdit(true));
    for active in [0_usize, 2, 5] {
        let _ = app.update(Message::GroupOpenNote(ids[active].clone()));
        assert_eq!(app.selected.as_deref(), Some(ids[active].as_str()));
        let (_, scrollers) = screen.layout(&app, size);
        let content = scrollers
            .iter()
            .filter(|area| area.width > 650.0)
            .map(|area| area.height)
            .fold(0.0_f32, f32::max);
        let last = app.group_quiet.last().expect("the last note");
        // Where the last note begins, and how tall it is, make the whole page.
        let page = if active == 5 {
            // The editor's own height is the last of it, so use what is before it.
            None
        } else {
            Some(app.group_offset(&last.id) + 44.0 + 8.0 + last.height)
        };
        if let Some(page) = page {
            assert!(
                (page - content).abs() < 2.0,
                "with note {active} being written the page is {content} tall and was worked out to be {page}"
            );
        }
        screen.draw(&app, size);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The preview draws the pages: a spread of paper with the words of the book on it.
#[test]
fn the_preview_draws_a_spread_of_pages_with_words_on_them() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-preview");
    let mut screen = Headless::new();
    let size = Size::new(1300.0, 800.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1300.0);
    busy_preview(&mut app);
    assert!(app.preview.is_some());
    let _ = app.update(Message::PreviewStep(1));
    let shot = frame_pixels(
        &app,
        size,
        Size::new(1300, 800),
        false,
        &mut screen.renderer,
    );
    // Paper is light and words are dark. The middle of the window has plenty of both.
    let (mut paper, mut ink) = (0_usize, 0_usize);
    for y in 150..650_usize {
        for x in 500..1000_usize {
            let at = (y * 1300 + x) * 4;
            let level = u32::from(shot[at]) + u32::from(shot[at + 1]) + u32::from(shot[at + 2]);
            if level > 700 {
                paper += 1;
            } else if level < 250 {
                ink += 1;
            }
        }
    }
    assert!(paper > 20_000, "no paper is drawn: {paper}");
    assert!(ink > 300, "no words are drawn: {ink}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn group_hub_draws_labelled_tiles_in_both_themes() {
    let _turn = super::tests_support::one_at_a_time();
    let (mut app, dir) = app_in("headless-hub");
    let mut screen = Headless::new();
    let size = Size::new(1300.0, 800.0);
    let _ = app.update(Message::Resized(size));
    wide_or_not(&mut app, 1300.0);
    busy_group_board(&mut app);
    let mut shots = Vec::new();
    for dark in [true, false] {
        app.appearance = if dark {
            super::profile::Appearance::Dark
        } else {
            super::profile::Appearance::Light
        };
        shots.push(frame_pixels(
            &app,
            size,
            Size::new(1300, 800),
            false,
            &mut screen.renderer,
        ));
    }
    // The two themes must differ, and neither may be blank.
    assert_ne!(shots.first(), shots.get(1));
    assert!(shots.iter().all(|s| s.iter().any(|b| *b != s[0])));
    let _ = std::fs::remove_dir_all(&dir);
}
