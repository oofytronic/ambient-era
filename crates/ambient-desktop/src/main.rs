//! Linux notes window.
//!
//! Iced draws the controls in a system window. There is no webview. The folder
//! is the same one the `ambient` CLI uses. Pass a path, or it uses `./notebook`.
//! Sync, pairing, and chat call `ambient-cli`. This file does not seal events.
//! The relay it can start is cleartext on `127.0.0.1` only.

use group_view::GroupView;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ambient_cli::{Draft, NoteSummary, Notebook};
use iced::clipboard;
use iced::keyboard::Key;
use iced::widget::canvas;
use iced::widget::image as iced_image;
use iced::widget::{
    button, checkbox, column, container, mouse_area, row, scrollable, space, stack, text,
    text_editor, text_input, tooltip,
};
use iced::{Color, Element, Fill, Font, Size, Task, Theme};
use image::ImageEncoder;
use qrcode::QrCode;

mod accent;
mod backups;
mod book_preview;
mod calendar;
mod clock;
mod context;
mod dates;
mod due;
mod entries;
mod entry_view;
mod export;
mod export_view;
mod files;
mod group_edit;
mod group_view;
mod habit_view;
mod habits;
mod lane;
mod markdown;
mod panels;
mod profile;
mod split_view;
mod table;
mod taskmeta;
mod zone;

use markdown::FormatKind;

const SANS_BYTES: &[u8] = include_bytes!("../fonts/DMSans-Regular.ttf");
const SANS_BOLD_BYTES: &[u8] = include_bytes!("../fonts/DMSans-Bold.ttf");
const SANS_ITALIC_BYTES: &[u8] = include_bytes!("../fonts/DMSans-Italic.ttf");
const SERIF_BYTES: &[u8] = include_bytes!("../fonts/CrimsonPro-Regular.ttf");
const SERIF_BOLD_BYTES: &[u8] = include_bytes!("../fonts/CrimsonPro-Bold.ttf");
const SERIF_ITALIC_BYTES: &[u8] = include_bytes!("../fonts/CrimsonPro-Italic.ttf");
const SERIF_BOLD_ITALIC_BYTES: &[u8] = include_bytes!("../fonts/CrimsonPro-BoldItalic.ttf");

fn sans() -> Font {
    Font::with_name("DM Sans 9pt")
}

fn serif() -> Font {
    Font::with_name("Crimson Pro")
}

/// The notebook folder: the first thing on the command line, or `notebook` here.
fn notebook_dir() -> PathBuf {
    std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("notebook"), PathBuf::from)
}

fn main() -> iced::Result {
    // The window opens where and how big it was left, if that was kept and makes sense.
    let place = profile::load_window(&notebook_dir());
    let size = place.map_or((1280.0, 820.0), |place| (place.width, place.height));
    let mut app = iced::application(App::boot, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .window_size(size);
    if let Some((x, y)) = place.and_then(|place| place.at) {
        app = app.position(iced::window::Position::Specific(iced::Point::new(x, y)));
    }
    app.theme(theme)
        .default_font(sans())
        .font(SANS_BYTES)
        .font(SANS_BOLD_BYTES)
        .font(SANS_ITALIC_BYTES)
        .font(SERIF_BYTES)
        .font(SERIF_BOLD_BYTES)
        .font(SERIF_ITALIC_BYTES)
        .font(SERIF_BOLD_ITALIC_BYTES)
        .run()
}

fn theme(app: &App) -> Theme {
    let ink = Ink::from_dark(app.is_dark());
    Theme::custom(
        if app.is_dark() {
            "parchment-dark"
        } else {
            "parchment-light"
        },
        iced::theme::Palette {
            background: ink.bg,
            text: ink.text,
            primary: ink.accent,
            success: Color::from_rgb8(46, 140, 96),
            warning: Color::from_rgb8(176, 122, 48),
            danger: Color::from_rgb8(184, 78, 62),
        },
    )
}

#[allow(clippy::struct_excessive_bools)]
struct App {
    dir: PathBuf,
    notebook: Option<Notebook>,
    /// Generation of `notebook`. An older snapshot is never installed over a newer one.
    book_gen: u64,
    search_hits: Option<Vec<NoteSummary>>,
    open_error: String,
    catalog: Vec<NoteSummary>,
    notes: Vec<NoteSummary>,
    tasks: Vec<TaskRow>,
    query: String,
    tag: Option<String>,
    selected: Option<String>,
    title_text: String,
    body: markdown::NoteBody,
    conflicts: Vec<(String, String, String)>,
    note_writer: String,
    message: String,
    screen: Screen,
    chats: Vec<ambient_cli::ConversationSummary>,
    chat_id: Option<String>,
    devices: Vec<ambient_cli::DeviceLine>,
    chat: Vec<ChatBubble>,
    draft_editor: text_editor::Content,
    my_card: String,
    their_card: String,
    /// Link pasted to add someone to the open conversation.
    add_draft: String,
    /// The add field is open.
    adding: bool,
    /// A name for the person being added. This computer only.
    add_call: String,
    /// A person the header is asking about, and which question is open.
    member_ask: Option<(String, MemberAsk)>,
    relay_ready: bool,
    relay_ours: bool,
    sync_open: bool,
    sync_detail: String,
    pending: bool,
    net_mode: ambient_cli::NetMode,
    pin_draft: String,
    backup_draft: String,
    advanced: bool,
    net_up: bool,
    unsaved: Vec<(Option<String>, String, String)>,
    disk_title: String,
    disk_body: String,
    recovery_phrase: String,
    restore_phrase: String,
    /// Where the recovery file is: a backup folder, or the file itself.
    restore_from: String,
    contact_link: String,
    /// This folder's contact signing key, hex.
    contact_key: String,
    show_qr: bool,
    qr_bytes: Option<Vec<u8>>,
    unlock_input: String,
    sheet: Sheet,
    appearance: profile::Appearance,
    system_dark: bool,
    /// Whether things in the window move, and whether the computer asks for less movement.
    motion: profile::Motion,
    accent: accent::Accent,
    system_still: bool,
    /// When the page last changed tabs, while it is still fading in.
    fade: Option<Instant>,
    loaded: bool,
    saving: bool,
    save_again: bool,
    save_token: u64,
    your_name: String,
    /// One line on the card. This computer offers it with the name.
    card_line: String,
    device_draft: String,
    name_draft: String,
    line_draft: String,
    call_draft: String,
    wipe_draft: String,
    aliases: BTreeMap<String, String>,
    /// A name for a person's signing key. This computer only. Not the conversation's name.
    people: BTreeMap<String, String>,
    /// The one line a person's card offered. Keyed by the same signing key. This computer only.
    card_lines: BTreeMap<String, String>,
    /// Words this person added to the spellchecker. Kept on this computer, in `dictionary`.
    my_words: BTreeSet<String>,
    /// The search box and the add box over the personal words in Settings.
    words_find: String,
    words_new: String,
    /// Where backups go, as typed. Empty until the person chooses, and then the default is used.
    backup_to: String,
    /// When the last backup finished, in unix milliseconds, or zero.
    backup_at: u64,
    /// A copy is being made. It holds both locks, so a second one waits for this one.
    backup_busy: bool,
    /// What the person asked for, and why the last automatic one could not be made. A problem
    /// stays until they decide, and no more are made until then.
    backup_plan: backups::Plan,
    backup_problem: String,
    /// The copy now being made is one the program started, not one the person pressed.
    backup_auto_run: bool,
    /// Whether "Custom" is the number of copies chosen, and what is typed in it.
    keep_custom: bool,
    keep_draft: String,
    syncing: bool,
    edited_at: Option<Instant>,
    /// Bumps when the pause wait starts over, so a late wake cannot save another note.
    pause_token: u64,
    pause_armed: bool,
    /// Bumps when the search wait starts over. Only the latest query is run.
    search_token: u64,
    search_armed: bool,
    scroll_token: u64,
    scroll_armed: bool,
    writes: u64,
    size: Size,
    detail: bool,
    pending_files: Vec<PathBuf>,
    task_draft: String,
    confirm_delete: bool,
    send_open: bool,
    send_choice: Option<String>,
    boot_at: Instant,
    breeze_frame: u32,
    /// Byte where the current drag started. Empty when the mouse is up.
    drag_from: Option<usize>,
    /// Previous press: when, byte, and how many clicks landed on that line.
    last_press: Option<(Instant, usize, u8)>,
    /// Steps for the note that is open. Not written into the log.
    history: NoteHistory,
    /// Set after a new folder is created, until the welcome is finished.
    welcome: Option<WelcomeStep>,
    /// False only until the first welcome is finished. Older folders stay true.
    seen: bool,
    task_query: String,
    /// Note id and checkbox line being renamed in the task list.
    task_rename: Option<(String, usize)>,
    task_rename_text: String,
    /// Last line and clock label for each conversation. Display only.
    chat_last: BTreeMap<String, (String, String)>,
    /// How many messages each conversation had last time the list was read.
    chat_count: BTreeMap<String, usize>,
    /// The conversations that cite each note, by the note's id.
    chat_cited: BTreeMap<String, Vec<String>>,
    /// What was said in each conversation, for the palette to search.
    chat_texts: BTreeMap<String, Vec<String>>,
    /// How many this computer has already looked at. A local file, not the log.
    seen_count: BTreeMap<String, usize>,
    chat_query: String,
    hide_done: bool,
    confirm_clear: bool,
    /// The Tasks note is shown over the Tasks tab.
    tasks_note_open: bool,
    /// The Habits note, shown over the Habits view as the Tasks note is over the Tasks tab.
    habits_note_open: bool,
    /// The due moment of the task being edited.
    edit_due: DueDraft,
    /// The due moment picked for the task being added.
    new_due: DueDraft,
    /// Whose due date the calendar is choosing, when it is open.
    cal: Option<CalFor>,
    /// The month the calendar is showing.
    cal_month: (i32, u32),
    /// What the Tasks tab is showing.
    task_view: TaskView,
    task_mode: TaskMode,
    /// What the clock said when it was last read: the day, the minute, and the zone. Everything
    /// on a screen is worked out from this one reading, so it all agrees about now.
    clock: clock::Clock,
    /// The zone file that reading used, kept to tell when the system's zone changes.
    zone: zone::Zone,
    /// The zone's name, when the system gave one.
    zone_name: Option<String>,
    /// Times read `3:42 PM` when true and `15:42` when false.
    hour12: bool,
    /// Weeks begin on Monday in the calendar when true, on Sunday when false.
    week_monday: bool,
    /// The zone the person lives in, by name. Empty until the first named zone is seen.
    home_zone: String,
    /// Set while this computer is somewhere other than home.
    trip: Option<clock::Trip>,
    /// The zone a trip notice was put away for, so it does not come back until the zone changes.
    trip_dismissed: Option<String>,
    /// A reading to keep. Only tests set it, so they do not depend on the day they run.
    pinned_clock: Option<clock::Clock>,
    find_open: bool,
    find_query: String,
    /// The replace field of the find bar is showing.
    replace_open: bool,
    replace_text: String,
    /// Only notes changed within this long are listed.
    date_filter: DateFilter,
    /// Index of the current find hit. `usize::MAX` means the next jump starts at the first.
    find_at: usize,
    command_down: bool,
    shift_down: bool,
    /// True only while the button that started a selection is still down.
    pointer_down: bool,
    /// Where that press landed. A small move is still a click.
    press_x: f32,
    press_y: f32,
    /// The pointer moved far enough to be a drag, not a click.
    dragged: bool,
    /// This press already chose a word, a line, or a shift range.
    kept_click: bool,
    note_search: bool,
    task_search: bool,
    chat_search: bool,
    /// Writing with nothing else in view: the panels are away and the title is small.
    focus: bool,
    /// The right panel shows this note's settings, not its links.
    /// Groups the owner has folded in the list. Kept in `folds` on this computer.
    folded: BTreeSet<String>,
    /// Notes held at the top of the list. A local bookmark, never sent.
    pinned: Vec<String>,
    /// The command palette: what has been typed, while it is open. It is a way to reach what is
    /// already in the window and writes nothing of its own.
    palette: Option<String>,
    palette_pick: usize,
    /// The quick capture box: what has been typed, while it is open, and whether it is a task.
    capture: Option<String>,
    capture_task: bool,
    /// The list of templates a new note can start from.
    templates_open: bool,
    /// The card that says what to export a group or a note as, while it is open.
    export_open: Option<export_view::Subject>,
    /// The card is on the page of a book's settings, and what a book was last made with.
    export_book: bool,
    /// A book's pages on the screen, while they are being looked at.
    preview: Option<book_preview::Preview>,
    book: profile::BookSettings,
    /// Renaming or merging a group: its key, and the new name as typed.
    rename: Option<(String, String)>,
    /// The graph limited to one group, by its key, and how it is panned and zoomed.
    graph_group: Option<String>,
    /// Facts about a note the settings panel leaves out, and whether the list of them is open.
    hidden_props: BTreeSet<String>,
    /// The task whose snooze choices are open, and the task a subtask is being typed under.
    snooze_open: Option<(String, usize)>,
    /// The habits in the Habits note, and the check-ins this computer has for them.
    habits: Vec<habits::Habit>,
    habit_log: BTreeMap<String, habits::Counts>,
    /// The habit shown with its month, which month, and what is typed to add one.
    habit_open: Option<String>,
    habit_month: (i32, u32),
    habit_draft: String,
    /// The habit being asked about removing, by key.
    habit_confirm: Option<String>,
    /// The calendar: how much it shows, the day it is on (today when none), and what is typed.
    cal_mode: calendar::CalMode,
    cal_day: Option<dates::Date>,
    cal_draft: String,
    /// The hour pressed in the timeline, in minutes, and the month the mini calendar shows when it
    /// has been moved off the day the calendar is on.
    cal_slot: Option<u32>,
    /// The card for adding a task on a day is up.
    cal_pop: bool,
    /// The open note is a reference list: its headings are entries other notes can show.
    is_list: bool,
    /// Every entry of every reference list.
    entries: Vec<entries::Entry>,
    /// The words of the entries that apply to the open note.
    entry_words: Arc<BTreeSet<String>>,
    /// The entry name the pointer is on in the writing, and where.
    entry_hover: Option<(String, iced::Point)>,
    /// What the form shows for the entry at the caret while it is typed in.
    entry_draft: Option<entry_view::EntryDraft>,
    /// The name typed for a new entry.
    entry_new: String,
    /// What is typed in the field that adds a group to the picked task.
    task_tag_draft: String,
    cal_mini: Option<(i32, u32)>,
    /// The right-press menu, while it is open.
    context: Option<context::Open>,
    subtask_for: Option<(String, usize)>,
    subtask_text: String,
    /// Add the task as typed, with no dates or priority read out of the words.
    quick_literal: bool,
    /// What is typed in the words of the picked task in the right panel, and which task it is for.
    panel_edit: Option<((String, usize), String)>,
    /// How the writing page looks, and where the window is, for keeping.
    writing: profile::Writing,
    win_at: Option<(f32, f32)>,
    win_armed: bool,
    win_token: u64,
    props_open: bool,
    graph_cam: GraphCam,
    /// The paragraph under the caret is the only one at full strength. Focus mode only.
    spotlight: bool,
    /// Insert stays behind one button until it is opened.
    insert_open: bool,
    /// Note id, task words, and the day it was checked. This computer only.
    done_on: BTreeMap<String, String>,
    /// Unsent text per conversation. Not the log.
    drafts: BTreeMap<String, String>,
    /// True while the open conversation is scrolled to the latest line.
    chat_follow: bool,
    /// A line arrived while the conversation was scrolled up.
    chat_behind: bool,
    /// The task the arrow keys are on.
    task_pick: Option<(String, usize)>,
    /// A repeating task that just moved, so the list can still say when it comes back.
    held_repeat: Option<(String, String, String)>,
    /// Where a search hit sits, by note id. Not kept once the query is cleared.
    search_at: BTreeMap<String, usize>,
    /// The order notes were put in by hand, per group key. A note not listed comes after, in
    /// alphabetical order. On this computer only.
    orders: BTreeMap<String, Vec<String>>,
    /// A note being dragged to a new place in its group.
    list_drag: Option<ListDrag>,
    /// A selection waiting for a chat to be chosen: its words and the lines it covers.
    send_part: Option<(String, usize, usize)>,
    /// The note whose row the pointer is over, so its delete button shows.
    hover_row: Option<String>,
    /// The formatting bar, while writing in focus. Hidden until pulled in.
    slide_bar: Slide,
    /// The list and the group panel, with their edge handles, in and out of focus.
    slide_panels: Slide,
    /// The conversation whose name is being typed. Otherwise the name is plain text.
    alias_editing: Option<String>,
    invite_pick: Option<InvitePick>,
    /// Undo for notes that are not on screen. Still memory, still not the log.
    histories: BTreeMap<String, NoteHistory>,
    history_order: Vec<String>,
    history_key: String,
    /// A group's notes drawn as one reading, not the editor.
    reading: bool,
    /// The group being read, as written in its tag.
    read_title: String,
    /// A missing chapter to create once the open note finishes saving.
    pending_chapter: Option<String>,
    /// The note list on the left. Memory only.
    show_list: bool,
    /// The chapter panel on the right. Memory only.
    show_context: bool,
    /// The chapter panel was closed by hand, so a group does not open it again.
    context_shut: bool,
    /// Tags on the open note. Not words in the writing.
    tags: Vec<String>,
    /// The one address the open note points at, kept in a hidden line beside the tags.
    link: String,
    link_draft: String,
    /// What the note links to from its top: note ids and `#group` paths.
    refs: Vec<String>,
    /// What the open note says about itself, and where it is in the writing.
    synopsis: String,
    status: String,
    /// Which dropdown of the note's bar is open, if one is.
    meta_menu: Option<MetaMenu>,
    /// The group in view as a board or an outline, instead of the note, and the number of words
    /// each group is meant to come to, kept on this computer.
    group_view: Option<GroupView>,
    /// The group in view written as one page, and its notes as the page shows them.
    group_edit: bool,
    /// A note beside the one being written, to read: its id and what the page shows of it.
    reference: Option<String>,
    beside: Option<split_view::Beside>,
    group_quiet: Vec<group_edit::Quiet>,
    targets: BTreeMap<String, usize>,
    target_draft: String,
    tag_draft: String,
    /// The notes the open note links to, as id and title.
    links_to: Vec<(String, String)>,
    /// Every link between two notes, from id to id.
    graph_edges: Vec<(String, String)>,
    /// Links from notes to groups: every one for the graph, the open note's, and by group.
    group_edges: Vec<(String, String)>,
    group_out: Vec<(String, String)>,
    group_pairs: Vec<(String, String)>,
    group_links_to: Vec<(String, String)>,
    group_backlinks: Vec<(String, Vec<(String, String)>)>,
    /// The graph is shown in place of the note.
    graph_open: bool,
    /// The list of deleted notes is shown in place of the note.
    deleted_open: bool,
    /// The notes deleted, as they read before, newest first. Read when the list is opened.
    deleted: Vec<ambient_cli::DeletedNote>,
    /// The versions of the open note are shown in place of it.
    history_open: bool,
    /// Every snapshot the open note has had, newest first. Read when the list is opened.
    versions: Vec<ambient_cli::NoteVersion>,
    /// The graph's dots and lines, laid out. Built when it is opened and when the list changes.
    graph: Option<Arc<GraphData>>,
    cached_chapters: Vec<Chapter>,
    cached_backlinks: Vec<(String, String)>,
    /// Ids and lowercase titles a note link can open. Empty until the list is read.
    known_links: Option<Arc<BTreeSet<String>>>,
    /// Body last sent to the proof job. Unchanged text is not sent again.
    proof_body: String,
    /// One quiet line. Empty when the marks are closed.
    proof_warning: String,
    /// Misspelled words from the last proof. The caret thread only reads this.
    misspellings: Arc<BTreeSet<String>>,
    /// Matching line for each note id from the last search.
    search_lines: BTreeMap<String, String>,
    /// Conversations whose lines matched the note search.
    search_chats: Vec<lane::ChatHit>,
    /// An older snapshot on screen. It is not the editor and it is not saved.
    older: Option<OlderNote>,
    /// Note id of a version open that has not arrived yet.
    version_wait: Option<String>,
    /// Note cited by the next chat message.
    chat_cite: Option<(String, String)>,
    cite_open: bool,
    /// The menu under the plus of the message box: add a file, or cite a note.
    add_menu_open: bool,
    /// Note cited by the next task.
    task_cite: Option<(String, String)>,
    task_cite_open: bool,
    /// Background folder work. The caret's thread only posts a job.
    lane: std::sync::mpsc::Sender<lane::Job>,
}

/// Which side of an invite this computer is on. One path, not both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvitePick {
    Theirs,
    Mine,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberAsk {
    Remove,
    Block,
}

/// One wait. A new token drops the previous wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Wake {
    Pause(u64),
    Search(u64),
    /// The last scroll was a moment ago, so the scrollbar can go away.
    Scroll(u64),
    /// The window stopped moving or changing size a moment ago, so where it is can be kept.
    Window(u64),
}

#[derive(Clone, Debug)]
enum Message {
    QueryChanged(String),
    PickTag(Option<String>),
    Select(String),
    NewNote,
    TitleChanged(String),
    BodyEdited(text_editor::Action),
    /// Press on a letter. A click puts the caret there. A drag starts from there.
    SelectFrom {
        byte: usize,
        x: f32,
        y: f32,
    },
    /// Drag across letters, once the pointer has actually moved.
    ExtendTo {
        byte: usize,
        x: f32,
        y: f32,
    },
    /// The mouse button lifted.
    SelectStop,
    SetOpenTask {
        line: usize,
        done: bool,
    },
    CopyNote,
    CutNote,
    Save,
    ShowNotes,
    ShowTasks,
    ShowChat,
    ToggleList,
    ToggleContext,
    TagDraft(String),
    /// A tag offered under the tag field.
    PickSuggestion(String),
    AddTag,
    RemoveTag(String),
    CompleteLink(String),
    /// Finish an open `[[` as a link to a group, by its path as written.
    CompleteGroupLink(String),
    /// Link the note to a note or a group from the field at the top: its id, or `#` and the path.
    AddRef(String),
    RemoveRef(String),
    /// Open what a link at the top goes to.
    OpenRef(String),
    /// Start a link to a group at the caret: `[[#`, and the groups to pick from.
    StartGroupLink,
    /// Look at one group in the notes list.
    OpenGroup(String),
    /// Open a group's own note, made the first time, by the group's path.
    ViewGroupNote(String),
    /// The group in view as a board or an outline, or back to the note.
    ShowGroupView(Option<GroupView>),
    /// Write the group in view as one page, or go back to one note.
    ShowGroupEdit(bool),
    /// Open a note beside the one being written, to read.
    OpenBeside(String),
    SwapBeside,
    CloseBeside,
    /// Make a note of the group on the page the one being written.
    GroupOpenNote(String),
    /// The target of the group in view, as typed, and kept.
    TargetDraft(String),
    SetTarget,
    /// Press the status of a note on the board: the next one.
    CycleStatus(String),
    /// The synopsis of the open note, as typed.
    SynopsisChanged(String),
    /// The status of the open note, or none for an empty one.
    SetStatus(String),
    /// Make a task of the words of a chat message.
    TaskFromChat(String),
    /// Put the words of a chat message into the open note, as a quotation.
    QuoteIntoNote(String),
    /// The pointer is on the name of a reference entry in the writing, or has left it.
    EntryHover(Option<(String, f32, f32)>),
    ToggleReferenceList,
    EntryName(String),
    EntryAliases(String),
    EntryFieldKey(usize, String),
    EntryFieldValue(usize, String),
    EntryAddField,
    EntryRemoveField(usize),
    EntryNewDraft(String),
    EntryNew,
    /// Make an entry in a reference list from these words.
    EntryFromWords(String),
    /// Put a reaction on a chat message, or take yours back.
    React {
        id: String,
        mark: String,
        on: bool,
    },
    /// Open a dropdown of the note's bar, or close it.
    ToggleMetaMenu(MetaMenu),
    CloseMetaMenu,
    CompleteVersion {
        id: String,
        version: String,
    },
    CloseVersion,
    OpenCited(String),
    ToggleAddMenu,
    AddMenuFile,
    AddMenuCite,
    AddMenuBack,
    PickChatCite(String),
    ClearChatCite,
    ToggleTaskCite,
    PickTaskCite(String),
    ClearTaskCite,
    Lane(lane::Done),
    AutoSync,
    ToggleSyncPop,
    ToggleRelay,
    ToggleAdvanced,
    PinDraft(String),
    BackupDraft(String),
    UseThisComputer,
    SavePinned,
    OpenPaired,
    OpenPerson,
    OpenOneMore,
    AddDraft(String),
    AddCall(String),
    ToggleAdd,
    AddToChat,
    AskRemove(String),
    AskBlock(String),
    ConfirmMember,
    CancelMember,
    PersonDraft(String, String),
    #[allow(dead_code)]
    CopyCard,
    #[allow(dead_code)]
    MyCardChanged(String),
    TheirCardChanged(String),
    StartConversation,
    DraftEdited(text_editor::Action),
    SendChat,
    ShowPhrase,
    CopyPhrase,
    RestorePhraseChanged(String),
    RestoreFromChanged(String),
    ChooseRestoreFolder,
    RestoreFolderChosen(Result<PathBuf, String>),
    PickBackupSealed(bool),
    StartRestore,
    CopyLink,
    ToggleQr,
    SendNoteToChat,
    UnlockChanged(String),
    SubmitUnlock,
    ShowInvite,
    ShowSettings,
    CloseSheet,
    SelectChat(String),
    SetTask {
        id: String,
        line: usize,
        done: bool,
    },
    Revoke(String),
    ToggleTheme,
    Resized(Size),
    FileDropped(PathBuf),
    FilePicked(Result<PathBuf, String>),
    DropPending(usize),
    OpenPath(PathBuf),
    Format(FormatKind),
    /// Tab or Shift+Tab in the writing: nest the list items under the caret, or bring them out.
    ShiftItems {
        back: bool,
    },
    PasteNote,
    /// The picture on the clipboard, if there was one, as PNG bytes.
    PastedImage(Option<Vec<u8>>),
    Pasted(Option<String>),
    ClearSelect,
    ToggleRead,
    ChapterMade(Result<MadeChapter, String>),
    TaskDraft(String),
    AddTask,
    AskDelete,
    CancelDelete,
    DeleteNote,
    Deleted(Result<Vec<NoteSummary>, String>),
    ChooseSend(String),
    ConfirmSend,
    CancelSend,
    Breeze,
    Woke(Wake),
    /// The first wheel tick of a burst. Starts the wake that hides the scrollbar again.
    Scrolled,
    Opened(Result<(), String>),
    Saved(
        u64,
        Result<(String, Vec<NoteSummary>), String>,
        String,
        String,
    ),
    Applied(Result<Vec<NoteSummary>, String>),
    DeviceDraft(String),
    NameDraft(String),
    LineDraft(String),
    FinishOnboarding,
    PickAppearance(profile::Appearance),
    PickWriting(WritingPick),
    /// Scroll Settings to a section, by its name in `SETTINGS_SECTIONS`.
    SettingsJump(&'static str),
    /// The window was moved to this corner.
    Moved(iced::Point),
    CallDraft(String),
    AliasDraft(String, String),
    /// The pencil beside a conversation's name: start typing it, or stop.
    EditAlias,
    FinishAlias,
    /// The icon at the top right of a note: write with nothing else in view, or come back.
    ToggleFocus,
    ToggleSpotlight,
    ToggleInsert,
    OpenAt {
        id: String,
        line: usize,
    },
    ChatAtEnd(bool),
    ChatLatest,
    PickTask {
        down: bool,
    },
    /// Enter on the task the arrows are on. Checks it, or clears the check.
    TogglePicked,
    NudgeTask {
        up: bool,
    },
    /// Enter in the title: start writing.
    TitleSubmit,
    WordsFind(String),
    WordsNew(String),
    WordsAdd,
    WordRemove(String),
    /// Ctrl or Cmd + Shift + D: tell the spellchecker the word at the caret is fine.
    AddWord,
    /// Enter in a field that has nothing to submit. It exists so the key is taken by the field and
    /// does not fall through to the page.
    FieldDone,
    /// A key that nothing handled, while the writing page is up. See `ignored_key`.
    TypedIgnored(Typed),
    /// The text in the box that says where a backup goes.
    BackupTo(String),
    /// Copy this notebook's folder to another place.
    BackUp,
    /// A copy finished, or failed.
    BackedUp(Result<profile::BackupReport, String>),
    /// Whether the program makes the backups, how often, and how many it keeps.
    PickBackupAuto(bool),
    PickBackupEvery(backups::Every),
    PickBackupKeep(u32),
    BackupKeepCustom,
    BackupKeepText(String),
    ChooseBackupFolder,
    BackupFolderChosen(Result<PathBuf, String>),
    /// A minute has gone by: is a backup due?
    BackupCheck,
    BackupTryAgain,
    BackupUseManual,
    /// The backup step of the welcome is done.
    WelcomeBackupDone,
    /// In the welcome: the person would rather make the copies.
    BackupUseManualWelcome,
    /// The Send button in the bar over a selection: send only those words, with where they are from.
    SendSelection,
    /// Fold or open a group in the list.
    Fold(String),
    /// The grip on a note in a group was pressed: start moving it.
    DragStart {
        group: String,
        id: String,
    },
    /// Show the graph of notes and links in place of the note, or go back.
    ToggleGraph,
    /// Show the notes that were deleted, with a way to bring each back, or go back.
    ToggleDeleted,
    TogglePin(String),
    LinkDraft(String),
    SetLink,
    RemoveLink,
    OpenNoteLink,
    PaletteOpen,
    PaletteQuery(String),
    PaletteMove(i32),
    PaletteEnter,
    PaletteRun(usize),
    CaptureOpen,
    CaptureText(String),
    CaptureMode(bool),
    CaptureSave,
    TemplatesOpen,
    FromTemplate(Option<String>),
    /// Escape, or a press beside a card: close the palette, the capture box, or the templates.
    CloseOverlays,
    RenameGroupOpen(String),
    RenameText(String),
    RenameSave,
    GraphGroup(Option<String>),
    GraphCamera(GraphCam),
    ToggleProp(&'static str),
    ToggleProps,
    /// Do something to the table the caret is in.
    TableOp(table::Op),
    CyclePriority {
        id: String,
        line: usize,
    },
    SnoozeToggle {
        id: String,
        line: usize,
    },
    Snooze {
        id: String,
        line: usize,
        to: SnoozeTo,
    },
    SubtaskOpen {
        id: String,
        line: usize,
    },
    SubtaskText(String),
    /// A press on a task in the list: it is the picked one, and the right panel shows it.
    PickTaskRow {
        id: String,
        line: usize,
    },
    /// What is typed in the words field of the picked task, and Enter on it.
    PanelTaskWords(String),
    PanelTaskCommit,
    SetTaskPriority {
        id: String,
        line: usize,
        priority: Option<taskmeta::Priority>,
    },
    /// What is typed in the field that adds a group to the picked task.
    TaskTagDraft(String),
    /// Add the typed group to the task.
    TaskTagAdd {
        id: String,
        line: usize,
    },
    /// Put a group on a task, or take it off.
    ToggleTaskTag {
        id: String,
        line: usize,
        tag: String,
    },
    SetTaskDue {
        id: String,
        line: usize,
        to: DueTo,
    },
    SubtaskAdd,
    SubtaskCancel,
    QuickKeep,
    /// Check a habit on a day, `YYYY-MM-DD`: done, one more time, or cleared.
    HabitCheck {
        key: String,
        day: String,
    },
    HabitOpen(String),
    HabitMonth(i32),
    HabitDraft(String),
    HabitAdd,
    /// Ask first: the habit's check-ins are erased with it.
    HabitAskRemove(String),
    HabitKeep,
    /// Open the right-press menu on this.
    OpenContext(context::Target),
    ContextRun(usize),
    CalMode(calendar::CalMode),
    CalShift(i32),
    CalToday,
    CalPick(dates::Date),
    CalDraft(String),
    CalAdd,
    /// A press on a free place in the calendar: the card for adding a task there, on this day, at
    /// this time or with none.
    CalSlot {
        day: dates::Date,
        minutes: Option<u32>,
    },
    /// In that card: a day earlier or later.
    CalPopDay(i32),
    /// In that card: a time, or none.
    CalPopTime(Option<u32>),
    CalMiniShift(i32),
    ContextEnter,
    /// The Menu key, or Shift and F10.
    ContextKey,
    /// A right-press in the writing, at this byte.
    ContextEditor {
        byte: usize,
    },
    /// These, one after another.
    Chain(Vec<Message>),
    HabitRemove(String),
    HabitEraseOrphans,
    HabitEdit(String),
    /// Bring a deleted note back, as it read before.
    RestoreNote(String),
    /// Show the versions the open note has had, or go back to it.
    ToggleHistory,
    /// Read one of those versions, which is not the note and is not saved.
    ViewVersion(String),
    /// Make a version the note's words again, as a new snapshot after the others.
    RestoreVersion(String),
    /// Make the older version on screen the note's words again.
    RestoreOlder,
    /// A note came back: its id, and the notes now.
    Restored(Result<(String, Vec<NoteSummary>), String>),
    /// A dot in the graph was clicked.
    GraphPick(String),
    /// The line of link counts under the title: open the right panel on the links.
    ShowLinks,
    /// Open the calendar for this due date, or shut it if it is already open for it.
    OpenCalendar(CalFor),
    CloseCalendar,
    /// Show the month this many months on, or back.
    CalMonth(i32),
    /// A day was chosen in the calendar, as `YYYY-MM-DD`.
    PickDay(String),
    /// No due date.
    ClearDue,
    /// A day counted from today: 0 is today, 1 tomorrow.
    PickQuick(i64),
    /// Move the time on by this many hours and minutes.
    StepTime {
        hours: i32,
        minutes: i32,
    },
    /// A time of day as `HH:MM`, or empty for none.
    SetTime(String),
    SetRepeat(Option<due::Repeat>),
    /// Make the repeat come round every this many more or fewer units.
    RepeatEvery(i32),
    /// Read times on a twelve hour clock (true) or a twenty four hour one (false).
    PickHour12(bool),
    /// Start the calendar's week on Monday (true) or Sunday (false).
    PickWeekMonday(bool),
    /// This computer's zone is home from now on.
    SetHomeHere,
    /// Put the notice that this computer is away from home away until the zone changes.
    DismissTrip,
    /// Ctrl or Cmd with Enter: check the task the caret is on, or clear it, or make the line a task.
    ToggleTaskUnderCaret,
    /// Time has passed, or the window was brought back. Read the clock again.
    ClockTick,
    /// Look at the tasks this way.
    ShowTaskView(TaskView),
    ShowTaskMode(TaskMode),
    /// Go back from a note, a conversation, a list of tasks, or the graph to the list it came from,
    /// on a narrow window.
    BackToList,
    /// Show or close the Tasks note over the Tasks tab.
    ToggleTasksNote,
    ToggleHabitsNote,
    /// The icon at the top of the right panel: this note's settings, or its links.
    /// The pointer went onto (true) or off (false) a note's row.
    RowHover(String, bool),
    /// The delete button on a note's row.
    AskDeleteNote(String),
    /// The button beside the small title in focus: pull the formatting bar in, or send it away.
    FocusBar,
    /// A frame of a slide. It changes nothing. Handling it redraws.
    SlideTick,
    PickMotion(profile::Motion),
    PickAccent(accent::Accent),
    WipeDraft(String),
    ExportNotes,
    /// The group in view as one Markdown file or one page to print.
    ExportGroup(export::Kind),
    /// Ask what to export the group in view, or the open note, as.
    ExportOpen(export_view::Subject),
    /// Export what the card was opened for, as this.
    ExportRun(export::Kind),
    /// Show the settings of a book on pages in the Export card, or the formats again.
    ExportBook(bool),
    /// Look at the book's pages before it is made.
    PreviewOpen(export_view::Subject),
    /// Turn the preview on by this many spreads.
    PreviewStep(isize),
    PreviewClose,
    /// Change what a book is made with.
    BookSet(export_view::BookChange),
    /// The open note as a Markdown file or a page to print.
    ExportNote(export::Kind),
    ConfirmWipe,
    Undo,
    Redo,
    TaskQuery(String),
    BeginTaskEdit {
        id: String,
        line: usize,
    },
    TaskLabel(String),
    CommitTaskRename,
    CancelTaskEdit,
    RemoveTask {
        id: String,
        line: usize,
    },
    CopyChat(String),
    WelcomeStored,
    WelcomeDone,
    ToggleDone,
    AskClearDone,
    CancelClearDone,
    ClearDone,
    MoveTask {
        id: String,
        line: usize,
        up: bool,
    },
    ChatQuery(String),
    FindOpen,
    /// Show or hide the replace field of the find bar.
    ReplaceToggle,
    ReplaceText(String),
    /// Replace the match the find bar is on, and go to the next.
    ReplaceOne,
    /// Replace every match in the note.
    ReplaceAll,
    /// List only the notes changed within this long.
    PickDateFilter(DateFilter),
    FindQuery(String),
    FindNext,
    FindPrev,
    Mods {
        command: bool,
        shift: bool,
    },
    PickInvite(InvitePick),
    ToggleNoteSearch,
    ToggleTaskSearch,
    ToggleChatSearch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sheet {
    None,
    Invite,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Notes,
    Tasks,
    Chat,
}

struct TaskRow {
    note_id: String,
    note_title: String,
    line: usize,
    done: bool,
    text: String,
    /// When it is due, read once from the end of the line.
    due: Option<due::Due>,
    priority: Option<taskmeta::Priority>,
    /// How many tasks it is inside, and the line of the one it is a subtask of.
    depth: usize,
    parent: Option<usize>,
    /// Its subtasks, one level down: how many are done, and how many there are.
    kids: (usize, usize),
}

struct OlderNote {
    id: String,
    title: String,
    body: String,
}

/// A due moment being put together: what the calendar has written so far. The date and the time
/// are only ever set from it, so they are always in the one form.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct DueDraft {
    /// `YYYY-MM-DD`, or empty for no due date.
    date: String,
    /// `HH:MM`, or empty for no time. Only means something with a date.
    time: String,
    repeat: Option<due::Repeat>,
}

impl DueDraft {
    fn from_due(found: Option<due::Due>) -> Self {
        found.map_or_else(Self::default, |found| Self {
            date: found.date.to_string(),
            time: found.time.map_or_else(String::new, |time| time.to_string()),
            repeat: found.repeat,
        })
    }

    /// The moment this makes, if it has a day.
    fn due(&self) -> Option<due::Due> {
        Some(due::Due {
            date: dates::Date::parse(&self.date)?,
            time: due::Time::parse(&self.time),
            repeat: self.repeat,
        })
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// How recently a note must have been changed to be listed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DateFilter {
    Any,
    Day,
    Week,
    Month,
    Year,
}

impl DateFilter {
    const ALL: [Self; 5] = [Self::Any, Self::Day, Self::Week, Self::Month, Self::Year];

    fn label(self) -> &'static str {
        match self {
            Self::Any => "Any time",
            Self::Day => "Past day",
            Self::Week => "Past week",
            Self::Month => "Past month",
            Self::Year => "Past year",
        }
    }

    /// How far back it reaches, in milliseconds, or none for any time.
    fn reach(self) -> Option<u64> {
        let days: u64 = match self {
            Self::Any => return None,
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 30,
            Self::Year => 365,
        };
        Some(days * 86_400_000)
    }
}

/// Whose due date the calendar is choosing: the task being added, or one being edited.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CalFor {
    New,
    Edit,
}

/// A way of looking at the tasks, picked in the panel on the left of the Tasks tab.
#[derive(Clone, Debug, Eq, PartialEq)]
enum TaskView {
    /// Every task not done.
    Open,
    Today,
    Overdue,
    Upcoming,
    /// Not done, and no due date.
    NoDate,
    Done,
    /// The tasks with this group written on them, by its key: the groups of the Tasks tab.
    Group(String),
    /// The tasks in the notes of a notes group, by its key.
    NoteGroup(String),
    /// The tasks in one note.
    Note(String),
}

/// The three dropdowns in a note's bar: its tags and groups, its links, and its synopsis with
/// its status.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MetaMenu {
    Tags,
    Links,
    About,
}

/// Which page the Tasks tab is on. The list is the tasks, filtered by the views in the panel on
/// the left. The calendar and the habits are pages of their own, each with its own panel.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum TaskMode {
    #[default]
    List,
    Calendar,
    Habits,
}

/// One note in a reading of a group.
struct Chapter {
    name: String,
    body: String,
}

#[derive(Clone, Debug)]
struct SavedDraft {
    id: String,
    title: String,
    body: String,
}

#[derive(Clone, Debug)]
struct MadeChapter {
    notes: Vec<NoteSummary>,
    id: String,
    saved: Option<SavedDraft>,
}

/// One step back. The next save writes whatever the page shows. It does not rewrite the log.
#[derive(Clone)]
struct EditSnap {
    title: String,
    body: String,
    cursor: text_editor::Cursor,
}

impl EditSnap {
    fn same_text(&self, title: &str, body: &str) -> bool {
        self.title == title && self.body == body
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Burst {
    Type,
    Erase,
    Break,
}

enum HistGate {
    Coalesce {
        burst: Option<Burst>,
        at: Option<Instant>,
    },
    Step {
        pushed: bool,
        dropped: Option<EditSnap>,
        redo: Vec<EditSnap>,
        burst: Option<Burst>,
        at: Option<Instant>,
    },
}

struct NoteHistory {
    undo: Vec<EditSnap>,
    redo: Vec<EditSnap>,
    burst: Option<Burst>,
    at: Option<Instant>,
}

impl Default for NoteHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl NoteHistory {
    const CAP: usize = 80;

    fn new() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            burst: None,
            at: None,
        }
    }

    fn clear(&mut self) {
        *self = Self::new();
    }

    fn coalesced(&self, burst: Burst, now: Instant) -> bool {
        matches!(burst, Burst::Type | Burst::Erase)
            && self.burst == Some(burst)
            && self
                .at
                .is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(800))
            && !self.undo.is_empty()
    }

    fn begin(
        &mut self,
        title: &str,
        body: &str,
        cursor: text_editor::Cursor,
        burst: Burst,
        now: Instant,
    ) -> HistGate {
        if self.coalesced(burst, now) {
            let gate = HistGate::Coalesce {
                burst: self.burst,
                at: self.at,
            };
            self.burst = Some(burst);
            self.at = Some(now);
            return gate;
        }
        let redo = std::mem::take(&mut self.redo);
        let previous_burst = self.burst;
        let previous_at = self.at;
        let snap = EditSnap {
            title: title.to_owned(),
            body: body.to_owned(),
            cursor,
        };
        let mut pushed = false;
        let mut dropped = None;
        if self
            .undo
            .last()
            .is_none_or(|top| !top.same_text(&snap.title, &snap.body))
        {
            self.undo.push(snap);
            pushed = true;
            if self.undo.len() > Self::CAP {
                dropped = Some(self.undo.remove(0));
            }
        }
        self.burst = if burst == Burst::Break {
            None
        } else {
            Some(burst)
        };
        self.at = Some(now);
        HistGate::Step {
            pushed,
            dropped,
            redo,
            burst: previous_burst,
            at: previous_at,
        }
    }

    fn abort(&mut self, gate: HistGate) {
        match gate {
            HistGate::Coalesce { burst, at } => {
                self.burst = burst;
                self.at = at;
            }
            HistGate::Step {
                pushed,
                dropped,
                redo,
                burst,
                at,
            } => {
                if pushed {
                    self.undo.pop();
                }
                if let Some(dropped) = dropped {
                    self.undo.insert(0, dropped);
                }
                self.redo = redo;
                self.burst = burst;
                self.at = at;
            }
        }
    }

    fn undo(&mut self, current: EditSnap) -> Option<EditSnap> {
        while self
            .undo
            .last()
            .is_some_and(|top| top.same_text(&current.title, &current.body))
        {
            self.undo.pop();
        }
        let previous = self.undo.pop()?;
        self.redo.push(current);
        self.burst = None;
        self.at = None;
        Some(previous)
    }

    fn redo(&mut self, current: EditSnap) -> Option<EditSnap> {
        let next = self.redo.pop()?;
        if self
            .undo
            .last()
            .is_none_or(|top| !top.same_text(&current.title, &current.body))
        {
            self.undo.push(current);
            if self.undo.len() > Self::CAP {
                self.undo.remove(0);
            }
        }
        self.burst = None;
        self.at = None;
        Some(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WelcomeStep {
    Phrase,
    /// How the notebook is backed up, asked once.
    Backup,
    Guide,
}

impl App {
    fn boot() -> (Self, Task<Message>) {
        Self::at(notebook_dir())
    }

    /// The app for one folder. A test uses this with a folder of its own.
    #[allow(clippy::too_many_lines)]
    fn at(dir: PathBuf) -> (Self, Task<Message>) {
        let mut app = Self {
            dir,
            notebook: None,
            book_gen: 0,
            search_hits: None,
            open_error: String::new(),
            catalog: Vec::new(),
            notes: Vec::new(),
            tasks: Vec::new(),
            query: String::new(),
            tag: None,
            selected: None,
            title_text: String::new(),
            body: markdown::NoteBody::new(),
            conflicts: Vec::new(),
            note_writer: String::new(),
            message: String::new(),
            screen: Screen::Notes,
            chats: Vec::new(),
            chat_id: None,
            devices: Vec::new(),
            chat: Vec::new(),
            draft_editor: text_editor::Content::new(),
            my_card: String::new(),
            their_card: String::new(),
            add_draft: String::new(),
            adding: false,
            add_call: String::new(),
            member_ask: None,
            relay_ready: false,
            relay_ours: false,
            sync_open: false,
            sync_detail: "Relay is starting.".to_owned(),
            pending: false,
            net_mode: ambient_cli::NetMode::ThisComputer,
            pin_draft: String::new(),
            backup_draft: String::new(),
            advanced: false,
            net_up: false,
            unsaved: Vec::new(),
            disk_title: String::new(),
            disk_body: String::new(),
            recovery_phrase: String::new(),
            restore_phrase: String::new(),
            restore_from: String::new(),
            contact_link: String::new(),
            contact_key: String::new(),
            show_qr: false,
            qr_bytes: None,
            unlock_input: String::new(),
            sheet: Sheet::None,
            appearance: profile::Appearance::Dark,
            system_dark: true,
            motion: profile::Motion::System,
            accent: accent::Accent::Blue,
            system_still: false,
            fade: None,
            loaded: false,
            saving: false,
            save_again: false,
            save_token: 0,
            your_name: String::new(),
            card_line: String::new(),
            device_draft: String::new(),
            name_draft: String::new(),
            line_draft: String::new(),
            call_draft: String::new(),
            wipe_draft: String::new(),
            aliases: BTreeMap::new(),
            people: BTreeMap::new(),
            card_lines: BTreeMap::new(),
            my_words: BTreeSet::new(),
            words_find: String::new(),
            words_new: String::new(),
            backup_to: String::new(),
            backup_at: 0,
            backup_busy: false,
            backup_plan: backups::Plan::BY_HAND,
            backup_problem: String::new(),
            backup_auto_run: false,
            keep_custom: false,
            keep_draft: String::new(),
            syncing: false,
            edited_at: None,
            pause_token: 0,
            pause_armed: false,
            search_token: 0,
            search_armed: false,
            scroll_token: 0,
            scroll_armed: false,
            writes: 0,
            size: Size::new(1280.0, 820.0),
            detail: false,
            pending_files: Vec::new(),
            task_draft: String::new(),
            confirm_delete: false,
            send_open: false,
            send_choice: None,
            boot_at: Instant::now(),
            breeze_frame: 0,
            drag_from: None,
            last_press: None,
            history: NoteHistory::new(),
            welcome: None,
            seen: true,
            task_query: String::new(),
            task_rename: None,
            task_rename_text: String::new(),
            chat_last: BTreeMap::new(),
            chat_count: BTreeMap::new(),
            chat_cited: BTreeMap::new(),
            chat_texts: BTreeMap::new(),
            seen_count: BTreeMap::new(),
            chat_query: String::new(),
            hide_done: false,
            confirm_clear: false,
            tasks_note_open: false,
            habits_note_open: false,
            edit_due: DueDraft::default(),
            new_due: DueDraft::default(),
            cal: None,
            cal_month: (1970, 1),
            task_view: TaskView::Today,
            task_mode: TaskMode::List,
            clock: clock::Clock::read(&zone::Zone::utc(), None, clock::now_ms()),
            zone: zone::Zone::utc(),
            zone_name: None,
            pinned_clock: None,
            hour12: true,
            week_monday: false,
            home_zone: String::new(),
            trip: None,
            trip_dismissed: None,
            find_open: false,
            find_query: String::new(),
            replace_open: false,
            replace_text: String::new(),
            date_filter: DateFilter::Any,
            find_at: usize::MAX,
            command_down: false,
            shift_down: false,
            pointer_down: false,
            press_x: 0.0,
            press_y: 0.0,
            dragged: false,
            kept_click: false,
            note_search: false,
            task_search: false,
            chat_search: false,
            focus: false,
            hover_row: None,
            send_part: None,
            orders: BTreeMap::new(),
            list_drag: None,
            folded: BTreeSet::new(),
            pinned: Vec::new(),
            palette: None,
            palette_pick: 0,
            capture: None,
            capture_task: false,
            templates_open: false,
            export_open: None,
            export_book: false,
            preview: None,
            book: profile::BookSettings::default(),
            rename: None,
            graph_group: None,
            hidden_props: BTreeSet::new(),
            snooze_open: None,
            habits: Vec::new(),
            habit_log: BTreeMap::new(),
            habit_open: None,
            habit_month: (2026, 1),
            habit_draft: String::new(),
            habit_confirm: None,
            cal_mode: calendar::CalMode::Week,
            cal_day: None,
            cal_draft: String::new(),
            cal_slot: None,
            cal_pop: false,
            is_list: false,
            entries: Vec::new(),
            entry_words: Arc::new(BTreeSet::new()),
            entry_hover: None,
            entry_draft: None,
            entry_new: String::new(),
            task_tag_draft: String::new(),
            cal_mini: None,
            context: None,
            subtask_for: None,
            subtask_text: String::new(),
            quick_literal: false,
            panel_edit: None,
            writing: profile::Writing::default(),
            win_at: None,
            win_armed: false,
            win_token: 0,
            props_open: false,
            graph_cam: GraphCam::default(),
            spotlight: false,
            insert_open: false,
            done_on: BTreeMap::new(),
            drafts: BTreeMap::new(),
            chat_follow: true,
            chat_behind: false,
            task_pick: None,
            held_repeat: None,
            search_at: BTreeMap::new(),
            slide_bar: Slide::settled(true),
            slide_panels: Slide::settled(true),
            alias_editing: None,
            invite_pick: None,
            histories: BTreeMap::new(),
            history_order: Vec::new(),
            history_key: String::new(),
            read_title: String::new(),
            reading: false,
            pending_chapter: None,
            show_list: true,
            show_context: false,
            context_shut: false,
            tags: Vec::new(),
            link: String::new(),
            link_draft: String::new(),
            refs: Vec::new(),
            synopsis: String::new(),
            status: String::new(),
            meta_menu: None,
            group_view: None,
            group_edit: false,
            reference: None,
            beside: None,
            group_quiet: Vec::new(),
            targets: BTreeMap::new(),
            target_draft: String::new(),
            tag_draft: String::new(),
            links_to: Vec::new(),
            graph_edges: Vec::new(),
            group_edges: Vec::new(),
            group_out: Vec::new(),
            group_pairs: Vec::new(),
            group_links_to: Vec::new(),
            group_backlinks: Vec::new(),
            graph_open: false,
            deleted_open: false,
            deleted: Vec::new(),
            history_open: false,
            versions: Vec::new(),
            graph: None,
            cached_chapters: Vec::new(),
            cached_backlinks: Vec::new(),
            known_links: None,
            lane: lane::start(),
            proof_body: String::new(),
            proof_warning: String::new(),
            misspellings: Arc::new(BTreeSet::new()),
            search_lines: BTreeMap::new(),
            search_chats: Vec::new(),
            older: None,
            version_wait: None,
            chat_cite: None,
            cite_open: false,
            add_menu_open: false,
            task_cite: None,
            task_cite_open: false,
        };
        let saved = profile::load_profile(&app.dir);
        app.appearance = saved.appearance;
        app.seen = saved.seen;
        app.your_name.clone_from(&saved.name);
        app.name_draft.clone_from(&saved.name);
        app.card_line.clone_from(&saved.line);
        app.line_draft.clone_from(&saved.line);
        app.device_draft.clone_from(&saved.device);
        app.backup_to.clone_from(&saved.backup_to);
        app.backup_at = saved.backup_at;
        app.backup_plan = saved.backup_plan;
        app.backup_problem = saved.backup_problem;
        app.keep_custom = !matches!(saved.backup_plan.keep, 1 | 5 | 10);
        app.keep_draft = saved.backup_plan.keep.to_string();
        app.hour12 = saved.hour12;
        clock::set_hour12(saved.hour12);
        app.week_monday = saved.week_monday;
        app.writing = saved.writing;
        app.apply_writing();
        app.home_zone.clone_from(&saved.home_zone);
        app.system_dark = profile::system_is_dark();
        app.system_still = profile::system_reduces_motion();
        app.motion = saved.motion;
        app.accent = saved.accent;
        accent::set(app.accent);
        for (id, name) in profile::load_names(&app.dir) {
            if let Some(key) = id.strip_prefix("key:") {
                app.people.insert(key.to_owned(), name);
            } else if let Some(key) = id.strip_prefix("line:") {
                app.card_lines.insert(key.to_owned(), name);
            } else {
                app.aliases.insert(id, name);
            }
        }
        app.folded = profile::load_folds(&app.dir);
        app.pinned = profile::load_pinned(&app.dir);
        app.hidden_props = profile::load_hidden_props(&app.dir);
        app.habit_log = profile::load_habit_log(&app.dir);
        app.done_on = profile::load_done_on(&app.dir);
        app.drafts = profile::load_drafts(&app.dir);
        app.orders = profile::load_order(&app.dir);
        app.targets = profile::load_targets(&app.dir);
        app.book = profile::load_book(&app.dir);
        app.my_words = profile::load_words(&app.dir).into_iter().collect();
        if !app.my_words.is_empty() {
            app.share_words();
        }
        for (id, count) in profile::load_seen(&app.dir) {
            app.seen_count.insert(id, count);
        }
        let task = if app.dir.join("key").exists() {
            open_task(app.dir.clone())
        } else {
            app.loaded = true;
            Task::none()
        };
        app.boot_at = Instant::now();
        app.refresh_clock();
        (app, task)
    }

    fn subscription(app: &App) -> iced::Subscription<Message> {
        let window = iced::event::listen_with(window_event);
        let mut parts = vec![window];
        if app.editing_note() && !app.pointer_down && app.body.selection_bounds().is_some() {
            parts.push(iced::event::listen_with(
                |event, _status, _id| match event {
                    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. })
                        if matches!(
                            key.as_ref(),
                            Key::Named(iced::keyboard::key::Named::Escape)
                        ) =>
                    {
                        Some(Message::ClearSelect)
                    }
                    _ => None,
                },
            ));
        }
        if app.overlay_open() {
            parts.push(iced::event::listen_with(overlay_key));
        }
        if app.backup_plan.scheduled() && app.backup_problem.is_empty() {
            parts.push(iced::time::every(Duration::from_mins(1)).map(|_| Message::BackupCheck));
        }
        if app.win_armed {
            parts.push(iced::Subscription::run_with(
                Wake::Window(app.win_token),
                wake_stream,
            ));
        }
        if app.breeze_on() {
            parts.push(
                iced::time::every(std::time::Duration::from_millis(32)).map(|_| Message::Breeze),
            );
        }
        if app.pause_armed {
            parts.push(iced::Subscription::run_with(
                Wake::Pause(app.pause_token),
                wake_stream,
            ));
        }
        if app.search_armed {
            parts.push(iced::Subscription::run_with(
                Wake::Search(app.search_token),
                wake_stream,
            ));
        }
        if app.slide_bar.moving() || app.slide_panels.moving() || app.veil().is_some() {
            parts.push(
                iced::time::every(std::time::Duration::from_millis(16)).map(|_| Message::SlideTick),
            );
        }
        parts.extend(Self::clock_ticks(app));
        if app.scroll_armed {
            parts.push(iced::Subscription::run_with(
                Wake::Scroll(app.scroll_token),
                wake_stream,
            ));
        }
        let remote = app.net_mode != ambient_cli::NetMode::ThisComputer;
        if app.notebook.is_some() && (app.relay_ready || remote) {
            parts.push(
                iced::time::every(std::time::Duration::from_secs(3)).map(|_| Message::AutoSync),
            );
        }
        parts.push(iced::Subscription::run(lane_messages));
        iced::Subscription::batch(parts)
    }

    /// While the Tasks tab is up, look at the clock every twenty seconds, so a task that has just
    /// become late, or a day that has just turned, shows without a click. Nothing runs otherwise.
    fn clock_ticks(app: &App) -> Option<iced::Subscription<Message>> {
        (app.screen == Screen::Tasks && app.pinned_clock.is_none()).then(|| {
            iced::time::every(std::time::Duration::from_secs(20)).map(|_| Message::ClockTick)
        })
    }

    #[allow(clippy::unused_self)]
    fn title(&self) -> String {
        "Aerodash".to_owned()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let before = self.screen;
        let task = self.apply(message);
        // A page that changed tabs fades in, unless motion is off.
        if self.screen != before && self.animates() {
            self.fade = Some(Instant::now());
        }
        task
    }

    #[allow(clippy::too_many_lines)]
    fn apply(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::QueryChanged(query) => {
                self.query = query;
                self.search_hits = None;
                self.search_lines.clear();
                self.search_at.clear();
                self.search_chats.clear();
                if self.query.trim().is_empty() {
                    self.disarm_search();
                } else {
                    self.arm_search();
                }
                self.refresh_shown();
                Task::none()
            }
            Message::PickTag(tag) => {
                self.tag = if self.tag == tag { None } else { tag };
                if self.tag.is_none() {
                    self.leave_group_view();
                    self.leave_group_edit();
                } else {
                    self.sync_target_draft();
                }
                self.refresh_shown();
                Task::none()
            }
            Message::Select(id) | Message::GraphPick(id) => {
                self.show_note(&id);
                Task::none()
            }
            Message::NewNote => {
                self.history_open = false;
                self.deleted_open = false;
                self.graph_open = false;
                self.graph = None;
                self.clear_editor();
                iced::widget::operation::focus(iced::widget::Id::new("note-title"))
            }
            Message::TitleChanged(title) => {
                // A group's note is named by its group, and what names it is not for editing.
                if title != self.title_text && group_note_key(&self.title_text).is_none() {
                    self.revise(Burst::Type, |app| {
                        app.title_text = title;
                        true
                    });
                }
                Task::none()
            }
            Message::TableOp(op) => self.table_op(op),
            Message::ShiftItems { back } => {
                // In a table, Tab is the next cell. Everywhere else it moves a list item.
                let op = if back {
                    table::Op::Prev
                } else {
                    table::Op::Next
                };
                if markdown::in_table(&self.body.text(), &self.body.cursor()) {
                    return self.table_op(op);
                }
                match markdown::shift_items(&self.body.text(), &self.body.cursor(), back) {
                    Some(change) => {
                        self.drag_from = None;
                        self.apply_change(change);
                        self.note_follow(true)
                    }
                    None => Task::none(),
                }
            }
            Message::BodyEdited(action) => {
                if matches!(
                    action,
                    text_editor::Action::Click(_) | text_editor::Action::Drag(_)
                ) {
                    return Task::none();
                }
                // Written as a group, a caret with nowhere left to go in this note goes on into
                // the next one, or back into the one before.
                if self.writing_group()
                    && let text_editor::Action::Move(motion) = &action
                    && let Some(step) = self.body.edge_step(*motion, self.writing_width())
                {
                    return self.group_step(step);
                }
                let structured = match &action {
                    text_editor::Action::Edit(text_editor::Edit::Enter) => {
                        markdown::continue_enter(&self.body.text(), self.body.cursor())
                    }
                    text_editor::Action::Edit(text_editor::Edit::Backspace) => {
                        let text = self.body.text();
                        let cursor = self.body.cursor();
                        markdown::exit_empty_item(&text, cursor)
                            .or_else(|| markdown::backspace_pair(&text, &cursor))
                    }
                    // Only the few characters that mean something look at the page, so an
                    // ordinary letter costs nothing.
                    text_editor::Action::Edit(text_editor::Edit::Insert(
                        char @ ('*' | '_' | '`' | '~'),
                    )) => markdown::typed_char(&self.body.text(), &self.body.cursor(), *char),
                    _ => None,
                };
                if let Some(change) = structured {
                    self.drag_from = None;
                    self.apply_change(change);
                    return self.note_follow(true);
                }
                if let Some(burst) = edit_burst(&action) {
                    self.revise(burst, |app| app.body.edit(&action));
                    return self.note_follow(true);
                }
                if self.body.edit(&action) {
                    self.arm_pause();
                }
                self.note_follow(true)
            }
            Message::SelectFrom { byte, x, y } => {
                if self.command_down && self.try_open_at(byte) {
                    self.drag_from = None;
                    self.dragged = false;
                    return Task::none();
                }
                self.press_x = x;
                self.press_y = y;
                self.dragged = false;
                self.arm_press(byte);
                self.note_follow(false)
            }
            Message::ExtendTo { byte, x, y } => {
                if !self.pointer_down {
                    self.drag_from = None;
                    return Task::none();
                }
                let Some(anchor) = self.drag_from else {
                    return Task::none();
                };
                let dx = x - self.press_x;
                let dy = y - self.press_y;
                // A click moves a little. A drag has to leave the letter.
                if dx * dx + dy * dy < 1_024.0 {
                    return Task::none();
                }
                self.dragged = true;
                let byte = markdown::snap_caret(&self.body.text(), byte);
                self.body.select_between(anchor, byte);
                Task::none()
            }
            Message::SelectStop => {
                self.finish_list_drag();
                let was_down = self.pointer_down;
                let dragged = self.dragged;
                let kept = self.kept_click;
                self.pointer_down = false;
                self.dragged = false;
                self.kept_click = false;
                if self.drag_from.take().is_some() {
                    if dragged || kept {
                        self.body.end_select();
                        if dragged {
                            // The next click places the caret. It is not a second click.
                            self.last_press = None;
                        }
                    } else {
                        let byte = markdown::snap_caret(&self.body.text(), self.body.caret_byte());
                        self.body.place_byte(byte);
                    }
                }
                if was_down {
                    self.note_follow(false)
                } else {
                    Task::none()
                }
            }
            Message::SetOpenTask { line, done } => {
                if let Some(id) = self.selected.clone() {
                    let follow = self.set_task(&id, line, done);
                    let back = self.note_follow(false);
                    if self.editor_dirty() {
                        return Task::batch([follow, back, self.start_save(true)]);
                    }
                    return Task::batch([follow, back]);
                }
                let text = self.body.text();
                if let Some((next, _)) = self.checked_or_advanced(&text, line, done) {
                    self.revise(Burst::Break, |app| {
                        let cursor = app.body.cursor();
                        app.body.load(&next);
                        app.body.place(cursor);
                        true
                    });
                }
                self.note_follow(false)
            }
            Message::CopyNote => {
                if let Some(text) = self.body.selection() {
                    clipboard::write(text)
                } else {
                    Task::none()
                }
            }
            Message::CutNote => {
                if let Some(text) = self.body.selection() {
                    self.revise(Burst::Break, |app| {
                        app.body
                            .edit(&text_editor::Action::Edit(text_editor::Edit::Delete))
                    });
                    Task::batch([clipboard::write(text), self.note_follow(true)])
                } else {
                    Task::none()
                }
            }
            Message::Save => self.start_save(true),
            Message::ShowNotes => {
                if self.screen == Screen::Chat {
                    self.keep_draft();
                }
                self.held_repeat = None;
                if self.compact()
                    && self.screen == Screen::Notes
                    && self.detail
                    && self.sheet == Sheet::None
                {
                    self.detail = false;
                } else {
                    self.screen = Screen::Notes;
                    self.sheet = Sheet::None;
                    if self.compact() {
                        self.detail = false;
                    }
                }
                self.sync_watch();
                Task::none()
            }
            Message::ShowTasks => {
                if self.screen == Screen::Chat {
                    self.keep_draft();
                }
                self.refresh_clock();
                self.tasks_note_open = false;
                self.habits_note_open = false;
                self.rebuild_tasks();
                self.screen = Screen::Tasks;
                self.sheet = Sheet::None;
                self.detail = false;
                self.sync_watch();
                focus_named("task-input")
            }
            Message::ShowChat => {
                self.held_repeat = None;
                if self.compact()
                    && self.screen == Screen::Chat
                    && self.detail
                    && self.sheet == Sheet::None
                {
                    self.detail = false;
                } else {
                    self.remember_unsaved();
                    self.screen = Screen::Chat;
                    self.alias_editing = None;
                    self.sheet = Sheet::None;
                    if self.compact() {
                        self.detail = false;
                    }
                    self.sync_watch();
                    self.post(lane::Job::Pull);
                }
                Task::none()
            }
            Message::ToggleList => {
                self.show_list = !self.show_list;
                Task::none()
            }
            Message::ToggleContext => {
                self.show_context = !self.show_context;
                self.context_shut = !self.show_context;
                Task::none()
            }
            Message::TagDraft(text) => {
                self.tag_draft = text;
                Task::none()
            }
            Message::PickSuggestion(tag) => {
                self.tag_draft = tag;
                self.add_tag();
                focus_named("note-tag")
            }
            Message::LinkDraft(text) => {
                self.link_draft = text;
                Task::none()
            }
            Message::SetLink => {
                self.set_link();
                Task::none()
            }
            Message::RemoveLink => {
                if !self.link.is_empty() {
                    self.link.clear();
                    self.arm_pause();
                }
                Task::none()
            }
            Message::OpenNoteLink => {
                if let Err(err) = files::open_url(&self.link) {
                    self.say(&err);
                }
                Task::none()
            }
            Message::AddTag => {
                self.add_tag();
                Task::none()
            }
            Message::RemoveTag(tag) => {
                self.remove_tag(&tag);
                Task::none()
            }
            Message::CompleteLink(id) => self.complete_link(&id, None),
            Message::CompleteGroupLink(path) => self.complete_group_link(&path),
            Message::StartGroupLink => self.start_group_link(),
            Message::AddRef(entry) => {
                self.add_ref(&entry);
                Task::none()
            }
            Message::RemoveRef(entry) => {
                let before = self.refs.len();
                self.refs.retain(|have| !have.eq_ignore_ascii_case(&entry));
                if self.refs.len() != before {
                    self.arm_pause();
                }
                Task::none()
            }
            Message::OpenRef(entry) => {
                match entry.strip_prefix('#') {
                    Some(path) => self.open_group(&group_key(&tag_path(path))),
                    None => self.open_note_link(&entry, None),
                }
                Task::none()
            }
            Message::ViewGroupNote(path) => self.view_group_note(&path),
            Message::ShowGroupView(view) => {
                self.show_group_view(view);
                Task::none()
            }
            Message::ShowGroupEdit(on) => self.show_group_edit(on),
            Message::OpenBeside(id) => {
                self.open_beside(&id);
                Task::none()
            }
            Message::SwapBeside => {
                self.swap_beside();
                Task::none()
            }
            Message::CloseBeside => {
                self.reference = None;
                self.beside = None;
                Task::none()
            }
            Message::GroupOpenNote(id) => self.group_open(&id, false),
            Message::TargetDraft(words) => {
                self.target_draft = words;
                Task::none()
            }
            Message::SetTarget => {
                self.set_target();
                Task::none()
            }
            Message::CycleStatus(id) => self.cycle_status(&id),
            Message::SynopsisChanged(words) => {
                let words: String = words.chars().take(300).collect();
                if words != self.synopsis {
                    self.synopsis = words;
                    self.arm_pause();
                }
                Task::none()
            }
            Message::SetStatus(status) => {
                if status != self.status {
                    self.status = status;
                    self.arm_pause();
                }
                Task::none()
            }
            Message::TaskFromChat(words) => self.task_from_message(&words),
            Message::QuoteIntoNote(words) => self.quote_into_note(&words),
            Message::EntryHover(at) => {
                self.entry_hover = at.map(|(word, x, y)| (word, iced::Point::new(x, y)));
                Task::none()
            }
            Message::ToggleReferenceList => {
                self.toggle_reference_list();
                Task::none()
            }
            Message::EntryName(name) => self.entry_edit(|draft| draft.name = name),
            Message::EntryAliases(typed) => self.entry_edit(|draft| draft.aliases = typed),
            Message::EntryFieldKey(at, typed) => self.entry_edit(|draft| {
                if let Some(each) = draft.fields.get_mut(at) {
                    each.0 = typed;
                }
            }),
            Message::EntryFieldValue(at, typed) => self.entry_edit(|draft| {
                if let Some(each) = draft.fields.get_mut(at) {
                    each.1 = typed;
                }
            }),
            Message::EntryAddField => self.entry_edit(|draft| {
                draft.fields.push(("field".to_owned(), String::new()));
            }),
            Message::EntryRemoveField(at) => self.entry_edit(|draft| {
                if at < draft.fields.len() {
                    draft.fields.remove(at);
                }
            }),
            Message::EntryNewDraft(typed) => {
                self.entry_new = typed;
                Task::none()
            }
            Message::EntryNew => self.entry_new(),
            Message::EntryFromWords(words) => self.entry_from_words(&words),
            Message::React { id, mark, on } => {
                self.react(&id, &mark, on);
                Task::none()
            }
            Message::ToggleMetaMenu(kind) => {
                if self.meta_menu == Some(kind) {
                    self.meta_menu = None;
                    return Task::none();
                }
                self.meta_menu = Some(kind);
                focus_named(match kind {
                    MetaMenu::Tags => "note-tag",
                    MetaMenu::Links => "note-link",
                    MetaMenu::About => "note-synopsis",
                })
            }
            Message::CloseMetaMenu => {
                self.meta_menu = None;
                Task::none()
            }
            Message::OpenGroup(key) => {
                self.open_group(&key);
                Task::none()
            }
            Message::CompleteVersion { id, version } => {
                self.complete_link(&id, Some(version.as_str()))
            }
            Message::CloseVersion => {
                self.close_version();
                Task::none()
            }
            Message::OpenCited(target) => {
                let (name, version) = markdown::split_version(&target);
                self.open_note_link(&name, version.as_deref());
                Task::none()
            }
            Message::ToggleAddMenu => {
                self.add_menu_open = !self.add_menu_open;
                self.cite_open = false;
                Task::none()
            }
            Message::AddMenuFile => {
                self.add_menu_open = false;
                self.cite_open = false;
                self.pick_file()
            }
            Message::AddMenuCite => {
                self.add_menu_open = true;
                self.cite_open = true;
                Task::none()
            }
            Message::AddMenuBack => {
                self.cite_open = false;
                Task::none()
            }
            Message::PickChatCite(id) => {
                self.pick_cite(&id, false);
                Task::none()
            }
            Message::ClearChatCite => {
                self.chat_cite = None;
                Task::none()
            }
            Message::ToggleTaskCite => {
                self.task_cite_open = !self.task_cite_open;
                Task::none()
            }
            Message::PickTaskCite(id) => {
                self.pick_cite(&id, true);
                Task::none()
            }
            Message::ClearTaskCite => {
                self.task_cite = None;
                Task::none()
            }
            Message::Lane(done) => {
                self.apply_lane(done);
                Task::none()
            }
            Message::AutoSync => self.begin_sync(),
            Message::ToggleSyncPop => {
                self.sync_open = !self.sync_open;
                Task::none()
            }
            Message::ToggleRelay => {
                if self.relay_ready && !self.relay_ours {
                    "This window did not start the relay.".clone_into(&mut self.sync_detail);
                    Task::none()
                } else if self.relay_ready {
                    self.stop_relay();
                    Task::none()
                } else {
                    self.start_relay();
                    self.begin_sync()
                }
            }
            Message::ToggleAdvanced => {
                self.advanced = !self.advanced;
                Task::none()
            }
            Message::PinDraft(text) => {
                self.pin_draft = text;
                Task::none()
            }
            Message::BackupDraft(text) => {
                self.backup_draft = text;
                Task::none()
            }
            Message::UseThisComputer => {
                self.use_this_computer();
                self.begin_sync()
            }
            Message::SavePinned => {
                self.save_pinned();
                self.begin_sync()
            }
            Message::OpenPaired => {
                self.open_paired();
                Task::none()
            }
            Message::OpenPerson => {
                self.open_person();
                Task::none()
            }
            Message::OpenOneMore => {
                self.open_one_more();
                Task::none()
            }
            Message::AddDraft(text) => {
                self.add_draft = text;
                Task::none()
            }
            Message::AddCall(text) => {
                self.add_call = text;
                Task::none()
            }
            Message::ToggleAdd => {
                self.adding = !self.adding;
                Task::none()
            }
            Message::AddToChat => {
                self.add_to_chat();
                self.begin_sync()
            }
            Message::AskRemove(key) => {
                self.member_ask = Some((key, MemberAsk::Remove));
                Task::none()
            }
            Message::AskBlock(key) => {
                self.member_ask = Some((key, MemberAsk::Block));
                Task::none()
            }
            Message::ConfirmMember => {
                self.confirm_member();
                Task::none()
            }
            Message::CancelMember => {
                self.member_ask = None;
                Task::none()
            }
            Message::CopyCard => self.copy_card(),
            Message::MyCardChanged(card) => {
                self.my_card = card;
                Task::none()
            }
            Message::TheirCardChanged(card) => {
                self.their_card = card;
                Task::none()
            }
            Message::StartConversation => {
                self.start_chat();
                Task::none()
            }
            Message::DraftEdited(action) => {
                self.draft_editor.perform(action);
                if let Some(id) = self.chat_id.clone() {
                    let text = self.draft_editor.text();
                    if text.trim().is_empty() {
                        self.drafts.remove(&id);
                    } else {
                        self.drafts.insert(id, text);
                    }
                }
                Task::none()
            }
            Message::SendChat => {
                self.send_chat();
                Task::none()
            }
            Message::ShowPhrase => {
                self.show_phrase();
                Task::none()
            }
            Message::CopyPhrase => self.copy_phrase(),
            Message::RestorePhraseChanged(phrase) => {
                self.restore_phrase = phrase;
                Task::none()
            }
            Message::StartRestore => {
                self.start_restore();
                Task::none()
            }
            Message::CopyLink => self.copy_link(),
            Message::ToggleQr => {
                self.toggle_qr();
                Task::none()
            }
            Message::SendNoteToChat => {
                self.send_note_to_chat();
                Task::none()
            }
            Message::SelectChat(id) => {
                let switched = self.chat_id.as_deref() != Some(id.as_str());
                if switched {
                    self.keep_draft();
                    self.chat.clear();
                    self.adding = false;
                    self.add_draft.clear();
                    self.member_ask = None;
                    self.chat_follow = true;
                    self.chat_behind = false;
                    self.take_draft(&id);
                }
                self.chat_id = Some(id);
                self.screen = Screen::Chat;
                self.sheet = Sheet::None;
                self.detail = true;
                self.sync_watch();
                self.post(lane::Job::Pull);
                if switched {
                    snap_chat_latest()
                } else {
                    Task::none()
                }
            }
            Message::SetTask { id, line, done } => {
                let follow = self.set_task(&id, line, done);
                if self.editor_dirty() && self.selected.as_deref() == Some(id.as_str()) {
                    Task::batch([follow, self.start_save(true)])
                } else {
                    follow
                }
            }
            Message::Revoke(id) => {
                self.revoke(&id);
                Task::none()
            }
            Message::UnlockChanged(text) => {
                self.unlock_input = text;
                Task::none()
            }
            Message::SubmitUnlock => self.submit_unlock(),
            Message::ShowInvite => {
                self.refresh_link();
                self.invite_pick = None;
                self.sheet = Sheet::Invite;
                Task::none()
            }
            Message::ShowSettings => {
                self.refresh_link();
                self.devices = self
                    .notebook
                    .as_ref()
                    .and_then(|book| book.devices_held().ok())
                    .unwrap_or_default();
                self.sheet = Sheet::Settings;
                Task::none()
            }
            Message::CloseSheet => {
                self.sheet = Sheet::None;
                Task::none()
            }
            Message::ToggleTheme => {
                self.appearance = if self.is_dark() {
                    profile::Appearance::Light
                } else {
                    profile::Appearance::Dark
                };
                self.persist_profile();
                Task::none()
            }
            Message::Resized(size) => {
                self.arm_window();
                let was_compact = self.compact();
                let was_beside = self.side_by_side_context();
                self.size = size;
                // The notes of a group written as one are as tall as the width makes them.
                if self.group_edit {
                    self.rebuild_group_quiet();
                }
                // A graph packed for a very different shape of window is packed again.
                if let Some(graph) = &self.graph {
                    let want = self.graph_aspect();
                    if (want / graph.aspect).ln().abs() > 0.25 && graph.nodes.len() <= 400 {
                        self.refresh_graph();
                    }
                }
                // A panel that was beside the page does not jump over it when the window narrows.
                if was_beside && !self.side_by_side_context() {
                    self.show_context = false;
                }
                if !was_compact && self.compact() {
                    self.detail = match self.screen {
                        Screen::Notes => self.selected.is_some() || self.editor_dirty(),
                        Screen::Chat => self.chat_id.is_some(),
                        Screen::Tasks => false,
                    };
                }
                Task::none()
            }
            Message::FileDropped(path) => {
                self.stage_file(path);
                Task::none()
            }
            Message::FilePicked(result) => {
                match result {
                    Ok(path) => self.stage_file(path),
                    Err(err) => {
                        if err != "No file chosen." {
                            self.message = err;
                        }
                    }
                }
                Task::none()
            }
            Message::DropPending(index) => {
                if index < self.pending_files.len() {
                    self.pending_files.remove(index);
                }
                Task::none()
            }
            Message::OpenPath(path) => {
                if let Err(err) = files::open_with_system(&path) {
                    self.message = err;
                }
                Task::none()
            }
            Message::Format(kind) => {
                self.insert_mark(kind);
                self.note_follow(true)
            }
            Message::PasteNote => clipboard::read().map(Message::Pasted),
            Message::Pasted(Some(text)) if !text.is_empty() => {
                self.revise(Burst::Break, |app| {
                    let before = app.body.text();
                    app.body
                        .perform(&text_editor::Action::Edit(text_editor::Edit::Paste(
                            Arc::new(text),
                        )));
                    app.body.text() != before
                });
                self.note_follow(true)
            }
            // Nothing to paste as words. In a note it may be a picture, such as a screenshot.
            Message::Pasted(_) if self.screen == Screen::Notes && self.editing_note() => {
                Task::perform(
                    async {
                        let (sender, receiver) = iced::futures::channel::oneshot::channel();
                        std::thread::spawn(move || {
                            let _ = sender.send(ambient_cli::host().clipboard_image());
                        });
                        receiver.await.unwrap_or(None)
                    },
                    Message::PastedImage,
                )
            }
            Message::PastedImage(Some(bytes)) => {
                match files::store_pasted_image(&self.dir, &bytes) {
                    Ok(markdown) => {
                        self.insert_note_markdown(&markdown);
                        self.say("Pasted the picture into the note on this computer.");
                    }
                    Err(err) => self.say(&err),
                }
                self.note_follow(true)
            }
            Message::PastedImage(None) => {
                self.say("Nothing on the clipboard to paste.");
                Task::none()
            }
            // A paste that was handled elsewhere, and a frame of a slide: handling them redraws.
            Message::Pasted(_) | Message::SlideTick | Message::FieldDone => Task::none(),
            Message::ClearSelect => {
                let cursor = self.body.cursor();
                self.body.place(text_editor::Cursor {
                    position: cursor.position,
                    selection: None,
                });
                Task::none()
            }
            Message::ToggleRead => {
                self.toggle_read();
                Task::none()
            }
            Message::ChapterMade(result) => self.finish_chapter(result),
            Message::TaskDraft(text) => {
                self.task_draft = text;
                Task::none()
            }
            Message::AddTask => {
                let follow = self.add_loose_task();
                // The cursor stays in the field, so the next task can be typed at once.
                let back = focus_named("task-input");
                if self.editor_dirty() {
                    Task::batch([follow, self.start_save(true), back])
                } else {
                    Task::batch([follow, back])
                }
            }
            Message::AskDelete => {
                if self.selected.is_some() || self.editor_dirty() {
                    self.confirm_delete = true;
                }
                Task::none()
            }
            Message::CancelDelete => {
                self.confirm_delete = false;
                Task::none()
            }
            Message::DeleteNote => self.delete_open_note(),
            Message::Deleted(result) => self.finish_delete(result),
            Message::ChooseSend(id) => {
                self.send_choice = Some(id);
                Task::none()
            }
            Message::ConfirmSend => {
                self.confirm_send();
                Task::none()
            }
            Message::CancelSend => {
                self.send_open = false;
                self.send_part = None;
                Task::none()
            }
            Message::Breeze => {
                self.breeze_frame = self.breeze_frame.wrapping_add(1);
                Task::none()
            }
            Message::Woke(wake) => match wake {
                Wake::Pause(token) if self.pause_armed && token == self.pause_token => {
                    self.pause_armed = false;
                    self.maybe_proof();
                    self.remember_place();
                    self.start_save(true)
                }
                Wake::Search(token) if self.search_armed && token == self.search_token => {
                    self.search_armed = false;
                    if !self.query.trim().is_empty() {
                        self.post(lane::Job::Search(self.query.clone()));
                    }
                    Task::none()
                }
                Wake::Window(token) if self.win_armed && token == self.win_token => {
                    self.win_armed = false;
                    self.remember_window();
                    Task::none()
                }
                Wake::Scroll(token) if self.scroll_armed && token == self.scroll_token => {
                    // Handling the wake redraws, and the style sees whether the last scroll is
                    // old, so the thumb goes. If the pane is still moving, look again later.
                    if scrolled_recently() {
                        self.scroll_token = self.scroll_token.wrapping_add(1);
                    } else {
                        self.scroll_armed = false;
                        SCROLL_WAKE.store(false, std::sync::atomic::Ordering::Relaxed);
                    }
                    Task::none()
                }
                Wake::Pause(_) | Wake::Search(_) | Wake::Scroll(_) | Wake::Window(_) => {
                    Task::none()
                }
            },
            Message::Scrolled => {
                self.scroll_token = self.scroll_token.wrapping_add(1);
                self.scroll_armed = true;
                Task::none()
            }
            Message::Opened(result) => self.finish_open(result),
            Message::Saved(token, result, title, body) => {
                self.finish_save(token, result, title, body)
            }
            Message::Applied(result) => self.finish_applied(result),
            Message::DeviceDraft(text) => {
                self.device_draft = text;
                Task::none()
            }
            Message::NameDraft(text) => {
                self.name_draft = clip_chars(text, 48);
                self.your_name.clone_from(&self.name_draft);
                self.persist_profile();
                self.refresh_link();
                Task::none()
            }
            Message::LineDraft(text) => {
                self.line_draft = clip_chars(text, 120);
                self.card_line.clone_from(&self.line_draft);
                self.persist_profile();
                self.refresh_link();
                Task::none()
            }
            Message::FinishOnboarding => self.finish_onboarding(),
            Message::WordsFind(text) => {
                self.words_find = text;
                Task::none()
            }
            Message::WordsNew(text) => {
                self.words_new = text;
                Task::none()
            }
            Message::WordsAdd => {
                self.add_typed_word();
                Task::none()
            }
            Message::WordRemove(word) => {
                self.remove_word(&word);
                Task::none()
            }
            Message::SettingsJump(section) => iced::advanced::widget::operate::<f32>(SectionTop {
                scroller: iced::widget::Id::new("settings-scroll"),
                target: iced::widget::Id::new(section),
                content_top: None,
                target_top: None,
            })
            .then(|top| {
                iced::widget::operation::scroll_to(
                    iced::widget::Id::new("settings-scroll"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: None,
                        y: Some((top - 8.0).max(0.0)),
                    },
                )
            }),
            Message::PickWriting(pick) => {
                match pick {
                    WritingPick::Font(font) => self.writing.font = font,
                    WritingPick::Size(size) => self.writing.size = size,
                    WritingPick::Width(width) => self.writing.width = width,
                    WritingPick::Density(density) => self.writing.density = density,
                }
                self.apply_writing();
                self.persist_profile();
                Task::none()
            }
            Message::Moved(at) => {
                self.win_at = Some((at.x, at.y));
                self.arm_window();
                Task::none()
            }
            Message::PickAppearance(appearance) => {
                self.appearance = appearance;
                self.persist_profile();
                Task::none()
            }
            Message::PickAccent(choice) => {
                self.accent = choice;
                accent::set(choice);
                self.persist_profile();
                Task::none()
            }
            Message::PickMotion(motion) => {
                self.motion = motion;
                self.persist_profile();
                if !self.animates() {
                    self.fade = None;
                    self.settle_slides();
                }
                Task::none()
            }
            Message::CallDraft(text) => {
                self.call_draft = text;
                Task::none()
            }
            Message::AliasDraft(id, text) => {
                self.remember_alias(&id, text);
                Task::none()
            }
            Message::PersonDraft(key, text) => {
                self.remember_person(&key, text);
                Task::none()
            }
            Message::EditAlias => match self.chat_id.clone() {
                Some(id) => {
                    // The name and the people are in the right panel, so it opens on them.
                    self.alias_editing = Some(id);
                    self.show_context = true;
                    self.context_shut = false;
                    focus_named("chat-alias")
                }
                None => Task::none(),
            },
            Message::ToggleFocus => {
                // Focus is for writing a note in the wide layout. Elsewhere there is nothing to turn on.
                if !self.focus && (!self.editing_note() || self.compact()) {
                    return Task::none();
                }
                self.focus = !self.focus;
                if !self.focus {
                    self.spotlight = false;
                }
                // Going in, the bar slides away. Coming out it is back at once.
                self.slide_bar.set(!self.focus);
                self.slide_panels.set(!self.focus);
                if !self.focus {
                    self.slide_bar.jump(true);
                }
                self.settle_slides();
                Task::none()
            }
            Message::ToggleSpotlight => {
                if self.focused() {
                    self.spotlight = !self.spotlight;
                }
                Task::none()
            }
            Message::ToggleInsert => {
                self.insert_open = !self.insert_open;
                Task::none()
            }
            Message::OpenAt { id, line } => {
                self.show_note(&id);
                self.body.place_line(line);
                self.screen = Screen::Notes;
                self.detail = true;
                Task::none()
            }
            Message::ChatAtEnd(at_end) => {
                // The anchor stays on. Turning it off here flips the same offset to the other
                // end, and the next wheel tick flips it back, so the log shakes.
                if at_end {
                    self.chat_follow = true;
                    self.chat_behind = false;
                } else if scrolled_recently() {
                    self.chat_follow = false;
                }
                Task::none()
            }
            Message::ChatLatest => {
                self.chat_follow = true;
                self.chat_behind = false;
                snap_chat_latest()
            }
            Message::PickTask { down } => {
                self.pick_task(down);
                Task::none()
            }
            Message::TogglePicked => self.toggle_picked(),
            // Alt with an arrow moves a task on the Tasks tab, and on the other two tabs it steps
            // to the next or earlier note or conversation. A plain arrow is left to whatever
            // field has the cursor, so typing in the title or the search box is never hijacked.
            Message::NudgeTask { up } => match self.screen {
                Screen::Tasks => self.nudge_task(up),
                _ => self.step_list(!up),
            },
            Message::TitleSubmit => focus_named("note-body"),
            Message::AddWord => {
                self.add_word();
                Task::none()
            }
            Message::TypedIgnored(typed) => self.type_ignored(&typed),
            Message::BackupTo(text) => {
                self.backup_to = text;
                Task::none()
            }
            Message::BackUp => self.begin_backup(false),
            Message::PickBackupAuto(on) => {
                self.backup_plan.auto = on;
                self.persist_profile();
                Task::none()
            }
            Message::PickBackupEvery(every) => {
                self.backup_plan.every = every;
                self.persist_profile();
                Task::none()
            }
            Message::PickBackupKeep(keep) => {
                self.backup_plan.keep = backups::clamp_keep(keep);
                self.keep_custom = false;
                self.keep_draft = self.backup_plan.keep.to_string();
                self.persist_profile();
                Task::none()
            }
            Message::BackupKeepCustom => {
                self.keep_custom = true;
                self.keep_draft = self.backup_plan.keep.to_string();
                focus_named("keep-input")
            }
            Message::BackupKeepText(text) => {
                // Digits only. What is typed is kept as typed, and a number is kept once it is one.
                self.keep_draft = text.chars().filter(char::is_ascii_digit).take(2).collect();
                if let Ok(keep) = self.keep_draft.parse::<u32>() {
                    self.backup_plan.keep = backups::clamp_keep(keep);
                    self.persist_profile();
                }
                Task::none()
            }
            Message::RestoreFromChanged(text) => {
                self.restore_from = text;
                Task::none()
            }
            Message::ChooseRestoreFolder => Task::perform(
                async {
                    let (sender, receiver) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = sender.send(ambient_cli::host().choose_folder());
                    });
                    receiver
                        .await
                        .unwrap_or_else(|_| Err("No folder chosen.".to_owned()))
                },
                Message::RestoreFolderChosen,
            ),
            Message::RestoreFolderChosen(Ok(path)) => {
                self.restore_from = path.display().to_string();
                Task::none()
            }
            Message::PickBackupSealed(on) => {
                self.backup_plan.sealed = on;
                self.persist_profile();
                Task::none()
            }
            Message::ChooseBackupFolder => Task::perform(
                async {
                    let (sender, receiver) = iced::futures::channel::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = sender.send(ambient_cli::host().choose_folder());
                    });
                    receiver
                        .await
                        .unwrap_or_else(|_| Err("No folder chosen.".to_owned()))
                },
                Message::BackupFolderChosen,
            ),
            Message::BackupFolderChosen(Ok(path)) => {
                self.backup_to = path.display().to_string();
                self.persist_profile();
                if self.backup_problem.is_empty() {
                    self.say("Backups will go there.");
                    Task::none()
                } else {
                    // A problem was waiting on this choice, so the copy is tried again at once.
                    self.backup_problem.clear();
                    self.persist_profile();
                    self.begin_backup(true)
                }
            }
            Message::BackupFolderChosen(Err(err)) | Message::RestoreFolderChosen(Err(err)) => {
                if err != "No file chosen." {
                    self.say(&err);
                }
                Task::none()
            }
            Message::BackupCheck => self.backup_check(),
            Message::BackupTryAgain => {
                self.backup_problem.clear();
                self.persist_profile();
                self.begin_backup(true)
            }
            Message::BackupUseManual => {
                self.backup_plan.auto = false;
                self.backup_problem.clear();
                self.persist_profile();
                self.say("Backups are by hand now. Settings has Back up now.");
                Task::none()
            }
            Message::BackupUseManualWelcome => {
                self.backup_plan.auto = false;
                self.persist_profile();
                self.welcome = Some(WelcomeStep::Guide);
                Task::none()
            }
            Message::WelcomeBackupDone => {
                self.persist_profile();
                self.welcome = Some(WelcomeStep::Guide);
                Task::none()
            }
            Message::BackedUp(result) => {
                self.finish_backup(result);
                Task::none()
            }
            Message::SendSelection => {
                self.send_selection();
                Task::none()
            }
            Message::TogglePin(id) => {
                if let Some(at) = self.pinned.iter().position(|held| *held == id) {
                    self.pinned.remove(at);
                } else {
                    self.pinned.push(id);
                }
                if let Err(err) = profile::store_pinned(&self.dir, &self.pinned) {
                    self.say(&err);
                }
                Task::none()
            }
            Message::PaletteOpen => {
                self.capture = None;
                self.templates_open = false;
                self.palette = Some(String::new());
                self.palette_pick = 0;
                focus_named("palette-input")
            }
            Message::PaletteQuery(query) => {
                self.palette = Some(query);
                self.palette_pick = 0;
                Task::none()
            }
            Message::PaletteMove(step) if self.context.is_some() => {
                self.context_move(step);
                Task::none()
            }
            Message::PaletteMove(step) => {
                let last = self.palette_rows().len().saturating_sub(1);
                let next = i64::try_from(self.palette_pick)
                    .unwrap_or(0)
                    .saturating_add(i64::from(step))
                    .clamp(0, i64::try_from(last).unwrap_or(0));
                self.palette_pick = usize::try_from(next).unwrap_or(0);
                Task::none()
            }
            Message::PaletteEnter => self.palette_run(self.palette_pick),
            Message::PaletteRun(at) => self.palette_run(at),
            Message::CaptureOpen => {
                self.palette = None;
                self.templates_open = false;
                self.capture = Some(String::new());
                focus_named("capture-input")
            }
            Message::CaptureText(text) => {
                self.capture = Some(text);
                Task::none()
            }
            Message::CaptureMode(task) => {
                self.capture_task = task;
                focus_named("capture-input")
            }
            Message::CaptureSave => self.capture_save(),
            Message::ExportOpen(subject) => {
                self.palette = None;
                self.capture = None;
                self.context = None;
                self.export_open = Some(subject);
                self.export_book = false;
                Task::none()
            }
            Message::PreviewOpen(subject) => {
                self.open_preview(subject);
                Task::none()
            }
            Message::PreviewStep(by) => {
                if let Some(preview) = self.preview.as_mut() {
                    let last = preview.spreads().saturating_sub(1);
                    preview.spread = preview.spread.saturating_add_signed(by).min(last);
                }
                Task::none()
            }
            Message::PreviewClose => {
                self.preview = None;
                Task::none()
            }
            Message::ExportBook(on) => {
                self.export_book = on;
                Task::none()
            }
            Message::BookSet(change) => {
                self.change_book(change);
                Task::none()
            }
            Message::ExportRun(kind) => {
                match self.export_open.take() {
                    Some(export_view::Subject::Group) => self.export_group(kind),
                    Some(export_view::Subject::Note) => self.export_open_note(kind),
                    None => {}
                }
                Task::none()
            }
            Message::TemplatesOpen => {
                self.palette = None;
                self.capture = None;
                self.templates_open = true;
                Task::none()
            }
            Message::FromTemplate(from) => {
                self.templates_open = false;
                self.note_from_template(from.as_deref())
            }
            Message::GraphGroup(group) => {
                self.graph_group = group;
                self.graph_cam = GraphCam::default();
                self.refresh_graph();
                Task::none()
            }
            Message::ToggleProp(key) => {
                if !self.hidden_props.remove(key) {
                    self.hidden_props.insert(key.to_owned());
                }
                if let Err(err) = profile::store_hidden_props(&self.dir, &self.hidden_props) {
                    self.say(&err);
                }
                Task::none()
            }
            Message::CyclePriority { id, line } => self.edit_task_label(&id, line, |parts| {
                parts.priority = taskmeta::Priority::next(parts.priority);
            }),
            Message::SnoozeToggle { id, line } => {
                let key = Some((id, line));
                self.snooze_open = if self.snooze_open == key { None } else { key };
                Task::none()
            }
            Message::Snooze { id, line, to } => {
                self.snooze_open = None;
                self.refresh_clock();
                let (today, minutes) = (self.clock.today, self.clock.minutes);
                self.edit_task_label(&id, line, |parts| {
                    parts.due = Some(snoozed(parts.due, to, today, minutes));
                })
            }
            Message::SubtaskOpen { id, line } => {
                let key = Some((id, line));
                self.subtask_for = if self.subtask_for == key { None } else { key };
                self.subtask_text.clear();
                if self.subtask_for.is_some() {
                    focus_named("subtask-input")
                } else {
                    Task::none()
                }
            }
            Message::PickTaskRow { id, line } => {
                self.task_pick = Some((id, line));
                self.panel_edit = None;
                self.show_context = true;
                self.context_shut = false;
                Task::none()
            }
            Message::PanelTaskWords(text) => {
                if let Some(key) = self.task_pick.clone() {
                    self.panel_edit = Some((key, text));
                }
                Task::none()
            }
            Message::PanelTaskCommit => {
                let Some(key) = self.task_pick.clone() else {
                    return Task::none();
                };
                let Some((_, typed)) = self.panel_edit.take().filter(|(held, _)| *held == key)
                else {
                    return Task::none();
                };
                let (words, priority) = taskmeta::split_priority(&typed);
                if words.trim().is_empty() {
                    self.say("Write the task first.");
                    return Task::none();
                }
                self.edit_task_label(&key.0, key.1, |parts| {
                    parts.words = words;
                    parts.priority = priority.or(parts.priority);
                })
            }
            Message::TaskTagDraft(text) => {
                self.task_tag_draft = text;
                Task::none()
            }
            Message::TaskTagAdd { id, line } => {
                let typed = self
                    .task_tag_draft
                    .trim()
                    .trim_start_matches('#')
                    .to_owned();
                let Some(tag) = taskmeta::inline_tags(&format!("#{typed}"))
                    .into_iter()
                    .next()
                else {
                    self.say("A group is letters and numbers, and a slash for a group inside one.");
                    return Task::none();
                };
                self.task_tag_draft.clear();
                self.edit_task_label(&id, line, |parts| {
                    if !parts
                        .tags
                        .iter()
                        .any(|have| have.eq_ignore_ascii_case(&tag))
                    {
                        parts.tags.push(tag);
                    }
                })
            }
            Message::ToggleTaskTag { id, line, tag } => self.edit_task_label(&id, line, |parts| {
                if parts
                    .tags
                    .iter()
                    .any(|have| have.eq_ignore_ascii_case(&tag))
                {
                    parts.tags.retain(|have| !have.eq_ignore_ascii_case(&tag));
                } else {
                    parts.tags.push(tag);
                }
            }),
            Message::SetTaskPriority { id, line, priority } => {
                self.edit_task_label(&id, line, |parts| parts.priority = priority)
            }
            Message::SetTaskDue { id, line, to } => {
                self.refresh_clock();
                let (today, minutes) = (self.clock.today, self.clock.minutes);
                self.edit_task_label(&id, line, |parts| {
                    parts.due = match to {
                        DueTo::Clear => None,
                        DueTo::Today => Some(due::Due {
                            date: today,
                            time: parts.due.and_then(|due| due.time),
                            repeat: parts.due.and_then(|due| due.repeat),
                        }),
                        DueTo::Tomorrow => {
                            Some(snoozed(parts.due, SnoozeTo::Tomorrow, today, minutes))
                        }
                        DueTo::NextWeek => {
                            Some(snoozed(parts.due, SnoozeTo::NextWeek, today, minutes))
                        }
                    };
                })
            }
            Message::SubtaskText(text) => {
                self.subtask_text = text;
                Task::none()
            }
            Message::SubtaskAdd => self.add_subtask_typed(),
            Message::SubtaskCancel => {
                self.subtask_for = None;
                self.subtask_text.clear();
                Task::none()
            }
            Message::HabitCheck { key, day } => {
                // A habit with no id of its own is given one first, so what is checked is kept
                // under it.
                let adopt = self.adopt_habit_ids();
                let key = self.habit_key_now(&key);
                self.check_habit(&key, &day);
                adopt
            }
            Message::HabitOpen(key) => {
                self.refresh_clock();
                let today = self.clock.today;
                self.habit_month = (today.year, today.month);
                self.habit_open = if self.habit_open.as_deref() == Some(key.as_str()) {
                    None
                } else {
                    // Its month is in the right panel, so the panel opens on it.
                    self.show_context = true;
                    self.context_shut = false;
                    Some(key)
                };
                Task::none()
            }
            Message::HabitMonth(delta) => {
                let (year, month) = self.habit_month;
                self.habit_month = dates::shift_month(year, month, delta);
                Task::none()
            }
            Message::HabitDraft(text) => {
                self.habit_draft = text;
                Task::none()
            }
            Message::HabitAdd => self.add_habit(),
            Message::HabitAskRemove(key) => {
                self.habit_confirm = Some(key);
                Task::none()
            }
            Message::OpenContext(target) => {
                self.open_context(target);
                Task::none()
            }
            Message::ContextRun(at) => self.context_run(at),
            Message::CalMode(mode) => {
                self.cal_mode = mode;
                self.cal_slot = None;
                self.cal_to_morning()
            }
            Message::CalShift(steps) => {
                self.cal_shift(steps);
                Task::none()
            }
            Message::CalToday => {
                self.refresh_clock();
                self.cal_day = None;
                self.cal_mini = None;
                self.cal_to_morning()
            }
            Message::CalPick(day) => {
                self.cal_day = Some(day);
                self.cal_mini = None;
                Task::none()
            }
            Message::CalSlot { day, minutes } => {
                self.cal_day = Some(day);
                self.cal_slot = minutes;
                self.cal_pop = true;
                focus_named("cal-pop-input")
            }
            Message::CalPopDay(by) => {
                if let Some(moved) = self.cal_on().plus_days(i64::from(by)) {
                    self.cal_day = Some(moved);
                }
                focus_named("cal-pop-input")
            }
            Message::CalPopTime(minutes) => {
                self.cal_slot = minutes;
                focus_named("cal-pop-input")
            }
            Message::CalMiniShift(by) => {
                let on = self.cal_on();
                let (year, month) = self.cal_mini.unwrap_or((on.year, on.month));
                let at = dates::Date {
                    year,
                    month,
                    day: 1,
                };
                if let Some(moved) = at.plus_months(by) {
                    self.cal_mini = Some((moved.year, moved.month));
                }
                Task::none()
            }
            Message::CalDraft(text) => {
                self.cal_draft = text;
                Task::none()
            }
            Message::CalAdd => self.cal_add(),
            Message::ContextEnter => match self.context.as_ref().map(|open| open.pick) {
                Some(at) => self.context_run(at),
                None => Task::none(),
            },
            Message::ContextKey => {
                self.context_for_choice();
                Task::none()
            }
            Message::ContextEditor { byte } => {
                // A right-press in a selection keeps it. Anywhere else it puts the caret there.
                let inside = self
                    .body
                    .selection_bounds()
                    .is_some_and(|(from, to)| (from..=to).contains(&byte));
                if !inside {
                    self.body
                        .place_byte(markdown::snap_caret(&self.body.text(), byte));
                }
                self.open_context(context::Target::Editor);
                Task::none()
            }
            Message::Chain(messages) => {
                Task::batch(messages.into_iter().map(|message| self.update(message)))
            }
            Message::HabitKeep => {
                self.habit_confirm = None;
                Task::none()
            }
            Message::HabitRemove(key) => self.remove_habit(&key),
            Message::HabitEraseOrphans => {
                self.erase_orphan_checkins();
                Task::none()
            }
            Message::HabitEdit(key) => {
                let found = self.habits_note_id().zip(
                    self.habits
                        .iter()
                        .find(|habit| habit.key() == key)
                        .map(|habit| habit.line),
                );
                match found {
                    Some((id, line)) => self.update(Message::OpenAt { id, line }),
                    None => Task::none(),
                }
            }
            Message::QuickKeep => {
                self.quick_literal = !self.quick_literal;
                focus_named("task-input")
            }
            Message::ToggleProps => {
                self.props_open = !self.props_open;
                Task::none()
            }
            Message::GraphCamera(cam) => {
                self.graph_cam = cam;
                Task::none()
            }
            Message::RenameGroupOpen(key) => {
                self.palette = None;
                self.capture = None;
                self.templates_open = false;
                let shown = self.group_display(&key);
                self.rename = Some((key, shown));
                focus_named("rename-input")
            }
            Message::RenameText(text) => {
                if let Some(held) = self.rename.as_mut() {
                    held.1 = text;
                }
                Task::none()
            }
            Message::RenameSave => self.rename_save(),
            Message::CloseOverlays => {
                self.export_open = None;
                self.meta_menu = None;
                self.context = None;
                self.rename = None;
                self.palette = None;
                self.capture = None;
                self.templates_open = false;
                self.cal_pop = false;
                Task::none()
            }
            Message::ToggleDeleted => {
                self.leave_group_view();
                self.leave_group_edit();
                self.deleted_open = !self.deleted_open;
                self.graph_open = false;
                self.graph = None;
                if self.compact() {
                    self.detail = self.deleted_open;
                }
                self.refresh_deleted();
                Task::none()
            }
            Message::RestoreNote(id) => {
                let Some(note) = self.deleted.iter().find(|note| note.id == id).cloned() else {
                    return Task::none();
                };
                self.restore_text(note.id, note.title, note.body)
            }
            Message::ToggleHistory => {
                self.leave_group_view();
                self.leave_group_edit();
                self.history_open = !self.history_open;
                self.deleted_open = false;
                self.graph_open = false;
                self.graph = None;
                if self.history_open {
                    self.refresh_history();
                }
                Task::none()
            }
            Message::ViewVersion(version) => {
                if let (Some(id), Some(found)) = (
                    self.selected.clone(),
                    self.versions.iter().find(|item| item.version == version),
                ) {
                    self.older = Some(OlderNote {
                        id,
                        title: found.title.clone(),
                        body: found.body.clone(),
                    });
                    self.history_open = false;
                    self.reading = false;
                }
                Task::none()
            }
            Message::RestoreVersion(version) => {
                let (Some(id), Some(found)) = (
                    self.selected.clone(),
                    self.versions
                        .iter()
                        .find(|item| item.version == version)
                        .cloned(),
                ) else {
                    return Task::none();
                };
                self.restore_text(id, found.title, found.body)
            }
            Message::RestoreOlder => {
                let Some(older) = self.older.as_ref() else {
                    return Task::none();
                };
                let (id, title, body) = (older.id.clone(), older.title.clone(), older.body.clone());
                self.restore_text(id, title, body)
            }
            Message::Restored(result) => self.finish_restore(result),
            Message::ToggleGraph => {
                self.leave_group_view();
                self.leave_group_edit();
                self.deleted_open = false;
                self.graph_open = !self.graph_open;
                self.graph_cam = GraphCam::default();
                // With a group selected, the graph opens on it. The graph looks at one top-level
                // group at a time, so a group inside another opens on the one it is inside.
                self.graph_group = if self.graph_open {
                    self.tag
                        .as_ref()
                        .and_then(|tag| tag_path(tag).first().map(|top| top.to_lowercase()))
                } else {
                    None
                };
                // On a narrow window the graph is the thing opened from the list, and closing it
                // goes back to the list.
                if self.compact() {
                    self.detail = self.graph_open;
                }
                self.refresh_graph();
                Task::none()
            }
            Message::DragStart { group, id } => {
                self.list_drag = Some(ListDrag {
                    group,
                    id,
                    over: None,
                });
                Task::none()
            }
            Message::Fold(id) => {
                if !self.folded.remove(&id) {
                    self.folded.insert(id);
                }
                let _ = profile::store_folds(&self.dir, &self.folded);
                Task::none()
            }
            Message::ShowLinks => {
                self.show_context = true;
                self.context_shut = false;
                Task::none()
            }
            Message::OpenCalendar(whose) => {
                if self.cal == Some(whose) {
                    self.cal = None;
                } else {
                    // Read the clock first, so the calendar opens on the day it really is.
                    self.refresh_clock();
                    let shown =
                        dates::Date::parse(&self.draft(whose).date).unwrap_or(self.clock.today);
                    self.cal_month = (shown.year, shown.month);
                    self.cal = Some(whose);
                }
                Task::none()
            }
            Message::CloseCalendar => {
                self.cal = None;
                Task::none()
            }
            Message::CalMonth(delta) => {
                let (year, month) = self.cal_month;
                self.cal_month = dates::shift_month(year, month, delta);
                Task::none()
            }
            Message::PickDay(text) => {
                // Only a day that exists is taken, so what is written is always a real date.
                if dates::Date::parse(&text).is_some()
                    && let Some(whose) = self.cal
                {
                    self.draft_mut(whose).date = text;
                }
                self.cal = None;
                Task::none()
            }
            Message::PickQuick(days) => {
                // Worked out here, after reading the clock, and not when the button was drawn.
                self.refresh_clock();
                if let Some(whose) = self.cal
                    && let Some(day) = self.clock.today.plus_days(days)
                {
                    self.draft_mut(whose).date = day.to_string();
                }
                self.cal = None;
                Task::none()
            }
            Message::ClearDue => {
                if let Some(whose) = self.cal {
                    self.draft_mut(whose).clear();
                }
                self.cal = None;
                Task::none()
            }
            Message::StepTime { hours, minutes } => {
                if let Some(whose) = self.cal {
                    self.refresh_clock();
                    let today = self.clock.today;
                    let draft = self.draft_mut(whose);
                    if draft.date.is_empty() {
                        draft.date = today.to_string();
                    }
                    // From the time there is, or from nine in the morning when there is none.
                    let from = due::Time::parse(&draft.time).map_or(9 * 60, due::Time::minutes);
                    let to = (i64::from(from) + i64::from(hours) * 60 + i64::from(minutes))
                        .rem_euclid(24 * 60);
                    draft.time = due::Time::new(
                        u32::try_from(to / 60).unwrap_or(9),
                        u32::try_from(to % 60).unwrap_or(0),
                    )
                    .map_or_else(String::new, |time| time.to_string());
                }
                Task::none()
            }
            Message::SetTime(text) => {
                if let Some(whose) = self.cal {
                    self.refresh_clock();
                    let today = self.clock.today;
                    let draft = self.draft_mut(whose);
                    if text.is_empty() || due::Time::parse(&text).is_some() {
                        if !text.is_empty() && draft.date.is_empty() {
                            draft.date = today.to_string();
                        }
                        draft.time = text;
                    }
                }
                Task::none()
            }
            Message::SetRepeat(repeat) => {
                if let Some(whose) = self.cal {
                    self.refresh_clock();
                    let today = self.clock.today;
                    let draft = self.draft_mut(whose);
                    // A repeat needs a day to start from. Without one it starts today.
                    if repeat.is_some() && draft.date.is_empty() {
                        draft.date = today.to_string();
                    }
                    draft.repeat = repeat;
                }
                Task::none()
            }
            Message::RepeatEvery(delta) => {
                if let Some(whose) = self.cal {
                    let draft = self.draft_mut(whose);
                    if let Some(repeat) = &mut draft.repeat
                        && repeat.unit != due::Unit::Weekday
                    {
                        let every = i64::from(repeat.every) + i64::from(delta);
                        repeat.every = u32::try_from(every.clamp(1, 99)).unwrap_or(1);
                    }
                }
                Task::none()
            }
            Message::ClockTick => {
                self.refresh_clock();
                Task::none()
            }
            Message::ToggleTaskUnderCaret => {
                let line = self.body.cursor().position.line;
                let state = markdown::task_lines(&self.body.text())
                    .into_iter()
                    .find(|task| task.line == line)
                    .map(|task| task.done);
                if let Some(done) = state {
                    self.update(Message::SetOpenTask { line, done: !done })
                } else {
                    self.insert_mark(FormatKind::Task);
                    self.note_follow(true)
                }
            }
            Message::PickHour12(on) => {
                self.hour12 = on;
                clock::set_hour12(on);
                self.persist_profile();
                Task::none()
            }
            Message::PickWeekMonday(on) => {
                self.week_monday = on;
                self.persist_profile();
                Task::none()
            }
            Message::SetHomeHere => {
                if let Some(name) = self.zone_name.clone() {
                    self.home_zone = name;
                    self.trip = None;
                    self.persist_profile();
                    self.say("This is home now.");
                }
                Task::none()
            }
            Message::DismissTrip => {
                self.trip_dismissed = Some(self.zone_key());
                Task::none()
            }
            Message::BackToList => {
                self.detail = false;
                self.history_open = false;
                self.deleted_open = false;
                self.graph_open = false;
                self.graph = None;
                self.cal = None;
                Task::none()
            }
            Message::ShowTaskView(view) => {
                // On a narrow window the views are the list, and choosing one opens its tasks.
                if self.compact() {
                    self.detail = true;
                }
                self.task_view = view;
                self.task_mode = TaskMode::List;
                Task::none()
            }
            Message::ShowTaskMode(mode) => {
                // From another tab it comes to the Tasks tab first.
                let first = if self.screen == Screen::Tasks {
                    Task::none()
                } else {
                    self.update(Message::ShowTasks)
                };
                if self.compact() {
                    self.detail = true;
                }
                self.task_mode = mode;
                let then = match mode {
                    TaskMode::Habits => self.adopt_habit_ids(),
                    TaskMode::Calendar => {
                        self.refresh_clock();
                        self.cal_to_morning()
                    }
                    TaskMode::List => Task::none(),
                };
                Task::batch([first, then])
            }
            Message::ToggleHabitsNote => {
                self.habits_note_open = !self.habits_note_open;
                Task::none()
            }
            Message::ToggleTasksNote => {
                self.tasks_note_open = !self.tasks_note_open;
                Task::none()
            }
            Message::RowHover(id, over) => {
                if let Some(drag) = &mut self.list_drag {
                    if over {
                        drag.over = Some(id.clone());
                    } else if drag.over.as_deref() == Some(id.as_str()) {
                        drag.over = None;
                    }
                }
                if over {
                    self.hover_row = Some(id);
                } else if self.hover_row.as_deref() == Some(id.as_str()) {
                    self.hover_row = None;
                }
                Task::none()
            }
            Message::AskDeleteNote(id) => {
                if self.selected.as_deref() != Some(id.as_str()) {
                    self.show_note(&id);
                }
                if self.selected.as_deref() == Some(id.as_str()) {
                    self.confirm_delete = true;
                }
                Task::none()
            }
            Message::FocusBar => {
                self.slide_bar.set(!self.slide_bar.open);
                self.settle_slides();
                Task::none()
            }
            Message::FinishAlias => {
                self.alias_editing = None;
                self.member_ask = None;
                Task::none()
            }
            Message::WipeDraft(text) => {
                self.wipe_draft = text;
                Task::none()
            }
            Message::ExportNotes => self.export_notes(),
            Message::ExportGroup(kind) => {
                self.export_group(kind);
                Task::none()
            }
            Message::ExportNote(kind) => {
                self.export_open_note(kind);
                Task::none()
            }
            Message::ConfirmWipe => self.wipe_notebook(),
            Message::Undo => {
                self.undo_note();
                self.note_follow(true)
            }
            Message::Redo => {
                self.redo_note();
                self.note_follow(true)
            }
            Message::TaskQuery(query) => {
                self.task_query = query;
                Task::none()
            }
            Message::BeginTaskEdit { id, line } => {
                let label = self
                    .tasks
                    .iter()
                    .find(|task| task.note_id == id && task.line == line)
                    .map(|task| task.text.clone())
                    .unwrap_or_default();
                self.edit_due = DueDraft::from_due(due::Due::of(&markdown::without_cites(&label)));
                self.task_rename_text = markdown::task_words(&label);
                self.task_rename = Some((id, line));
                Task::none()
            }
            Message::TaskLabel(text) => {
                self.task_rename_text = text;
                Task::none()
            }
            Message::CommitTaskRename => self.commit_task_rename(),
            Message::CancelTaskEdit => {
                self.task_rename = None;
                self.task_rename_text.clear();
                self.edit_due.clear();
                Task::none()
            }
            Message::RemoveTask { id, line } => self.remove_listed_task(&id, line),
            Message::MoveTask { id, line, up } => self.move_listed_task(&id, line, up),
            Message::ToggleDone => {
                self.hide_done = !self.hide_done;
                Task::none()
            }
            Message::AskClearDone => {
                if self.tasks.iter().any(|task| task.done) {
                    self.confirm_clear = true;
                }
                Task::none()
            }
            Message::CancelClearDone => {
                self.confirm_clear = false;
                Task::none()
            }
            Message::ClearDone => self.clear_done_tasks(),
            Message::CopyChat(text) => {
                self.say("Message copied.");
                clipboard::write(text)
            }
            Message::ChatQuery(query) => {
                self.chat_query = query;
                Task::none()
            }
            Message::FindOpen => {
                self.find_open = !self.find_open;
                if self.find_open {
                    self.find_at = usize::MAX;
                    self.screen = Screen::Notes;
                    self.sheet = Sheet::None;
                    self.detail = true;
                }
                Task::none()
            }
            Message::ReplaceToggle => {
                self.replace_open = !self.replace_open;
                if self.replace_open && !self.find_open {
                    self.find_open = true;
                    self.find_at = usize::MAX;
                    self.screen = Screen::Notes;
                    self.sheet = Sheet::None;
                    self.detail = true;
                }
                Task::none()
            }
            Message::ReplaceText(text) => {
                self.replace_text = text;
                Task::none()
            }
            Message::ReplaceOne => {
                self.replace_one();
                self.note_reveal()
            }
            Message::ReplaceAll => {
                self.replace_all();
                self.note_follow(true)
            }
            Message::PickDateFilter(filter) => {
                self.date_filter = filter;
                self.refresh_shown();
                Task::none()
            }
            Message::FindQuery(query) => {
                self.find_query = query;
                self.find_at = usize::MAX;
                Task::none()
            }
            Message::FindNext => {
                self.seek_find(true);
                self.note_reveal()
            }
            Message::FindPrev => {
                self.seek_find(false);
                self.note_reveal()
            }
            Message::Mods { command, shift } => {
                self.command_down = command;
                self.shift_down = shift;
                Task::none()
            }
            Message::PickInvite(pick) => {
                self.invite_pick = Some(pick);
                Task::none()
            }
            Message::ToggleNoteSearch => self.toggle_note_search(),
            Message::ToggleTaskSearch => self.toggle_task_search(),
            Message::ToggleChatSearch => self.toggle_chat_search(),
            Message::WelcomeStored => {
                if !self.recovery_phrase.is_empty() {
                    // A new notebook is offered backups that are made for it. It can say no.
                    self.backup_plan = backups::Plan::RECOMMENDED;
                    self.keep_custom = false;
                    self.keep_draft = self.backup_plan.keep.to_string();
                    self.welcome = Some(WelcomeStep::Backup);
                }
                Task::none()
            }
            Message::WelcomeDone => {
                self.welcome = None;
                self.seen = true;
                self.persist_profile();
                self.say("This notebook is on this computer.");
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        // The screen is always the first layer, so what is over it never moves it in the tree.
        let mut layers = stack![self.screen_view()].width(Fill).height(Fill);
        if let Some(sheet) = self.context_sheet() {
            layers = layers.push(dim_layer(
                sheet,
                Message::ToggleContext,
                iced::alignment::Horizontal::Right,
                0.0,
            ));
        }
        if let Some((card, close)) = self.modal() {
            layers = layers.push(dim_layer(
                card,
                close,
                iced::alignment::Horizontal::Center,
                16.0,
            ));
        }
        if let Some(pill) = self.status_pill() {
            layers = layers.push(
                container(pill)
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::alignment::Horizontal::Left)
                    .align_y(iced::alignment::Vertical::Bottom)
                    .padding(16),
            );
        }
        if let Some(notice) = self.backup_notice() {
            // The last layer, so it does not move anything under it in the tree, and it only
            // takes the presses that are on it. The rest of the window works as it did.
            layers = layers.push(
                container(notice)
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Bottom)
                    .padding(16),
            );
        }
        if let Some(card) = self.entry_layer() {
            layers = layers.push(card);
        }
        if let Some(menu) = self.context_layer() {
            layers = layers.push(menu);
        }
        if let Some(left) = self.veil() {
            // The last layer, over the page and not the left panel: the page's own color at a
            // strength that falls to nothing. It takes no presses, so the page works under it.
            let bg = self.ink().bg;
            let edge = if self.compact() || !self.show_list {
                0.0
            } else {
                self.side_width() + 1.0
            };
            layers = layers.push(
                container(container(space()).width(Fill).height(Fill).style(
                    move |_theme: &Theme| container::Style {
                        background: Some(iced::Background::Color(Color { a: left, ..bg })),
                        ..Default::default()
                    },
                ))
                .width(Fill)
                .height(Fill)
                .padding(iced::Padding {
                    left: edge,
                    ..iced::Padding::ZERO
                }),
            );
        }
        Wheel {
            child: layers.into(),
        }
        .into()
    }

    /// Whether a screen is up that anything can float over.
    fn has_screen(&self) -> bool {
        self.notebook.is_some() && self.welcome.is_none() && !self.breeze_on()
    }

    /// The panel on the right as a sheet from the right edge, when there is no room for it beside
    /// the page, or on a narrow window.
    fn context_sheet(&self) -> Option<Element<'_, Message>> {
        let showing = self.has_screen()
            && self.show_context
            && self.context_room()
            && !self.side_by_side_context()
            && !self.focused()
            && (!self.compact() || self.detail);
        showing.then(|| self.context_pane())
    }

    /// A question or a choice that takes the middle of the window and the rest of it waits: the
    /// same on a large window and a small one. The card and what closes it.
    fn modal(&self) -> Option<(Element<'_, Message>, Message)> {
        if !self.has_screen() {
            return None;
        }
        if self.palette.is_some() {
            return Some((self.palette_card(), Message::CloseOverlays));
        }
        if self.capture.is_some() {
            return Some((self.capture_card(), Message::CloseOverlays));
        }
        if self.rename.is_some() {
            return Some((self.rename_card(), Message::CloseOverlays));
        }
        if self.templates_open {
            return Some((self.templates_card(), Message::CloseOverlays));
        }
        if let Some(subject) = self.export_open {
            return Some((self.export_card(subject), Message::CloseOverlays));
        }
        if self.cal_pop && self.screen == Screen::Tasks {
            return Some((self.cal_pop_card(), Message::CloseOverlays));
        }
        if self.confirm_delete {
            return Some((self.delete_confirm(), Message::CancelDelete));
        }
        if self.send_open {
            return Some((self.send_card(), Message::CancelSend));
        }
        if self.confirm_clear && self.screen == Screen::Tasks {
            return Some((
                container(self.clear_confirm())
                    .width(Fill)
                    .max_width(380)
                    .padding(18)
                    .style(card_style)
                    .into(),
                Message::CancelClearDone,
            ));
        }
        if let (Some(whose), true) = (self.cal, self.screen == Screen::Tasks && self.compact()) {
            return Some((self.calendar_card(whose), Message::CloseCalendar));
        }
        None
    }

    /// Which chat to send the open note to.
    fn send_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut choices = column![].spacing(4).width(Fill);
        for chat in &self.chats {
            let chosen = self.send_choice.as_deref() == Some(chat.id.as_str());
            choices = choices.push(
                button(text(self.chat_name(chat)).size(15).width(Fill))
                    .width(Fill)
                    .padding([8.0, 10.0])
                    .on_press(Message::ChooseSend(chat.id.clone()))
                    .style(list_row(chosen)),
            );
        }
        let list_h = self
            .chats
            .iter()
            .fold(0.0_f32, |height, _| (height + 40.0).min(240.0))
            .max(40.0);
        container(
            column![
                text("Send to which chat?").font(serif()).size(18),
                text("The words are copied into the chat. The note stays as it is.")
                    .size(12)
                    .color(ink.muted),
                vscroll(choices).height(list_h).width(Fill),
                row![
                    ghost_label("Cancel", Message::CancelSend),
                    space().width(Fill),
                    action_label("Send", Message::ConfirmSend),
                ]
                .align_y(iced::Alignment::Center),
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(380)
        .padding(18)
        .style(card_style)
        .into()
    }

    fn screen_view(&self) -> Element<'_, Message> {
        if self.breeze_on() {
            return self.breeze_screen();
        }
        if self.open_error == "this folder is locked" {
            return self.unlock_screen();
        }
        if self.notebook.is_none() && self.open_error.is_empty() {
            return self.onboarding_screen();
        }
        if self.welcome.is_some() {
            return self.welcome_screen();
        }
        if self.compact() {
            return column![
                self.compact_title(),
                hairline(),
                self.compact_body(),
                hairline(),
                self.bottom_bar(),
            ]
            .height(Fill)
            .into();
        }
        // The panels are always in the row, at a width that eases between its full size and none,
        // so the page does not change place in the tree and lose the caret when they go.
        let t = self.panel_shown();
        let mut left = row![];
        let mut left_full = 28.0;
        if self.show_list {
            left = left.push(self.sidebar()).push(hairline_v());
            left_full += self.side_width() + 1.0;
        }
        left = left.push(self.edge_toggle(true));
        let mut right = row![];
        let mut right_full = 0.0;
        if self.context_room() {
            right = right.push(self.edge_toggle(false));
            right_full += 28.0;
            if self.show_context && self.side_by_side_context() {
                right = right.push(hairline_v()).push(self.context_pane());
                right_full += CONTEXT_WIDTH + 1.0;
            }
        }
        let body = row![
            container(left).width(left_full * t).height(Fill).clip(true),
            self.main(),
            container(right)
                .width(right_full * t)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .clip(true),
        ]
        .width(Fill)
        .height(Fill);
        body.into()
    }

    /// A small pill at the lower left of the window, with the saved mark and the globe, while the
    /// left panel is hidden. Settings and light and dark stay in the panel, so they are one press
    /// away by opening it.
    fn status_pill(&self) -> Option<Element<'_, Message>> {
        if self.show_list || self.compact() || !self.has_screen() {
            return None;
        }
        let mut pill = row![].spacing(4).align_y(iced::Alignment::Center);
        if self.notebook.is_some() && !self.editor_dirty() {
            pill = pill.push(text("✓").size(18).color(Color::from_rgb8(46, 140, 96)));
        }
        pill = pill.push(anchored(
            icon_button(globe_handle(self.globe_color()), Message::ToggleSyncPop),
            self.sync_open.then(|| self.sync_card()),
            Message::ToggleSyncPop,
        ));
        Some(container(pill).padding([2, 10]).style(card_style).into())
    }

    /// The same at the bottom of the left panel: settings and the light and dark switch on the
    /// left, the saved mark and the globe on the right.
    fn status_row(&self) -> Element<'_, Message> {
        let mut row_ = row![
            icon_button(gear_handle(self.is_dark()), Message::ShowSettings),
            icon_button(mode_handle(self.is_dark()), Message::ToggleTheme),
            space().width(Fill),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        if self.notebook.is_some() && !self.editor_dirty() {
            row_ = row_.push(text("✓").size(18).color(Color::from_rgb8(46, 140, 96)));
        }
        row_ = row_.push(anchored(
            icon_button(globe_handle(self.globe_color()), Message::ToggleSyncPop),
            self.sync_open.then(|| self.sync_card()),
            Message::ToggleSyncPop,
        ));
        container(row_).padding([6, 12]).width(Fill).into()
    }

    fn globe_color(&self) -> [u8; 3] {
        let on = if self.net_mode == ambient_cli::NetMode::ThisComputer {
            self.relay_ready
        } else {
            self.net_up
        };
        if !on {
            [140, 133, 122]
        } else if self.pending {
            [184, 78, 62]
        } else {
            [46, 140, 96]
        }
    }

    fn sync_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let on = if self.net_mode == ambient_cli::NetMode::ThisComputer {
            self.relay_ready
        } else {
            self.net_up
        };
        let relay = match self.net_mode {
            ambient_cli::NetMode::ThisComputer if self.relay_ready && self.relay_ours => {
                "Relay is on. Cleartext on this computer only. Not a public server."
            }
            ambient_cli::NetMode::ThisComputer if self.relay_ready => {
                "Relay is on, started by another window. Cleartext on this computer only."
            }
            ambient_cli::NetMode::ThisComputer => "Relay is off.",
            ambient_cli::NetMode::List => "Using the introduction list.",
            ambient_cli::NetMode::Pin => "Using a pinned relay.",
        };
        let switch = if self.relay_ready && self.relay_ours {
            "Turn relay off"
        } else if self.relay_ready {
            "Relay is not this window's"
        } else {
            "Turn relay on"
        };
        let state = if self.editor_dirty() {
            "Still writing."
        } else if on && self.pending {
            "Changes have not synced."
        } else if on {
            "Synced."
        } else {
            "Saved on this computer."
        };
        let cadence = if self.net_mode == ambient_cli::NetMode::ThisComputer && !self.relay_ready {
            "Turn the relay on to sync."
        } else if on {
            "Syncs on its own every few seconds."
        } else if self.sync_detail == "No relay answered." {
            "No relay answered."
        } else {
            "Syncs on its own every few seconds."
        };
        let line = iced::Length::Fixed(if self.advanced { 340.0 } else { 276.0 });
        let switch_button = if self.relay_ready && !self.relay_ours {
            ghost_label(switch, Message::ToggleRelay)
        } else {
            action_label(switch, Message::ToggleRelay)
        };
        let mut column = column![
            text(state).font(serif()).size(20).width(line),
            text(cadence).size(13).color(ink.muted).width(line),
            text(relay).size(13).color(ink.muted).width(line),
            text(self.sync_detail.as_str())
                .size(13)
                .color(ink.text)
                .width(line),
            switch_button,
            ghost_label(
                if self.advanced {
                    "Hide advanced"
                } else {
                    "Advanced"
                },
                Message::ToggleAdvanced,
            ),
        ]
        .spacing(8);
        if self.advanced {
            column = column
                .push(text_input("Pinned relay", &self.pin_draft).on_input(Message::PinDraft));
            column = column.push(
                text_input("Backup relay", &self.backup_draft).on_input(Message::BackupDraft),
            );
            column = column.push(action_label("Save pinned relay", Message::SavePinned));
            column = column.push(ghost_label("This computer", Message::UseThisComputer));
            if ambient_cli::INTRODUCTION.is_empty() {
                column = column.push(
                    text("No public relays are listed yet.")
                        .size(13)
                        .color(ink.muted)
                        .width(line),
                );
            }
        }
        container(column)
            .padding(14)
            .width(if self.advanced { 380 } else { 300 })
            .style(card_style)
            .into()
    }

    fn sidebar(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let tasks_name = self.tasks_tab();
        let chat_name = self.chat_tab();
        let modes = container(
            row![
                segment(
                    "Notes",
                    self.screen == Screen::Notes && self.sheet != Sheet::Settings,
                    Message::ShowNotes,
                ),
                segment(
                    &tasks_name,
                    self.screen == Screen::Tasks && self.sheet != Sheet::Settings,
                    Message::ShowTasks,
                ),
                segment(
                    &chat_name,
                    self.screen == Screen::Chat && self.sheet != Sheet::Settings,
                    Message::ShowChat,
                ),
            ]
            .spacing(4),
        )
        .padding(4)
        .width(Fill)
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(ink.bg)),
            border: iced::Border {
                radius: 10.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        });
        let mut side = column![text("Aerodash").font(serif()).size(24), modes]
            .spacing(14)
            .padding(16)
            .width(Fill)
            .height(Fill);
        if self.sheet == Sheet::Settings {
            side = side.push(self.settings_index());
        } else if self.screen == Screen::Chat {
            side = side.push(action_fill("Invite", Message::ShowInvite));
            if self.chats.is_empty() {
                side = side.push(text("No conversations yet.").size(13).color(ink.muted));
            }
            for chat in &self.chats {
                let selected = self.chat_id.as_deref() == Some(chat.id.as_str());
                let (preview, time) = self.chat_last.get(&chat.id).cloned().unwrap_or_default();
                side = side.push(chat_row(
                    &self.chat_name(chat),
                    &self.who_line(chat),
                    &preview,
                    &time,
                    &chat.id,
                    selected,
                    self.chat_is_new(&chat.id),
                ));
            }
        } else if self.screen == Screen::Tasks {
            side = side.push(self.task_modes());
            side = side.push(vscroll(self.task_side()).height(Fill).width(Fill));
        } else {
            side = side.push(self.note_index());
        }
        // What the window has to say, under the list. The line is always there, so the controls
        // under it keep their place.
        let said = container(text(self.message.as_str()).size(12).color(ink.muted))
            .padding([4, 16])
            .width(Fill);
        container(column![side, said, hairline(), self.status_row()].height(Fill))
            .width(self.side_width())
            .height(Fill)
            .style(surface_pane)
            .into()
    }

    /// The panel on the left of the List: the ways to look at the tasks. Dates, the groups the
    /// notes with tasks are in, and the notes.
    /// The left panel for the mode the Tasks tab is in.
    fn task_side(&self) -> iced::widget::Column<'_, Message> {
        match self.task_mode {
            TaskMode::List => self.task_sidebar(),
            TaskMode::Calendar => self.cal_sidebar(),
            TaskMode::Habits => self.habit_sidebar(),
        }
    }

    fn task_sidebar(&self) -> iced::widget::Column<'_, Message> {
        let ink = self.ink();
        let count = |view: &TaskView| {
            self.tasks
                .iter()
                .filter(|task| {
                    self.in_view(task, view)
                        && if *view == TaskView::Open
                            || matches!(
                                view,
                                TaskView::Group(_) | TaskView::NoteGroup(_) | TaskView::Note(_)
                            )
                        {
                            !task.done
                        } else {
                            true
                        }
                })
                .count()
        };
        let label = |text_in: &str| {
            text(text_in.to_uppercase())
                .size(11)
                .color(ink.muted)
                .width(Fill)
        };
        let mut panel = column![self.clock_block(), space().height(8), label("Views")]
            .spacing(2)
            .width(Fill);
        for (name, view) in [
            ("Today", TaskView::Today),
            ("Overdue", TaskView::Overdue),
            ("Upcoming", TaskView::Upcoming),
            ("No date", TaskView::NoDate),
            ("All open", TaskView::Open),
            ("Done", TaskView::Done),
        ] {
            let n = count(&view);
            panel = panel.push(self.task_view_row(name, n, 0, view));
        }
        // Groups: the groups written on tasks, and every group that contains one.
        let mut groups: BTreeMap<String, (String, usize, std::collections::BTreeSet<usize>)> =
            BTreeMap::new();
        for (index, task) in self.tasks.iter().enumerate() {
            for tag in &markdown::task_tags(&task.text) {
                let parts = tag_path(tag);
                for at in 0..parts.len() {
                    let key = group_key(parts.get(..=at).unwrap_or(&[]));
                    let name = parts
                        .get(at)
                        .map_or_else(String::new, |part| (*part).to_owned());
                    let entry = groups
                        .entry(key)
                        .or_insert_with(|| (name, 0, std::collections::BTreeSet::new()));
                    if !task.done && entry.2.insert(index) {
                        entry.1 += 1;
                    }
                }
            }
        }
        if !groups.is_empty() {
            panel = panel.push(space().height(10)).push(label("Groups"));
            for (key, (name, open, _)) in &groups {
                let depth = key.matches('/').count();
                panel = panel.push(self.task_view_row(
                    name,
                    *open,
                    depth,
                    TaskView::Group(key.clone()),
                ));
            }
        }
        let notes = self.task_note_rows();
        if !notes.is_empty() {
            panel = panel.push(space().height(10)).push(label("Notes"));
            for row in notes {
                panel = panel.push(row);
            }
        }
        panel
    }

    /// Every note that has a task, in the groups the Notes tab puts them in, with how many tasks
    /// are still open in each.
    fn task_note_rows(&self) -> Vec<Element<'_, Message>> {
        let with_tasks: Vec<NoteSummary> = self
            .catalog
            .iter()
            .filter(|note| self.tasks.iter().any(|task| task.note_id == note.id))
            .cloned()
            .collect();
        let open_in = |id: &str| {
            self.tasks
                .iter()
                .filter(|task| task.note_id == id && !task.done)
                .count()
        };
        let mut rows = Vec::new();
        for line in group_outline(&with_tasks, &BTreeSet::new(), &BTreeMap::new()) {
            match line {
                ListLine::Group {
                    path, name, depth, ..
                } => {
                    let open = self.open_tasks_in_group(&path);
                    rows.push(self.task_view_row(&name, open, depth, TaskView::NoteGroup(path)));
                }
                ListLine::Note { index, depth, .. } => {
                    if let Some(note) = with_tasks.get(index) {
                        let title = if note.title.is_empty() {
                            "Untitled".to_owned()
                        } else {
                            note.title.clone()
                        };
                        rows.push(self.task_view_row(
                            &title,
                            open_in(&note.id),
                            depth,
                            TaskView::Note(note.id.clone()),
                        ));
                    }
                }
            }
        }
        rows
    }

    /// What day and time it is, and in which zone, so that no date on the page is read against a
    /// guess. It is the reading every date and every late task on this screen is worked out from.
    fn clock_block(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let month = dates::MONTHS
            .get(usize::try_from(today.month.saturating_sub(1)).unwrap_or(0))
            .copied()
            .unwrap_or("");
        let zone = if self.clock.zone.is_empty() {
            self.clock.offset_label()
        } else {
            format!("{} ({})", self.clock.zone, self.clock.offset_label())
        };
        container(
            column![
                text(format!("{}, {month} {}", today.weekday_full(), today.day))
                    .font(serif())
                    .size(17),
                text(format!("{} · {zone}", self.clock.time_label()))
                    .size(12)
                    .color(ink.muted),
            ]
            .spacing(2),
        )
        .padding([6, 8])
        .into()
    }

    fn task_view_row(
        &self,
        name: &str,
        count: usize,
        depth: usize,
        view: TaskView,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        let active = self.task_view == view;
        let mut line = row![].align_y(iced::Alignment::Center);
        for _ in 0..depth {
            line = line.push(space().width(12)).push(hairline_v());
        }
        line.push(
            button(
                row![
                    text(name.to_owned()).size(13).width(Fill),
                    text(count.to_string()).size(12).color(ink.muted),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            )
            .width(Fill)
            .padding([6.0, 8.0])
            .on_press(Message::ShowTaskView(view))
            .style(list_row(active)),
        )
        .into()
    }

    fn toggle_note_search(&mut self) -> Task<Message> {
        if self.note_search || !self.query.trim().is_empty() {
            self.note_search = false;
            self.query.clear();
            self.date_filter = DateFilter::Any;
            self.refresh_shown();
            Task::none()
        } else {
            self.note_search = true;
            focus_named("note-search")
        }
    }

    fn toggle_task_search(&mut self) -> Task<Message> {
        if self.task_search || !self.task_query.trim().is_empty() {
            self.task_search = false;
            self.task_query.clear();
            Task::none()
        } else {
            self.task_search = true;
            focus_named("task-search")
        }
    }

    fn toggle_chat_search(&mut self) -> Task<Message> {
        if self.chat_search || !self.chat_query.trim().is_empty() {
            self.chat_search = false;
            self.chat_query.clear();
            Task::none()
        } else {
            self.chat_search = true;
            focus_named("chat-search")
        }
    }

    fn note_index(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let searching = self.note_search || !self.query.trim().is_empty();
        let mut block = column![].spacing(8).width(Fill).height(Fill);
        if let Some(tag) = &self.tag {
            if !self.compact() {
                block = block.push(Self::back_to_all(tag));
            }
            block = block.push(self.group_header(tag));
        }
        block = block.push(row![
            space().width(Fill),
            mini_button(
                mini_handle(Mini::Graph, self.is_dark()),
                if self.graph_open {
                    "Back to the note"
                } else {
                    "Show notes and links as a graph"
                },
                Message::ToggleGraph,
            ),
            mini_button(
                mini_handle(Mini::Trash, self.is_dark()),
                if self.deleted_open {
                    "Back to the note"
                } else {
                    "Recently deleted"
                },
                Message::ToggleDeleted,
            ),
            mini_button(
                mini_handle(Mini::Search, self.is_dark()),
                if searching { "Close search" } else { "Search" },
                Message::ToggleNoteSearch,
            ),
        ]);
        if searching {
            let mut when = row![].spacing(4);
            for filter in DateFilter::ALL {
                when = when.push(
                    button(text(filter.label()).size(12))
                        .padding([4, 8])
                        .on_press(Message::PickDateFilter(filter))
                        .style(list_row(self.date_filter == filter)),
                );
            }
            block = block.push(
                text_input("Search notes", &self.query)
                    .id(iced::widget::Id::new("note-search"))
                    .on_input(Message::QueryChanged)
                    .on_submit(Message::FieldDone)
                    .padding(10)
                    .size(14)
                    .style(field_style),
            );
            block = block.push(when.wrap().vertical_spacing(4));
        }
        if self.notes.is_empty() {
            let empty = if self.catalog.is_empty() {
                "No notes yet."
            } else {
                "No notes match."
            };
            block = block.push(text(empty).size(13).color(ink.muted));
        }
        let list = self.list_rows();
        if let Some(tag) = &self.tag {
            block = block.push(self.group_hub(tag));
        }
        if let Some(from) = self
            .tag
            .as_ref()
            .and_then(|tag| self.group_backlinks.iter().find(|(key, _)| key == tag))
        {
            let mut linked = column![text("LINKED FROM").size(11).color(ink.muted)].spacing(2);
            for (id, title) in &from.1 {
                linked = linked.push(
                    button(text(title.clone()).size(13).width(Fill))
                        .width(Fill)
                        .padding([4, 8])
                        .on_press(Message::Select(id.clone()))
                        .style(list_row(false)),
                );
            }
            block = block.push(linked).push(hairline());
        }
        block = block.push(
            vscroll(list)
                .id(iced::widget::Id::new("note-list"))
                .height(Fill)
                .width(Fill),
        );
        if let Some(tag) = self.tag.as_ref().filter(|_| self.compact()) {
            block = block.push(Self::back_to_all(tag));
        }
        block.push(action_fill("New note", Message::NewNote)).into()
    }

    /// One button of the group's tools: its picture over a few words, so each can be told from the
    /// others at a glance, with a longer line when it is pointed at.
    fn tool_tile(
        &self,
        icon: Mini,
        label: String,
        hint: &'static str,
        message: Message,
        on: bool,
    ) -> Element<'static, Message> {
        let ink = self.ink();
        let face = button(
            column![
                iced_image::Image::new(mini_handle(icon, self.is_dark()))
                    .width(20)
                    .height(20),
                text(label)
                    .size(11)
                    .color(if on { ink.text } else { ink.muted })
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            ]
            .spacing(3)
            .align_x(iced::Alignment::Center)
            .width(Fill),
        )
        .width(iced::Length::FillPortion(1))
        .padding([6, 2])
        .on_press(message)
        .style(list_row(on));
        hover_label(face, hint)
    }

    /// What a group in view offers under the list, in two rows of buttons with a picture each:
    /// how to look at it, and what belongs to it.
    fn group_hub(&self, tag: &str) -> Element<'_, Message> {
        let ink = self.ink();
        let words = self.group_words(tag);
        let notes = self.group_notes(tag).len();
        let open = self.open_tasks_in_group(tag);
        let said = format!(
            "{notes} {} \u{00B7} {} {}",
            if notes == 1 { "note" } else { "notes" },
            group_view::thousands(words),
            if words == 1 { "word" } else { "words" }
        );
        let tasks_label = if open == 0 {
            "Tasks".to_owned()
        } else {
            format!("{open} open")
        };
        let tasks = Message::Chain(vec![
            Message::ShowTaskMode(TaskMode::List),
            Message::ShowTaskView(TaskView::NoteGroup(tag.to_owned())),
        ]);
        let heading = |words: &'static str| text(words).size(11).color(ink.muted);
        column![
            text(said).size(12).color(ink.muted),
            heading("LOOK AT IT"),
            row![
                self.tool_tile(
                    Mini::Board,
                    "Board".to_owned(),
                    "Index cards with a synopsis and a status",
                    Message::ShowGroupView(Some(GroupView::Board)),
                    self.group_view == Some(GroupView::Board),
                ),
                self.tool_tile(
                    Mini::Outline,
                    "Outline".to_owned(),
                    "Rows with the synopsis, status, and words",
                    Message::ShowGroupView(Some(GroupView::Outline)),
                    self.group_view == Some(GroupView::Outline),
                ),
                self.tool_tile(
                    Mini::Pages,
                    "Write".to_owned(),
                    "Write every note in the group as one page",
                    Message::ShowGroupEdit(true),
                    self.writing_group(),
                ),
            ]
            .spacing(4),
            heading("THIS GROUP"),
            row![
                self.tool_tile(
                    Mini::Note,
                    "Note".to_owned(),
                    "The group's own note, with what it links to",
                    Message::ViewGroupNote(tag.to_owned()),
                    false,
                ),
                self.tool_tile(
                    Mini::Check,
                    tasks_label,
                    "The tasks written in this group's notes",
                    tasks,
                    false,
                ),
                self.tool_tile(
                    Mini::Export,
                    "Export".to_owned(),
                    "As an ePub, a Word file, a PDF book, or a web page",
                    Message::ExportOpen(export_view::Subject::Group),
                    false,
                ),
            ]
            .spacing(4),
        ]
        .spacing(6)
        .width(Fill)
        .into()
    }

    /// A group in the list: a handle to fold it, its name, and how many notes are in it. The
    /// name shows only that group's notes.
    fn group_row(
        &self,
        path: &str,
        name: &str,
        depth: usize,
        count: usize,
        open: bool,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        let mut line = row![].align_y(iced::Alignment::Center);
        for _ in 0..depth {
            line = line.push(space().width(14)).push(hairline_v());
        }
        line = line.push(mini_button(
            mini_handle(if open { Mini::Up } else { Mini::Down }, self.is_dark()),
            if open {
                "Fold this group"
            } else {
                "Open this group"
            },
            Message::Fold(path.to_owned()),
        ));
        let name_row = button(
            row![
                text(name.to_owned()).size(13).width(Fill),
                text(count.to_string()).size(12).color(ink.muted),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .width(Fill)
        .padding([4.0, 8.0])
        .on_press(Message::PickTag(Some(path.to_owned())))
        .style(list_row(false));
        // Dropping a note on its own group's name puts it first.
        let top = top_of(path);
        let landing = self
            .list_drag
            .as_ref()
            .is_some_and(|drag| drag.group == path && drag.over.as_deref() == Some(top.as_str()));
        let over = self.hover_row.as_deref() == Some(top.as_str());
        let mut face = row![name_row].align_y(iced::Alignment::Center);
        if over && self.list_drag.is_none() {
            face = face.push(mini_button(
                mini_handle(Mini::More, self.is_dark()),
                "More: read, export, rename",
                Message::OpenContext(context::Target::Group(path.to_owned())),
            ));
        }
        let line = line.push(
            mouse_area(face)
                .on_enter(Message::RowHover(top.clone(), true))
                .on_exit(Message::RowHover(top, false))
                .on_right_press(Message::OpenContext(context::Target::Group(
                    path.to_owned(),
                ))),
        );
        if landing {
            return column![line, drop_bar()].into();
        }
        line.into()
    }

    /// The name of the group in view, at the top of the left panel so it is plain which one is
    /// being worked on, with its menu beside it.
    fn group_header(&self, tag: &str) -> Element<'_, Message> {
        let menu = Message::OpenContext(context::Target::Group(tag.to_owned()));
        mouse_area(
            row![
                text(tag.to_owned()).font(serif()).size(20).width(Fill),
                mini_button(
                    mini_handle(Mini::More, self.is_dark()),
                    "More: read, export, rename",
                    menu.clone(),
                ),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .on_right_press(menu)
        .into()
    }

    /// The way back from a group to all the notes: at the top of the panel on a wide window, and
    /// at the bottom, where a thumb is, on a narrow one.
    fn back_to_all(tag: &str) -> Element<'static, Message> {
        let face = button(text("‹ All notes").size(13).width(Fill))
            .width(Fill)
            .padding([6.0, 8.0])
            .on_press(Message::PickTag(Some(tag.to_owned())))
            .style(list_row(false));
        hover_label(face, "Show all the notes and groups")
    }

    /// One note in the list, `depth` groups in.
    /// The rows under the search field: groups and notes, or the matches.
    fn list_rows(&self) -> iced::widget::Column<'_, Message> {
        let ink = self.ink();
        let mut list = column![].spacing(2).width(Fill);
        if self.list_drag.is_some() {
            list = list.push(
                text("Drop it on a note to put it beside that note, or on the group's name to put it first.")
                    .size(12)
                    .color(ink.muted),
            );
        }
        if self.query.trim().is_empty() && self.tag.is_none() && self.date_filter == DateFilter::Any
        {
            let pinned: Vec<&NoteSummary> = self
                .pinned
                .iter()
                .filter_map(|id| self.notes.iter().find(|note| note.id == *id))
                .collect();
            if !pinned.is_empty() {
                list = list.push(text("Pinned").size(12).color(ink.muted));
                for note in pinned {
                    list = list.push(self.note_row(note, 0, None));
                }
                list = list.push(text("All notes").size(12).color(ink.muted));
            }
            if !self.catalog.iter().any(|note| !note.tags.is_empty()) && !self.catalog.is_empty() {
                list = list.push(
                    text("Tags make groups. Novel/Part 1 is a group inside Novel.")
                        .size(12)
                        .color(ink.muted),
                );
            }
            for line in group_outline(&self.notes, &self.folded, &self.orders) {
                match line {
                    ListLine::Group {
                        path,
                        name,
                        depth,
                        count,
                        open,
                    } => list = list.push(self.group_row(&path, &name, depth, count, open)),
                    ListLine::Note {
                        index,
                        depth,
                        group,
                    } => {
                        if let Some(note) = self.notes.get(index) {
                            list = list.push(self.note_row(note, depth, Some(&group)));
                        }
                    }
                }
            }
        } else {
            // One group in view: its notes in the order set here, and movable.
            let key = self
                .tag
                .as_ref()
                .map(|tag| group_key(&tag_path(tag)))
                .filter(|_| self.query.trim().is_empty());
            let shown = self.shown_in_order();
            for note in shown {
                list = list.push(self.note_row(note, 0, key.as_deref()));
            }
        }
        if !self.query.trim().is_empty() && !self.search_chats.is_empty() {
            list = list.push(text("Conversations").size(12).color(ink.muted).width(Fill));
            for chat in &self.search_chats {
                list = list.push(self.chat_hit_row(chat));
            }
        }
        list
    }

    /// What shows on a note's row under the pointer: move, pin, delete.
    fn row_tools(&self, note: &NoteSummary, movable: Option<&str>) -> Element<'static, Message> {
        let mut tools = row![].spacing(0).align_y(iced::Alignment::Center);
        if let Some(key) = movable {
            tools = tools.push(grip(mini_handle(Mini::Grip, self.is_dark()), key, &note.id));
        }
        tools
            .push(mini_button(
                mini_handle(Mini::More, self.is_dark()),
                "More: pin, send, export, delete",
                Message::OpenContext(context::Target::Note(note.id.clone())),
            ))
            .into()
    }

    /// One note in the list, `depth` groups in. `group` is the key of the group it is listed in,
    /// when it can be moved there.
    fn note_row(
        &self,
        note: &NoteSummary,
        depth: usize,
        group: Option<&str>,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        let selected = self.selected.as_deref() == Some(note.id.as_str());
        let title = if note.title.is_empty() {
            "Untitled".to_owned()
        } else {
            note.title.clone()
        };
        let mut lines = column![text(title).font(serif()).size(17).width(Fill)].spacing(2);
        if !self.query.trim().is_empty()
            && let Some(line) = self
                .search_lines
                .get(&note.id)
                .filter(|line| !line.is_empty())
        {
            lines = lines.push(text(line.clone()).size(12).color(ink.muted).width(Fill));
        }
        let mut meta = note.writer.clone();
        if note.conflict {
            if !meta.is_empty() {
                meta.push_str(" · ");
            }
            meta.push_str("conflict");
        }
        if !note.tags.is_empty() {
            if !meta.is_empty() {
                meta.push_str(" · ");
            }
            for (index, tag) in note.tags.iter().take(3).enumerate() {
                if index > 0 {
                    meta.push(' ');
                }
                meta.push_str(tag);
            }
        }
        if !meta.is_empty() {
            lines = lines.push(text(meta).size(12).color(ink.muted).width(Fill));
        }
        let press = self
            .search_at
            .get(&note.id)
            .copied()
            .filter(|_| !self.query.trim().is_empty())
            .map_or_else(
                || Message::Select(note.id.clone()),
                |line| Message::OpenAt {
                    id: note.id.clone(),
                    line,
                },
            );
        let face = button(lines)
            .width(Fill)
            .padding(iced::Padding {
                top: 8.0,
                right: 10.0,
                bottom: 8.0,
                left: 10.0,
            })
            .on_press(press)
            .style(list_row(selected));
        let over = self.hover_row.as_deref() == Some(note.id.as_str());
        let movable = group.filter(|key| !key.is_empty() && has_exact_tag(&note.tags, key));
        let mut layers = stack![face];
        if over && self.list_drag.is_none() {
            let tools = self.row_tools(note, movable);
            layers = layers.push(
                container(tools)
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Center)
                    .padding([0.0, 4.0]),
            );
        }
        let row_hit = mouse_area(layers)
            .on_enter(Message::RowHover(note.id.clone(), true))
            .on_exit(Message::RowHover(note.id.clone(), false))
            .on_right_press(Message::OpenContext(context::Target::Note(note.id.clone())));
        // A level in is a step right, and a thin line down the left shows which group it is in.
        let mut line = row![].align_y(iced::Alignment::Center);
        for _ in 0..depth {
            line = line.push(space().width(14)).push(hairline_v());
        }
        let line = line.push(row_hit);
        // While a note is being moved, a bar over the row it would land beside shows the place.
        let landing = self.list_drag.as_ref().is_some_and(|drag| {
            drag.over.as_deref() == Some(note.id.as_str()) && drag.id != note.id
        });
        if landing {
            return column![drop_bar(), line].into();
        }
        line.into()
    }

    fn chat_hit_row(&self, hit: &lane::ChatHit) -> Element<'_, Message> {
        let ink = self.ink();
        let label = self
            .aliases
            .get(&hit.id)
            .filter(|name| !name.is_empty())
            .cloned()
            .unwrap_or_else(|| hit.label.clone());
        let id = hit.id.clone();
        mouse_area(
            button(
                column![
                    text(label).size(15).width(Fill),
                    text(hit.line.clone()).size(12).color(ink.muted).width(Fill),
                ]
                .spacing(2),
            )
            .width(Fill)
            .padding([8.0, 10.0])
            .on_press(Message::SelectChat(id.clone()))
            .style(list_row(false)),
        )
        .on_right_press(Message::OpenContext(context::Target::Chat(id)))
        .into()
    }

    /// The Cite button of the add row. Its menu floats under it.
    fn task_cite_button(&self) -> Element<'_, Message> {
        anchored(
            ghost_label(
                if self.task_cite.is_some() {
                    "Cited"
                } else {
                    "Cite"
                },
                Message::ToggleTaskCite,
            ),
            self.task_cite_open.then(|| self.cite_menu(true)),
            Message::ToggleTaskCite,
        )
    }

    /// The plus of the message box. It opens a small menu: add a file, or cite a note, and citing
    /// shows the notes in the same menu with a way back.
    fn add_button(&self) -> Element<'_, Message> {
        let card = self.add_menu_open.then(|| {
            if self.cite_open {
                container(
                    column![
                        ghost_label("‹ Add", Message::AddMenuBack),
                        self.cite_list(false),
                    ]
                    .spacing(4),
                )
                .padding(6)
                .width(280)
                .style(card_style)
                .into()
            } else {
                self.add_menu()
            }
        });
        anchored(
            panel_icon(
                mini_handle(Mini::Plus, self.is_dark()),
                "Add a file or cite a note",
                Message::ToggleAddMenu,
                self.add_menu_open,
            ),
            card,
            Message::ToggleAddMenu,
        )
    }

    fn add_menu(&self) -> Element<'_, Message> {
        let dark = self.is_dark();
        let item = |handle: iced_image::Handle, label: &'static str, message: Message| {
            button(
                row![
                    iced_image::Image::new(handle).width(16).height(16),
                    text(label).size(14).width(Fill),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
            )
            .width(Fill)
            .padding([7, 10])
            .on_press(message)
            .style(list_row(false))
        };
        container(
            column![
                item(
                    mini_handle(Mini::Plus, dark),
                    "Add a file",
                    Message::AddMenuFile
                ),
                item(
                    mini_handle(Mini::Quote, dark),
                    "Cite a note",
                    Message::AddMenuCite
                ),
            ]
            .spacing(2),
        )
        .padding(6)
        .width(210)
        .style(card_style)
        .into()
    }

    /// The note that will be cited by the task being added, with a way to take it off.
    fn task_cite_chip(&self) -> Option<Element<'_, Message>> {
        let (_, title) = self.task_cite.as_ref()?;
        Some(
            row![
                text(title.clone()).size(13).width(Fill),
                ghost_label("Remove", Message::ClearTaskCite),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into(),
        )
    }

    /// The views that are a page of their own and not the list of tasks.
    fn own_page(&self) -> Option<Element<'_, Message>> {
        match self.task_mode {
            TaskMode::Habits => Some(self.habits_pane()),
            TaskMode::Calendar => Some(self.calendar_pane()),
            TaskMode::List => None,
        }
    }

    fn tasks_pane(&self) -> Element<'_, Message> {
        if let Some(page) = self.own_page() {
            return page;
        }
        let ink = self.ink();
        // Up and down are not taken by this field, so they move through the tasks. Enter is.
        // An empty field checks the task those arrows are on, instead of adding a blank one.
        let submit = if self.task_draft.trim().is_empty()
            && self.new_due.due().is_none()
            && self.task_cite.is_none()
            && self.task_pick.is_some()
        {
            Message::TogglePicked
        } else {
            Message::AddTask
        };
        let field = text_input("Add a task", &self.task_draft)
            .id(iced::widget::Id::new("task-input"))
            .on_input(Message::TaskDraft)
            .on_submit(submit)
            .padding(10)
            .width(Fill)
            .style(field_style);
        // The field and its buttons share a line when there is room. When there is not, the
        // field has the line and the buttons have the one under it, so nothing is squeezed.
        let add: Element<'_, Message> = if self.pane_inner() < 560.0 {
            column![
                field,
                row![
                    self.due_button(CalFor::New, 8.0),
                    self.task_cite_button(),
                    space().width(Fill),
                    action_label("Add", Message::AddTask),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .width(Fill),
            ]
            .spacing(8)
            .width(Fill)
            .into()
        } else {
            row![
                field,
                self.due_button(CalFor::New, 10.0),
                action_label("Add", Message::AddTask),
                self.task_cite_button(),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .width(Fill)
            .into()
        };
        let searching = self.task_search || !self.task_query.trim().is_empty();
        let tools = self.task_tools(searching);
        let list = self.task_groups(&ink);
        let mut page = column![].spacing(12).width(Fill).height(Fill);
        if self.compact() {
            page = page.push(Self::detail_header(
                "‹ Tasks",
                vec![ghost_label("Details", Message::ToggleContext)],
            ));
        }
        page = page.push(add);
        page = page.push(self.quick_preview());
        if let Some(banner) = self.trip_banner() {
            page = page.push(banner);
        }
        if let Some(chip) = self.task_cite_chip() {
            page = page.push(chip);
        }
        if searching {
            page = page.push(
                text_input("Search tasks", &self.task_query)
                    .id(iced::widget::Id::new("task-search"))
                    .on_input(Message::TaskQuery)
                    .padding(10)
                    .width(Fill)
                    .style(field_style),
            );
        }
        // On a wide window the tools are in the bar over the page.
        if self.compact() {
            page = page.push(tools);
        }
        if self.confirm_clear {
            page = page.push(self.clear_confirm());
        }
        let page = page.push(vscroll(list).height(Fill).width(Fill));
        if self.tasks_note_open {
            return stack![
                page,
                container(self.tasks_note_card())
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

    /// The tasks not done that belong in the view and match what is searched for.
    fn open_tasks(&self) -> Vec<&TaskRow> {
        let view = &self.task_view;
        self.tasks
            .iter()
            .filter(|task| !task.done && self.task_hit(task) && self.in_view(task, view))
            .collect()
    }

    /// The tasks done that the view lists. Today lists what was checked off today.
    fn done_tasks(&self) -> Vec<&TaskRow> {
        let view = &self.task_view;
        let today = self.clock.today.to_string();
        self.tasks
            .iter()
            .filter(|task| {
                if !task.done || !self.task_hit(task) {
                    return false;
                }
                match view {
                    TaskView::Today => {
                        !self.hide_done && self.done_on.get(&done_key(task)) == Some(&today)
                    }
                    TaskView::Open
                    | TaskView::Group(_)
                    | TaskView::NoteGroup(_)
                    | TaskView::Note(_) => self.in_view(task, view) && !self.hide_done,
                    TaskView::Done => self.in_view(task, view),
                    _ => false,
                }
            })
            .collect()
    }

    /// Whether any task above this one, through its parents, is one of `set`.
    fn has_ancestor_in(&self, task: &TaskRow, set: &HashSet<(&str, usize)>) -> bool {
        let index: HashMap<(&str, usize), &TaskRow> = self
            .tasks
            .iter()
            .map(|held| ((held.note_id.as_str(), held.line), held))
            .collect();
        let mut at = task.parent;
        for _ in 0..64 {
            let Some(line) = at else {
                return false;
            };
            if set.contains(&(task.note_id.as_str(), line)) {
                return true;
            }
            at = index
                .get(&(task.note_id.as_str(), line))
                .and_then(|above| above.parent);
        }
        false
    }

    /// The tasks in the order they are shown, each with how far in it is drawn. A task that has
    /// subtasks is followed by them, as they are in its note, whether or not they would be in
    /// the view on their own. A subtask whose parent is also listed is shown only there.
    fn nested<'a>(&'a self, listed: &[&'a TaskRow]) -> Vec<(&'a TaskRow, usize)> {
        let shown: HashSet<(&str, usize)> = listed
            .iter()
            .map(|task| (task.note_id.as_str(), task.line))
            .collect();
        let mut out = Vec::new();
        for task in listed {
            if self.has_ancestor_in(task, &shown) {
                continue;
            }
            out.push((*task, 0));
            let mut below: Vec<&TaskRow> = self
                .tasks
                .iter()
                .filter(|held| {
                    held.note_id == task.note_id
                        && held.line > task.line
                        && held.depth > task.depth
                        && (!self.hide_done || !held.done)
                        && self.has_ancestor_in(
                            held,
                            &HashSet::from([(task.note_id.as_str(), task.line)]),
                        )
                })
                .collect();
            below.sort_by_key(|held| held.line);
            for held in below {
                out.push((held, held.depth.saturating_sub(task.depth)));
            }
        }
        out
    }

    fn task_stack<'a>(
        &'a self,
        rows: &[(&'a TaskRow, usize)],
    ) -> iced::widget::Column<'a, Message> {
        let mut stack = column![].spacing(6).width(Fill);
        for (task, depth) in rows {
            stack = stack.push(self.task_row(task, *depth));
        }
        stack
    }

    /// The Today page: what is late, then what is due today, what was checked off today, and a
    /// word when there is nothing left.
    fn today_list<'a>(
        &'a self,
        ink: &Ink,
        open: &[&'a TaskRow],
        done: &[&'a TaskRow],
    ) -> Element<'a, Message> {
        let mut list = column![].spacing(6).width(Fill);
        let (late, now): (Vec<&TaskRow>, Vec<&TaskRow>) = open.iter().partition(|task| {
            task.due.is_some_and(|due| {
                due.state(self.clock.today, self.clock.minutes) == due::State::Late
            })
        });
        // On a wide window the bar over the page says which view this is. A narrow one has no bar.
        if self.compact() {
            list = list.push(text("Today").font(serif()).size(32));
        }
        let habits_left = self.habits_left();
        let mut said: Vec<String> = Vec::new();
        if !open.is_empty() {
            said.push(format!("{} to do", open.len()));
        }
        if !late.is_empty() {
            said.push(format!("{} overdue", late.len()));
        }
        if habits_left > 0 {
            said.push(format!(
                "{habits_left} {} left",
                if habits_left == 1 { "habit" } else { "habits" }
            ));
        }
        let summary = if said.is_empty() {
            "Nothing left to do today.".to_owned()
        } else {
            said.join(" · ")
        };
        list = list.push(text(summary).size(14).color(ink.muted));
        if let Some(habits) = self.today_habits() {
            list = list.push(habits);
        }
        if open.is_empty() {
            let tomorrow = self.clock.today.plus_days(1).map_or(0, |day| {
                self.tasks
                    .iter()
                    .filter(|task| !task.done && task.due.is_some_and(|due| due.date == day))
                    .count()
            });
            if tomorrow > 0 {
                list = list.push(ghost_label_owned(
                    format!(
                        "Tomorrow has {tomorrow} {}. Look ahead",
                        if tomorrow == 1 { "task" } else { "tasks" }
                    ),
                    Message::ShowTaskView(TaskView::Upcoming),
                ));
            }
        }
        if !late.is_empty() {
            list = list.push(text("Overdue").size(13).color(OVERDUE));
            list = list.push(self.task_stack(&self.nested(&late)));
        }
        if !now.is_empty() {
            if !late.is_empty() {
                list = list.push(text("Due today").size(13).color(ink.muted));
            }
            list = list.push(self.task_stack(&self.nested(&now)));
        }
        if !done.is_empty() {
            list = list.push(text("Done today").size(13).color(ink.muted));
            let rows: Vec<(&TaskRow, usize)> = done.iter().map(|task| (*task, 0)).collect();
            list = list.push(self.task_stack(&rows));
        }
        list.into()
    }

    fn task_groups(&self, ink: &Ink) -> Element<'_, Message> {
        let mut list = column![].spacing(6).width(Fill);
        let view = &self.task_view;
        let open = self.open_tasks();
        // A done task that is under an open one is shown there, and not listed again.
        let shown: HashSet<(&str, usize)> = open
            .iter()
            .map(|task| (task.note_id.as_str(), task.line))
            .collect();
        let done: Vec<&TaskRow> = self
            .done_tasks()
            .into_iter()
            .filter(|task| *view == TaskView::Done || !self.has_ancestor_in(task, &shown))
            .collect();
        if *view == TaskView::Today && (!self.tasks.is_empty() || !self.habits.is_empty()) {
            return self.today_list(ink, &open, &done);
        }
        let heading = self.task_view_name();
        if self.tasks.is_empty() {
            list = list.push(text("Nothing to do yet.").font(serif()).size(32));
            list = list.push(
                text("Type one above, like call the vet tomorrow 3pm. Or write - [ ] in any note.")
                    .size(14)
                    .color(ink.muted),
            );
        } else if *view == TaskView::Done {
            if self.compact() {
                list = list.push(text("Done").font(serif()).size(32));
            }
            if done.is_empty() {
                list = list.push(
                    text("Nothing done.")
                        .font(serif())
                        .size(22)
                        .color(ink.muted),
                );
            } else {
                list = list.push(self.done_days(&done));
            }
        } else if open.is_empty() && done.is_empty() {
            let empty = if self.task_query.trim().is_empty() {
                self.empty_tasks()
            } else {
                "No tasks match.".to_owned()
            };
            list = list.push(text(empty).font(serif()).size(32));
        } else if open.is_empty() {
            list = list.push(text(self.empty_tasks()).font(serif()).size(32));
        } else {
            if self.compact() {
                list = list.push(text(heading).font(serif()).size(32));
            }
            if let Some(held) = self.held_line(&open) {
                list = list.push(text(held).size(14).color(ink.muted));
            }
            list = list.push(self.task_stack(&self.nested(&open)));
        }
        if !done.is_empty() && *view != TaskView::Done {
            list = list.push(text("Done").font(serif()).size(22));
            let rows: Vec<(&TaskRow, usize)> = done.iter().map(|task| (*task, 0)).collect();
            list = list.push(self.task_stack(&rows));
        }
        list.into()
    }

    fn empty_tasks(&self) -> String {
        match &self.task_view {
            TaskView::Overdue => "Nothing overdue.".to_owned(),
            TaskView::Today => "Nothing due today.".to_owned(),
            TaskView::Upcoming => "Nothing coming up.".to_owned(),
            TaskView::NoDate => "Nothing without a date.".to_owned(),
            TaskView::Done => "Nothing done.".to_owned(),
            TaskView::Open => "Nothing to do.".to_owned(),
            TaskView::Group(name) | TaskView::NoteGroup(name) => format!("Nothing in {name}."),
            TaskView::Note(_) => "Nothing in this note.".to_owned(),
        }
    }

    /// The repeating task, if it left this list. The row that stayed says when it comes back.
    fn held_line(&self, open: &[&TaskRow]) -> Option<String> {
        let (id, label, next) = self.held_repeat.as_ref()?;
        let still = open.iter().any(|task| &task.note_id == id);
        if still {
            None
        } else {
            Some(format!("{label} · next {next}"))
        }
    }

    fn done_days(&self, done: &[&TaskRow]) -> Element<'_, Message> {
        let ink = self.ink();
        let mut days: BTreeMap<String, Vec<&TaskRow>> = BTreeMap::new();
        for task in done {
            let key = self
                .done_on
                .get(&done_key(task))
                .cloned()
                .unwrap_or_else(|| "earlier".to_owned());
            days.entry(key).or_default().push(*task);
        }
        let mut body = column![].spacing(12).width(Fill);
        let mut keys: Vec<String> = days.keys().cloned().collect();
        keys.sort_by(|left, right| right.cmp(left));
        if let Some(index) = keys.iter().position(|key| key == "earlier") {
            let earlier = keys.remove(index);
            keys.push(earlier);
        }
        for key in keys {
            let Some(rows) = days.get(&key) else { continue };
            let label = if key == "earlier" {
                "Earlier".to_owned()
            } else if key == self.clock.today.to_string() {
                "Today".to_owned()
            } else {
                key
            };
            body = body.push(text(label).size(14).color(ink.muted));
            for task in rows {
                body = body.push(self.task_row(task, 0));
            }
        }
        body.into()
    }

    /// Read the clock and the zone again, and keep what it says. Called when the Tasks tab
    /// opens, when the window comes back, every so often while the tab is up, and before
    /// anything that writes a day. Returns whether the day, the minute, or the zone changed.
    fn refresh_clock(&mut self) -> bool {
        if self.pinned_clock.is_some() {
            return false;
        }
        // The zone file is read each time, which is cheap, and parsed only when it is not the
        // one already held, so a zone changed by moving or by the system is seen at once.
        if let Some(found) = ambient_cli::host().time_zone() {
            if !self.zone.is_from(&found.tzif) {
                self.zone = zone::Zone::parse(&found.tzif).unwrap_or_else(zone::Zone::utc);
            }
            self.zone_name = found.name;
        } else {
            self.zone = zone::Zone::utc();
            self.zone_name = None;
        }
        let now = clock::Clock::read(&self.zone, self.zone_name.as_deref(), clock::now_ms());
        let changed = now != self.clock;
        self.clock = now;
        self.check_trip();
        changed
    }

    /// Something that tells one zone from another for as long as the zone stays the same: its name,
    /// or its short name and offset when it has none.
    fn zone_key(&self) -> String {
        self.zone_name
            .clone()
            .unwrap_or_else(|| format!("{} {}", self.clock.zone, self.clock.offset))
    }

    /// Notice a computer that is somewhere other than home. The first named zone this folder is
    /// opened in is taken as home, quietly. After that a different one is a trip, and is said, once
    /// for each zone, and times on tasks are left as they are: they follow the clock on the wall.
    fn check_trip(&mut self) {
        if self.notebook.is_none() {
            return;
        }
        if self.home_zone.is_empty() {
            if let Some(name) = self.zone_name.clone() {
                self.home_zone = name;
                self.persist_profile();
            }
            self.trip = None;
            return;
        }
        if self.zone_name.as_deref() == Some(self.home_zone.as_str()) {
            self.trip = None;
            return;
        }
        let home = ambient_cli::host()
            .zone_named(&self.home_zone)
            .and_then(|bytes| zone::Zone::parse(&bytes));
        self.trip = clock::away_from_home(
            self.zone_name.as_deref(),
            &self.zone,
            &self.home_zone,
            home.as_ref(),
            clock::now_ms(),
        );
    }

    fn draft(&self, whose: CalFor) -> &DueDraft {
        match whose {
            CalFor::New => &self.new_due,
            CalFor::Edit => &self.edit_due,
        }
    }

    fn draft_mut(&mut self, whose: CalFor) -> &mut DueDraft {
        match whose {
            CalFor::New => &mut self.new_due,
            CalFor::Edit => &mut self.edit_due,
        }
    }

    /// Whether a task belongs in the view. A done task is only in `Done`, `Group`, and `Note`
    /// and the plain list, so a date view is about what is still to do.
    fn in_view(&self, task: &TaskRow, view: &TaskView) -> bool {
        let state = task
            .due
            .map(|due| due.state(self.clock.today, self.clock.minutes));
        match view {
            TaskView::Open => true,
            TaskView::Done => task.done,
            TaskView::Today => {
                !task.done && matches!(state, Some(due::State::Today | due::State::Late))
            }
            TaskView::Overdue => !task.done && state == Some(due::State::Late),
            TaskView::Upcoming => !task.done && state == Some(due::State::Later),
            TaskView::NoDate => !task.done && state.is_none(),
            TaskView::Group(key) => in_group(&markdown::task_tags(&task.text), key),
            TaskView::NoteGroup(key) => self
                .catalog
                .iter()
                .find(|note| note.id == task.note_id)
                .is_some_and(|note| in_group(&note.tags, key)),
            TaskView::Note(id) => task.note_id == *id,
        }
    }

    /// Search, hide done, clear done, and the Tasks note, in a row over the list.
    fn task_tools(&self, searching: bool) -> Element<'_, Message> {
        let mut tools = row![
            mini_button(
                mini_handle(Mini::Search, self.is_dark()),
                if searching { "Close search" } else { "Search" },
                Message::ToggleTaskSearch,
            ),
            ghost_label(
                if self.hide_done {
                    "Show done"
                } else {
                    "Hide done"
                },
                Message::ToggleDone,
            ),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);
        if self.tasks.iter().any(|task| task.done) {
            tools = tools.push(ghost_label("Clear done", Message::AskClearDone));
        }
        if self.catalog.iter().any(is_tasks_note) {
            tools = tools.push(ghost_label("The Tasks note", Message::ToggleTasksNote));
        }
        // Wraps onto a second line on a narrow window instead of running off the edge.
        tools.wrap().vertical_spacing(4).into()
    }

    /// The button that opens the calendar. It says which moment is picked, or asks for one.
    fn due_button(&self, whose: CalFor, pad: f32) -> Element<'_, Message> {
        let label = self.draft(whose).due().map_or_else(
            || "Due date".to_owned(),
            |found| format!("Due {}", self.due_words(&found, true)),
        );
        let face = button(text(label).size(14))
            .padding([pad, 12.0])
            .on_press(Message::OpenCalendar(whose))
            .style(ghost_style);
        // Under the button on a wide window. On a narrow one the calendar is a centered sheet,
        // drawn over the whole window by `modal`, so it is not given here.
        anchored(
            face,
            (self.cal == Some(whose) && !self.compact()).then(|| self.calendar_card(whose)),
            Message::CloseCalendar,
        )
    }

    /// A due moment for a person: `Today 14:30`, `Fri, Nov 27 · Every week`. With `short`, the day
    /// is `Nov 27` and not `Fri, Nov 27`, and a day within the week is its name.
    fn due_words(&self, found: &due::Due, short: bool) -> String {
        let today = self.clock.today;
        let mut words = if short {
            found.date.short(today)
        } else {
            found.date.relative(today)
        };
        if short && (0..=5).contains(&(found.date.serial() - today.serial())) {
            words = found.date.relative(today);
        }
        if let Some(time) = found.time {
            words.push(' ');
            words.push_str(&clock::clock_text(time.hour, time.minute));
        }
        if let Some(repeat) = found.repeat {
            words.push_str(" · ");
            words.push_str(&repeat.label());
        }
        words
    }

    /// A month to pick a day from, with a time and a repeat under it. The only way a due moment
    /// gets written, so it is always in the one form and always a day that exists. It is as wide
    /// as the room allows, up to a limit, and every row spreads across all of it.
    fn calendar_card(&self, whose: CalFor) -> Element<'_, Message> {
        let ink = self.ink();
        let today = self.clock.today;
        let draft = self.draft(whose);
        let chosen = dates::Date::parse(&draft.date);
        let (year, month) = self.cal_month;
        let name = dates::MONTHS
            .get(usize::try_from(month.saturating_sub(1)).unwrap_or(0))
            .copied()
            .unwrap_or("");
        let step = |glyph: &'static str, delta: i32| {
            button(
                container(text(glyph).size(18))
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(40)
            .padding([2, 0])
            .on_press(Message::CalMonth(delta))
            .style(ghost_style)
        };
        let quick = |label: &'static str, days: i64| {
            button(text(label).size(13))
                .padding([5, 10])
                .on_press(Message::PickQuick(days))
                .style(ghost_style)
        };
        let letters = if self.week_monday {
            ["M", "T", "W", "T", "F", "S", "S"]
        } else {
            ["S", "M", "T", "W", "T", "F", "S"]
        };
        let mut card = column![
            row![
                quick("Today", 0),
                quick("Tomorrow", 1),
                quick("Next week", 7),
                space().width(Fill),
                button(text("No date").size(13))
                    .padding([5, 10])
                    .on_press(Message::ClearDue)
                    .style(ghost_style),
            ]
            .spacing(2)
            .align_y(iced::Alignment::Center),
            hairline(),
            row![
                step("‹", -1),
                container(text(format!("{name} {year}")).font(serif()).size(18))
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                step("›", 1),
            ]
            .align_y(iced::Alignment::Center),
            row(letters.map(|letter| {
                container(text(letter).size(12).color(ink.muted))
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .into()
            }))
            .spacing(2),
        ]
        .spacing(8)
        .width(Fill);
        for week in dates::month_grid(year, month, self.week_monday) {
            card = card.push(Self::calendar_week(&week, chosen, today));
        }
        card = card
            .push(hairline())
            .push(self.calendar_time_row(draft))
            .push(self.calendar_repeat_rows(draft))
            .push(hairline())
            .push(
                row![
                    text(format!(
                        "Now {} · {}",
                        self.clock.time_label(),
                        self.clock.offset_label()
                    ))
                    .size(12)
                    .color(ink.muted),
                    space().width(Fill),
                    button(text("Done").size(13))
                        .padding([5, 12])
                        .on_press(Message::CloseCalendar)
                        .style(ghost_style),
                ]
                .align_y(iced::Alignment::Center),
            );
        container(card)
            .width(Fill)
            .max_width(400)
            .padding(18)
            .style(card_style)
            .into()
    }

    /// Hours and minutes to step, or a few usual times when there is none. On a twelve hour clock
    /// the hour is read 1 to 12 with AM or PM beside it, and what is kept is still `HH:MM`.
    fn calendar_time_row(&self, draft: &DueDraft) -> Element<'_, Message> {
        let ink = self.ink();
        let small = |label: String, message: Message| {
            button(text(label).size(13))
                .padding([5, 10])
                .on_press(message)
                .style(ghost_style)
        };
        let head = text("TIME").size(11).color(ink.muted).width(52);
        let Some(time) = due::Time::parse(&draft.time) else {
            let chip = |hour: u32| {
                small(
                    clock::clock_text(hour, 0),
                    Message::SetTime(format!("{hour:02}:00")),
                )
            };
            return row![
                head,
                chip(9),
                chip(12),
                chip(17),
                space().width(Fill),
                text("no time").size(12).color(ink.muted),
            ]
            .spacing(2)
            .align_y(iced::Alignment::Center)
            .into();
        };
        let shown_hour = if self.hour12 {
            (time.hour + 11) % 12 + 1
        } else {
            time.hour
        };
        let hour_text = if self.hour12 {
            shown_hour.to_string()
        } else {
            format!("{shown_hour:02}")
        };
        let mut line = row![
            head,
            small(
                "‹".to_owned(),
                Message::StepTime {
                    hours: -1,
                    minutes: 0
                }
            ),
            text(hour_text).size(15),
            small(
                "›".to_owned(),
                Message::StepTime {
                    hours: 1,
                    minutes: 0
                }
            ),
            text(":").size(15),
            small(
                "‹".to_owned(),
                Message::StepTime {
                    hours: 0,
                    minutes: -5
                }
            ),
            text(format!("{:02}", time.minute)).size(15),
            small(
                "›".to_owned(),
                Message::StepTime {
                    hours: 0,
                    minutes: 5
                }
            ),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        if self.hour12 {
            line = line.push(
                button(text(if time.hour < 12 { "AM" } else { "PM" }).size(13))
                    .padding([5, 10])
                    .on_press(Message::StepTime {
                        hours: 12,
                        minutes: 0,
                    })
                    .style(list_row(true)),
            );
        }
        line.push(space().width(Fill))
            .push(small("No time".to_owned(), Message::SetTime(String::new())))
            .into()
    }

    /// How often it comes round: never, or a unit, and how many of the unit.
    fn calendar_repeat_rows(&self, draft: &DueDraft) -> Element<'_, Message> {
        let ink = self.ink();
        let mut choices = row![text("REPEAT").size(11).color(ink.muted).width(52)]
            .spacing(2)
            .align_y(iced::Alignment::Center);
        let units = [
            ("Never", None),
            ("Daily", Some(due::Unit::Day)),
            ("Weekdays", Some(due::Unit::Weekday)),
            ("Weekly", Some(due::Unit::Week)),
            ("Monthly", Some(due::Unit::Month)),
            ("Yearly", Some(due::Unit::Year)),
        ];
        for (label, unit) in units {
            let chosen = draft.repeat.map(|repeat| repeat.unit) == unit;
            // Changing the unit keeps how many, except weekdays, which is only ever every one.
            let every = draft.repeat.map_or(1, |repeat| repeat.every);
            let make = unit.map(|unit| due::Repeat {
                every: if unit == due::Unit::Weekday { 1 } else { every },
                unit,
            });
            choices = choices.push(
                button(
                    container(text(label).size(12))
                        .width(Fill)
                        .align_x(iced::alignment::Horizontal::Center),
                )
                .width(Fill)
                .padding([5, 2])
                .on_press(Message::SetRepeat(make))
                .style(list_row(chosen)),
            );
        }
        let mut rows = column![choices].spacing(6);
        if let Some(repeat) = draft
            .repeat
            .filter(|repeat| repeat.unit != due::Unit::Weekday)
        {
            let plural = match repeat.unit {
                due::Unit::Week => "weeks",
                due::Unit::Month => "months",
                due::Unit::Year => "years",
                _ => "days",
            };
            let small = |label: &'static str, delta: i32| {
                button(text(label).size(13))
                    .padding([5, 10])
                    .on_press(Message::RepeatEvery(delta))
                    .style(ghost_style)
            };
            rows = rows.push(
                row![
                    space().width(52),
                    text("every").size(13).color(ink.muted),
                    small("‹", -1),
                    text(repeat.every.to_string()).size(15),
                    small("›", 1),
                    text(if repeat.every == 1 {
                        plural.trim_end_matches('s')
                    } else {
                        plural
                    })
                    .size(13)
                    .color(ink.muted),
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            );
        }
        rows.into()
    }

    /// One row of the calendar: seven days sharing the width, the picked one filled and today
    /// outlined.
    fn calendar_week(
        week: &[Option<dates::Date>; 7],
        chosen: Option<dates::Date>,
        today: dates::Date,
    ) -> Element<'static, Message> {
        let cells = week.map(|cell| -> Element<'static, Message> {
            let Some(day) = cell else {
                return space().width(Fill).height(36).into();
            };
            let picked = chosen == Some(day);
            let now = day == today;
            button(
                container(text(day.day.to_string()).size(14))
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center),
            )
            .width(Fill)
            .height(36)
            .padding(0)
            .on_press(Message::PickDay(day.to_string()))
            .style(move |theme: &Theme, status| {
                let palette = ink_of(theme);
                let mut style = list_row(picked)(theme, status);
                if now && !picked {
                    style.border = iced::Border {
                        radius: 8.0.into(),
                        width: 1.0,
                        color: palette.accent,
                    };
                }
                style
            })
            .into()
        });
        row(cells).spacing(2).into()
    }

    /// What the list on the right is called, from the view chosen on the left.
    fn task_view_name(&self) -> String {
        match &self.task_view {
            TaskView::Open => "Open".to_owned(),
            TaskView::Today => "Today".to_owned(),
            TaskView::Overdue => "Overdue".to_owned(),
            TaskView::Upcoming => "Upcoming".to_owned(),
            TaskView::NoDate => "No date".to_owned(),
            TaskView::Done => "Done".to_owned(),
            TaskView::Group(key) => self
                .tasks
                .iter()
                .flat_map(|task| markdown::task_tags(&task.text))
                .find(|tag| group_key(&tag_path(tag)) == *key)
                .and_then(|tag| tag_path(&tag).last().map(|last| (*last).to_owned()))
                .unwrap_or_else(|| key.clone()),
            TaskView::NoteGroup(key) => self
                .catalog
                .iter()
                .flat_map(|note| note.tags.iter())
                .find(|tag| group_key(&tag_path(tag)) == *key)
                .and_then(|tag| tag_path(tag).last().map(|last| (*last).to_owned()))
                .unwrap_or_else(|| key.clone()),
            TaskView::Note(id) => self.catalog.iter().find(|note| note.id == *id).map_or_else(
                || "that note".to_owned(),
                |note| {
                    if note.title.is_empty() {
                        "Untitled".to_owned()
                    } else {
                        note.title.clone()
                    }
                },
            ),
        }
    }

    fn task_hit(&self, task: &TaskRow) -> bool {
        let query = self.task_query.trim();
        if query.is_empty() {
            return true;
        }
        let query = query.to_lowercase();
        task.text.to_lowercase().contains(&query) || task.note_title.to_lowercase().contains(&query)
    }

    /// The line under a task that says when it is due, and whether that has passed. A late one is
    /// in the one color the window has for that, and says so in words too.
    fn due_line(&self, found: &due::Due, done: bool) -> Element<'_, Message> {
        let ink = self.ink();
        let late = !done && found.state(self.clock.today, self.clock.minutes) == due::State::Late;
        let words = self.due_words(found, false);
        if late {
            text(format!("Overdue · {words}"))
                .size(12)
                .color(OVERDUE)
                .into()
        } else {
            text(format!("Due {words}"))
                .size(12)
                .color(ink.muted)
                .into()
        }
    }

    fn task_row(&self, task: &TaskRow, depth: usize) -> Element<'_, Message> {
        let ink = self.ink();
        let editing = self
            .task_rename
            .as_ref()
            .is_some_and(|(note, row)| note == &task.note_id && *row == task.line);
        let key = format!("{}:{}", task.note_id, task.line);
        let over = self.hover_row.as_deref() == Some(key.as_str());
        let picked = self.task_pick.as_ref() == Some(&(task.note_id.clone(), task.line));
        let (id, line) = (task.note_id.clone(), task.line);
        let main = if editing {
            self.task_editor()
        } else {
            self.task_face(task, depth, picked)
        };
        let line_row = row![
            checkbox(task.done).on_toggle(move |done| Message::SetTask {
                id: id.clone(),
                line,
                done,
            }),
            main,
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .width(Fill);
        // The tools float at the right end of the row under the pointer. A narrow window has no
        // pointer, so there they sit under the task.
        let tools =
            (editing || over || picked || self.compact()).then(|| self.task_actions(task, editing));
        let mut block = column![].spacing(4).width(Fill);
        if self.compact() || editing {
            block = block.push(line_row);
            if let Some(tools) = tools {
                block = block.push(tools);
            }
        } else if let Some(tools) = tools {
            block = block.push(stack![
                line_row,
                container(container(tools).padding(2).style(tool_tray))
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Center),
            ]);
        } else {
            block = block.push(line_row);
        }
        for (target, title) in markdown::task_cites(&task.text) {
            let target = target.clone();
            block = block.push(
                container(
                    button(text(title).size(13).color(ink.accent))
                        .padding([2, 0])
                        .on_press(Message::OpenCited(target))
                        .style(quiet_style),
                )
                .padding(iced::Padding {
                    left: 32.0,
                    ..iced::Padding::ZERO
                }),
            );
        }
        if self.snooze_open == Some((task.note_id.clone(), task.line)) {
            block = block.push(Self::snooze_strip(task));
        }
        if self.subtask_for == Some((task.note_id.clone(), task.line)) {
            block = block.push(self.subtask_field());
        }
        // Each task has room around it and a thin line under it, and a soft wash under the
        // pointer, so a long list reads as rows and not as a run of text. A subtask is one step in.
        let indented = row![
            space().width(depth_room(depth)),
            task_frame(block.into(), over || picked)
        ];
        column![
            mouse_area(indented)
                .on_enter(Message::RowHover(key.clone(), true))
                .on_exit(Message::RowHover(key, false))
                .on_right_press(Message::OpenContext(context::Target::Task {
                    id: task.note_id.clone(),
                    line: task.line,
                })),
            hairline(),
        ]
        .width(Fill)
        .into()
    }

    /// The task's words, with its priority, when it is due, and where it is from.
    fn task_face(&self, task: &TaskRow, depth: usize, picked: bool) -> Element<'_, Message> {
        let ink = self.ink();
        let title = if task.note_title.is_empty() {
            "Untitled".to_owned()
        } else {
            task.note_title.clone()
        };
        let words = if task.done {
            ink.muted
        } else if picked {
            ink.accent
        } else {
            ink.text
        };
        let words_text = markdown::task_words(&task.text);
        let label = if words_text.is_empty() {
            "Empty task".to_owned()
        } else {
            words_text
        };
        let mut head = row![].spacing(6).align_y(iced::Alignment::Center);
        if let Some(priority) = task.priority.filter(|_| !task.done) {
            head = head.push(
                text(priority.token())
                    .size(12)
                    .color(priority_color(priority)),
            );
        }
        head = head.push(text(label).size(16).color(words));
        let mut lines = column![head].spacing(2).width(Fill);
        if let Some(found) = task.due {
            lines = lines.push(self.due_line(&found, task.done));
        }
        // A task in the list says which note it is from. One of a task's own subtasks does not.
        let mut meta = if depth == 0 { title } else { String::new() };
        if task.kids.1 > 0 {
            if !meta.is_empty() {
                meta.push_str(" · ");
            }
            meta.push_str(&task.kids.0.to_string());
            meta.push('/');
            meta.push_str(&task.kids.1.to_string());
            meta.push_str(" subtasks");
        }
        if !meta.is_empty() {
            lines = lines.push(text(meta).size(12).color(ink.muted));
        }
        button(lines)
            .width(Fill)
            .padding([2, 0])
            .on_press(Message::PickTaskRow {
                id: task.note_id.clone(),
                line: task.line,
            })
            .style(quiet_style)
            .into()
    }

    /// The field a task is renamed in, and its day.
    fn task_editor(&self) -> Element<'_, Message> {
        row![
            text_input("Task", &self.task_rename_text)
                .on_input(Message::TaskLabel)
                .on_submit(Message::CommitTaskRename)
                .padding(8)
                .width(Fill)
                .style(field_style),
            self.due_button(CalFor::Edit, 8.0),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// Put a task off: a few hours, a day, a week, or a day picked on the calendar.
    fn snooze_strip(task: &TaskRow) -> Element<'static, Message> {
        let (id, line) = (task.note_id.clone(), task.line);
        let to = |label: &'static str, to: SnoozeTo| {
            ghost_label(
                label,
                Message::Snooze {
                    id: id.clone(),
                    line,
                    to,
                },
            )
        };
        container(
            row![
                to("Later today", SnoozeTo::Later),
                to("Tomorrow", SnoozeTo::Tomorrow),
                to("Next week", SnoozeTo::NextWeek),
                ghost_label(
                    "Pick a day",
                    Message::BeginTaskEdit {
                        id: task.note_id.clone(),
                        line,
                    },
                ),
            ]
            .spacing(2)
            .wrap()
            .vertical_spacing(2),
        )
        .padding(iced::Padding {
            left: 32.0,
            ..iced::Padding::ZERO
        })
        .into()
    }

    /// The field a subtask is typed in, under its task.
    fn subtask_field(&self) -> Element<'_, Message> {
        container(
            row![
                text_input(
                    "Add a subtask. A day or !1 in the words counts",
                    &self.subtask_text
                )
                .id(iced::widget::Id::new("subtask-input"))
                .on_input(Message::SubtaskText)
                .on_submit(Message::SubtaskAdd)
                .padding(8)
                .size(14)
                .width(Fill)
                .style(field_style),
                action_label("Add", Message::SubtaskAdd),
                ghost_label("Done", Message::SubtaskCancel),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center),
        )
        .padding(iced::Padding {
            left: 32.0,
            ..iced::Padding::ZERO
        })
        .into()
    }

    fn task_actions(&self, task: &TaskRow, editing: bool) -> Element<'_, Message> {
        let line = task.line;
        let dark = self.is_dark();
        if editing {
            return row![ghost_label("Cancel", Message::CancelTaskEdit)]
                .spacing(8)
                .into();
        }
        // What can be done with a task is in its menu: right-press it, or press this.
        row![mini_button(
            mini_handle(Mini::More, dark),
            "More: priority, snooze, subtask, move, remove",
            Message::OpenContext(context::Target::Task {
                id: task.note_id.clone(),
                line,
            }),
        )]
        .into()
    }

    fn rebuild_tasks(&mut self) {
        let selected = self.selected.clone();
        let unsaved = self.unsaved.clone();
        let mut rows = Vec::new();
        if let Some(book) = self.notebook.as_ref() {
            let _ = book.visit_held(|id, title, body, conflict| {
                if selected.as_deref() == Some(id) {
                    return;
                }
                if let Some((_, draft_title, draft_body)) = unsaved
                    .iter()
                    .find(|(key, _, _)| key.as_deref() == Some(id))
                {
                    push_tasks(&mut rows, id, draft_title, draft_body);
                    return;
                }
                if !conflict {
                    push_tasks(&mut rows, id, title, body);
                }
            });
        }
        if let Some(id) = &selected
            && self.conflicts.is_empty()
        {
            push_tasks(&mut rows, id, &self.title_text, &self.body.text());
        }
        rows.sort_by(|left, right| {
            left.done
                .cmp(&right.done)
                .then_with(|| match (left.due, right.due) {
                    (Some(earlier), Some(later)) => earlier.key().cmp(&later.key()),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                })
                .then_with(|| left.note_title.cmp(&right.note_title))
                .then_with(|| left.line.cmp(&right.line))
        });
        self.tasks = rows;
        self.rebuild_habits();
    }

    /// The note the habits are written in, if there is one.
    fn habits_note_id(&self) -> Option<String> {
        self.catalog
            .iter()
            .find(|note| note.title == HABITS_NOTE && !note.conflict)
            .map(|note| note.id.clone())
    }

    /// Read the habits again from their note, as it is now, edits not yet saved included.
    fn rebuild_habits(&mut self) {
        let body = self
            .habits_note_id()
            .and_then(|id| self.task_source(&id))
            .map(|(body, _, _)| body)
            .unwrap_or_default();
        let (prose, _) = ambient_cli::split_note_tags(&body);
        self.habits = habits::parse_note(&prose);
    }

    /// One more time for a habit on a day, or done, or cleared, and kept on this computer.
    fn check_habit(&mut self, key: &str, day: &str) {
        let Some(habit) = self.habits.iter().find(|habit| habit.key() == key) else {
            return;
        };
        let Some(date) = dates::Date::parse(day) else {
            return;
        };
        let counts = self.habit_log.entry(key.to_owned()).or_default();
        let next = habits::next_count(habit, habits::count_on(counts, date));
        if next == 0 {
            counts.remove(day);
        } else {
            counts.insert(day.to_owned(), next);
        }
        // A habit with nothing checked has no entry, so the log holds only what was done.
        self.habit_log.retain(|_, counts| !counts.is_empty());
        if let Err(err) = profile::store_habit_log(&self.dir, &self.habit_log) {
            self.say(&err);
        }
    }

    /// Write the habit typed in the field as a line of the Habits note, which is made if it is not
    /// there yet.
    fn add_habit(&mut self) -> Task<Message> {
        let typed = self.habit_draft.trim().to_owned();
        if typed.is_empty() {
            self.say("Write the habit first.");
            return Task::none();
        }
        let read = habits::parse_typed(&typed);
        let habit = habits::Habit {
            name: read.name,
            schedule: read.schedule,
            target: read.target,
            at: read.at,
            id: self.fresh_habit_id(),
            line: 0,
        };
        if self
            .habits
            .iter()
            .any(|have| habits::key_of(&have.name) == habits::key_of(&habit.name))
        {
            self.say("That habit is already there.");
            return Task::none();
        }
        let line = habit.write();
        self.habit_draft.clear();
        let Some(id) = self.habits_note_id() else {
            return self.apply_note(None, HABITS_NOTE.to_owned(), format!("{line}\n"));
        };
        let Some((body, conflict, title)) = self.task_source(&id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(&id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let mut next = body;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&line);
        next.push('\n');
        self.write_note(&id, &title, &next)
    }

    /// Take a habit's line out of its note, and erase its check-ins from this computer.
    fn remove_habit(&mut self, key: &str) -> Task<Message> {
        self.habit_confirm = None;
        let Some((line, name_key)) = self
            .habits
            .iter()
            .find(|habit| habit.key() == key)
            .map(|habit| (habit.line, habits::key_of(&habit.name)))
        else {
            return Task::none();
        };
        let Some(id) = self.habits_note_id() else {
            return Task::none();
        };
        let Some((body, conflict, title)) = self.task_source(&id) else {
            return Task::none();
        };
        if conflict {
            self.show_note(&id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let mut lines: Vec<&str> = body.split('\n').collect();
        if line >= lines.len() {
            return Task::none();
        }
        lines.remove(line);
        if self.habit_open.as_deref() == Some(key) {
            self.habit_open = None;
        }
        let erased = self.habit_log.remove(key).map_or(0, |counts| counts.len())
            + self
                .habit_log
                .remove(&name_key)
                .map_or(0, |counts| counts.len());
        self.keep_habit_log();
        self.say(&format!(
            "Removed, with its {erased} {}.",
            if erased == 1 { "check-in" } else { "check-ins" }
        ));
        self.habits.retain(|habit| habit.key() != key);
        self.write_note(&id, &title, &lines.join("\n"))
    }

    fn keep_habit_log(&mut self) {
        if let Err(err) = profile::store_habit_log(&self.dir, &self.habit_log) {
            self.say(&err);
        }
    }

    /// An id for a new habit that no habit has.
    fn fresh_habit_id(&self) -> String {
        loop {
            let id: String = ambient_cli::random_name()
                .unwrap_or_default()
                .chars()
                .take(8)
                .collect();
            if id.len() == 8 && !self.habits.iter().any(|habit| habit.id == id) {
                return id;
            }
        }
    }

    /// The key a habit is now known by, given the key it was known by when it was shown.
    fn habit_key_now(&self, shown: &str) -> String {
        self.habits
            .iter()
            .find(|habit| habit.key() == shown || habits::key_of(&habit.name) == shown)
            .map_or_else(|| shown.to_owned(), habits::Habit::key)
    }

    /// Give every habit line with no id one, and move what was kept under its name to the id, so
    /// renaming the habit in the note keeps its history. One write of the Habits note.
    fn adopt_habit_ids(&mut self) -> Task<Message> {
        let bare: Vec<usize> = self
            .habits
            .iter()
            .enumerate()
            .filter(|(_, habit)| habit.id.is_empty())
            .map(|(at, _)| at)
            .collect();
        if bare.is_empty() {
            return Task::none();
        }
        let Some(note) = self.habits_note_id() else {
            return Task::none();
        };
        let Some((body, conflict, title)) = self.task_source(&note) else {
            return Task::none();
        };
        if conflict {
            return Task::none();
        }
        let mut lines: Vec<String> = body.split('\n').map(str::to_owned).collect();
        for at in bare {
            let id = self.fresh_habit_id();
            let Some(habit) = self.habits.get_mut(at) else {
                continue;
            };
            let name_key = habits::key_of(&habit.name);
            habit.id.clone_from(&id);
            if let Some(slot) = lines.get_mut(habit.line) {
                *slot = habit.write();
            }
            if let Some(counts) = self.habit_log.remove(&name_key) {
                self.habit_log.entry(id).or_default().extend(counts);
            }
        }
        self.keep_habit_log();
        self.write_note(&note, &title, &lines.join("\n"))
    }

    /// The keys in the check-in file that no habit in the note has: what was kept of a habit that
    /// is gone. Empty while there is no Habits note to compare with.
    fn orphan_checkins(&self) -> Vec<String> {
        if self.habits_note_id().is_none() {
            return Vec::new();
        }
        self.habit_log
            .keys()
            .filter(|key| !self.habits.iter().any(|habit| habit.key() == **key))
            .cloned()
            .collect()
    }

    fn erase_orphan_checkins(&mut self) {
        let orphans = self.orphan_checkins();
        if orphans.is_empty() {
            return;
        }
        let days: usize = orphans
            .iter()
            .filter_map(|key| self.habit_log.remove(key))
            .map(|counts| counts.len())
            .sum();
        self.keep_habit_log();
        self.say(&format!(
            "Erased {days} {} of habits that are gone.",
            if days == 1 { "check-in" } else { "check-ins" }
        ));
    }

    fn task_source(&self, id: &str) -> Option<(String, bool, String)> {
        if self.selected.as_deref() == Some(id) {
            return Some((
                self.body.text(),
                !self.conflicts.is_empty(),
                self.title_text.clone(),
            ));
        }
        if let Some((_, title, body)) = self
            .unsaved
            .iter()
            .find(|(key, _, _)| key.as_deref() == Some(id))
        {
            return Some((body.clone(), false, title.clone()));
        }
        let shown = self.notebook.as_ref()?.show_held(id).ok()?;
        let head = shown.heads.first()?;
        Some((head.body.clone(), shown.conflict, head.title.clone()))
    }

    /// The note's text with this task checked or unchecked. A task that repeats is not checked
    /// off: it is set for its next day and left open, so it comes back when it is due. The second
    /// part is that next moment, when it was moved.
    fn checked_or_advanced(
        &mut self,
        body: &str,
        line: usize,
        done: bool,
    ) -> Option<(String, Option<due::Due>)> {
        if done {
            let found = markdown::task_lines(body)
                .into_iter()
                .find(|task| task.line == line && !task.done);
            let current = found
                .as_ref()
                .and_then(|task| due::Due::of(&markdown::without_cites(&task.text)))
                .filter(|current| current.repeat.is_some());
            if let (Some(task), Some(current)) = (found, current) {
                // Read the clock first: "the next one after today" has to mean the real today.
                self.refresh_clock();
                if let Some(moved) = current.advanced(self.clock.today) {
                    let mut parts = LabelParts::of(&task.text);
                    parts.due = Some(moved);
                    let label = parts.label();
                    return markdown::rename_task_line(body, line, &label)
                        .map(|next| (next, Some(moved)));
                }
            }
        }
        markdown::set_task_line(body, line, done).map(|next| (next, None))
    }

    fn set_task(&mut self, id: &str, line: usize, done: bool) -> Task<Message> {
        let Some((body, conflict, title)) = self.task_source(id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let Some((next, moved)) = self.checked_or_advanced(&body, line, done) else {
            return Task::none();
        };
        let words = markdown::task_lines(&body)
            .into_iter()
            .find(|task| task.line == line)
            .map(|task| markdown::task_words(&task.text))
            .unwrap_or_default();
        if let Some(moved) = moved {
            let next_words = self.due_words(&moved, false);
            self.held_repeat = Some((id.to_owned(), words, next_words.clone()));
            self.say(&format!("Done. It repeats: next {next_words}."));
        } else {
            self.held_repeat = None;
            let key = format!("{id}\t{words}");
            if done {
                self.refresh_clock();
                self.done_on.insert(key, self.clock.today.to_string());
            } else {
                self.done_on.remove(&key);
            }
            let _ = profile::store_done_on(&self.dir, &self.done_on);
        }
        self.put_note_text(id, &title, &next)
    }

    /// The words, priority, and due moment of a task line, changed by `change`, and written back
    /// as the one line. The box and its done mark stay.
    fn edit_task_label(
        &mut self,
        id: &str,
        line: usize,
        change: impl FnOnce(&mut LabelParts),
    ) -> Task<Message> {
        let Some((body, conflict, title)) = self.task_source(id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let Some(found) = markdown::task_lines(&body)
            .into_iter()
            .find(|task| task.line == line)
        else {
            return Task::none();
        };
        let mut parts = LabelParts::of(&found.text);
        change(&mut parts);
        let Some(next) = markdown::rename_task_line(&body, line, &parts.label()) else {
            return Task::none();
        };
        self.store_task_edit(id, &title, &next)
    }

    /// What is typed in the Tasks field, read for a day, a time, a repeat, and a priority, unless
    /// that is turned off for this one. `None` when nothing in it is read.
    fn quick_reading(&mut self, text: &str) -> Option<taskmeta::Quick> {
        if self.quick_literal {
            return None;
        }
        self.refresh_clock();
        Some(taskmeta::parse(text, self.clock.today, self.clock.minutes)).filter(|q| q.found)
    }

    /// Under the field: what the typed words will be added as, and a way to say no.
    fn quick_preview(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let typed = self.task_draft.trim();
        let read = (!self.quick_literal && !typed.is_empty())
            .then(|| taskmeta::parse(typed, self.clock.today, self.clock.minutes))
            .filter(|q| q.found);
        let Some(read) = read else {
            let hint = if self.quick_literal && !typed.is_empty() {
                "Added as typed."
            } else {
                ""
            };
            return container(text(hint).size(12).color(ink.muted)).into();
        };
        let mut said: Vec<String> = Vec::new();
        if let Some(found) = &read.due {
            said.push(self.due_words(found, false));
        }
        if let Some(priority) = read.priority {
            said.push(priority.label().to_owned());
        }
        container(
            row![
                text(format!("“{}” · {}", read.words, said.join(" · ")))
                    .size(12)
                    .color(ink.accent)
                    .width(Fill),
                button(text("Keep as typed").size(12).color(ink.muted))
                    .padding([2, 6])
                    .on_press(Message::QuickKeep)
                    .style(ghost_style),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .into()
    }

    /// The subtask typed under a task, added after the last line already under it.
    fn add_subtask_typed(&mut self) -> Task<Message> {
        let Some((id, line)) = self.subtask_for.clone().or_else(|| self.task_pick.clone()) else {
            return Task::none();
        };
        let typed = self.subtask_text.trim().to_owned();
        if typed.is_empty() {
            self.say("Write the subtask first.");
            return Task::none();
        }
        let mut parts = match self.quick_reading(&typed) {
            Some(read) => LabelParts {
                words: read.words,
                tags: Vec::new(),
                priority: read.priority,
                due: read.due,
                marks: Vec::new(),
            },
            None => LabelParts::of(&typed),
        };
        parts.marks.clear();
        let Some((body, conflict, title)) = self.task_source(&id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(&id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let Some(next) = markdown::add_subtask(&body, line, &parts.label()) else {
            return Task::none();
        };
        self.subtask_text.clear();
        // The field stays open for the next one, under the same task.
        let follow = self.store_task_edit(&id, &title, &next);
        Task::batch([follow, focus_named("subtask-input")])
    }

    fn commit_task_rename(&mut self) -> Task<Message> {
        let Some((id, line)) = self.task_rename.clone() else {
            return Task::none();
        };
        let typed = self.task_rename_text.clone();
        let before = self
            .tasks
            .iter()
            .find(|task| task.note_id == id && task.line == line)
            .map(|task| LabelParts::of(&task.text));
        let due = self.edit_due.due();
        if typed.trim().is_empty() && due.is_none() {
            self.say("Write the task first.");
            return Task::none();
        }
        // The priority and the citations the task had stay, unless the words now say another.
        let (words, typed_priority) = taskmeta::split_priority(&typed);
        let label = LabelParts {
            words,
            tags: before
                .as_ref()
                .map(|parts| parts.tags.clone())
                .unwrap_or_default(),
            priority: typed_priority.or(before.as_ref().and_then(|parts| parts.priority)),
            due,
            marks: before.map(|parts| parts.marks).unwrap_or_default(),
        }
        .label();
        let Some((body, conflict, title)) = self.task_source(&id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(&id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        self.task_rename = None;
        self.task_rename_text.clear();
        self.edit_due.clear();
        let Some(next) = markdown::rename_task_line(&body, line, &label) else {
            return Task::none();
        };
        self.store_task_edit(&id, &title, &next)
    }

    fn remove_listed_task(&mut self, id: &str, line: usize) -> Task<Message> {
        if self
            .task_rename
            .as_ref()
            .is_some_and(|(note, row)| note == id && *row == line)
        {
            self.task_rename = None;
            self.task_rename_text.clear();
        }
        let Some((body, conflict, title)) = self.task_source(id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let Some(next) = markdown::remove_task_line(&body, line) else {
            return Task::none();
        };
        self.store_task_edit(id, &title, &next)
    }

    fn move_listed_task(&mut self, id: &str, line: usize, up: bool) -> Task<Message> {
        let Some((body, conflict, title)) = self.task_source(id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let Some(next) = markdown::move_task_line(&body, line, up) else {
            return Task::none();
        };
        self.store_task_edit(id, &title, &next)
    }

    fn clear_done_tasks(&mut self) -> Task<Message> {
        self.confirm_clear = false;
        let mut by_note: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for task in &self.tasks {
            if task.done {
                by_note
                    .entry(task.note_id.clone())
                    .or_default()
                    .push(task.line);
            }
        }
        let mut writes = Vec::new();
        for (id, mut lines) in by_note {
            lines.sort_unstable();
            lines.dedup();
            let Some((body, conflict, title)) = self.task_source(&id) else {
                continue;
            };
            if conflict {
                self.show_note(&id);
                self.say("Two versions. Write the one you want to keep, then save.");
                continue;
            }
            let mut next = body.clone();
            for line in lines.into_iter().rev() {
                if let Some(updated) = markdown::remove_task_line(&next, line) {
                    next = updated;
                }
            }
            if next != body {
                writes.push(self.store_task_edit(&id, &title, &next));
            }
        }
        if writes.is_empty() {
            Task::none()
        } else {
            self.say("Cleared. The older lines stay in the log.");
            Task::batch(writes)
        }
    }

    fn visible_tasks(&self) -> Vec<(String, usize)> {
        let view = &self.task_view;
        self.tasks
            .iter()
            .filter(|task| self.task_hit(task) && self.in_view(task, view))
            .filter(|task| {
                if *view == TaskView::Done {
                    task.done
                } else {
                    !task.done || !self.hide_done
                }
            })
            .map(|task| (task.note_id.clone(), task.line))
            .collect()
    }

    /// Alt with an arrow steps through the list on this tab: the notes as the left list shows
    /// them, or the conversations.
    fn step_list(&mut self, down: bool) -> Task<Message> {
        match self.screen {
            Screen::Notes if self.list_keys_ok() => {
                let ids = self.visible_note_ids();
                match step_from(&ids, self.selected.as_ref(), down) {
                    Some(id) => {
                        self.show_note(&id);
                        self.scroll_to_selected_row(&ids)
                    }
                    None => Task::none(),
                }
            }
            Screen::Chat if self.list_keys_ok() => {
                let ids: Vec<String> = self.chats.iter().map(|chat| chat.id.clone()).collect();
                match step_from(&ids, self.chat_id.as_ref(), down) {
                    Some(id) => self.update(Message::SelectChat(id)),
                    None => Task::none(),
                }
            }
            _ => Task::none(),
        }
    }

    /// Nothing is in the way of the list keys: no sheet, card, or other screen over the list.
    fn list_keys_ok(&self) -> bool {
        self.sheet == Sheet::None
            && !self.overlay_open()
            && !self.graph_open
            && !self.history_open
            && !self.deleted_open
            && self.older.is_none()
            && !self.confirm_delete
            && (!self.compact() || !self.detail)
    }

    /// The notes in the order the left list shows them, each once: the pinned ones first when
    /// nothing is searched, then the groups as they are folded, or the notes that match.
    fn visible_note_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        let mut add = |id: &str| {
            if !ids.iter().any(|have| have == id) {
                ids.push(id.to_owned());
            }
        };
        if self.query.trim().is_empty() && self.tag.is_none() && self.date_filter == DateFilter::Any
        {
            for id in &self.pinned {
                if self.notes.iter().any(|note| note.id == *id) {
                    add(id);
                }
            }
            for line in group_outline(&self.notes, &self.folded, &self.orders) {
                if let ListLine::Note { index, .. } = line
                    && let Some(note) = self.notes.get(index)
                {
                    add(&note.id);
                }
            }
        } else {
            for note in self.shown_in_order() {
                add(&note.id);
            }
        }
        ids
    }

    /// The notes of a search or one group, in the order the list draws them.
    fn shown_in_order(&self) -> Vec<&NoteSummary> {
        let key = self
            .tag
            .as_ref()
            .map(|tag| group_key(&tag_path(tag)))
            .filter(|_| self.query.trim().is_empty());
        let mut shown: Vec<&NoteSummary> = self.notes.iter().collect();
        if let Some(key) = &key {
            let by_hand = self.orders.get(key).map_or(&[][..], Vec::as_slice);
            shown.sort_by(|a, b| {
                let place = |id: &str| by_hand.iter().position(|have| have == id);
                match (place(&a.id), place(&b.id)) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => natural_cmp(&a.title, &b.title),
                }
            });
        }
        shown
    }

    /// Keep the row that was stepped to in view, by scrolling the list in proportion to where it is.
    #[allow(clippy::cast_precision_loss)]
    fn scroll_to_selected_row(&self, ids: &[String]) -> Task<Message> {
        let Some(at) = self
            .selected
            .as_ref()
            .and_then(|id| ids.iter().position(|have| have == id))
        else {
            return Task::none();
        };
        let last = ids.len().saturating_sub(1).max(1) as f32;
        iced::widget::operation::snap_to(
            iced::widget::Id::new("note-list"),
            iced::widget::operation::RelativeOffset {
                x: 0.0,
                y: at as f32 / last,
            },
        )
    }

    fn pick_task(&mut self, down: bool) {
        if self.screen != Screen::Tasks || self.sheet != Sheet::None || self.overlay_open() {
            return;
        }
        let rows = self.visible_tasks();
        if rows.is_empty() {
            self.task_pick = None;
            return;
        }
        let index = self
            .task_pick
            .as_ref()
            .and_then(|pick| rows.iter().position(|row| row == pick));
        let next = match index {
            Some(index) if down => index.saturating_add(1).min(rows.len() - 1),
            Some(index) => index.saturating_sub(1),
            None => 0,
        };
        self.task_pick = rows.get(next).cloned();
    }

    /// A card that takes the keyboard is up: the palette, the quick capture box, or the templates.
    fn overlay_open(&self) -> bool {
        self.palette.is_some()
            || self.context.is_some()
            || self.capture.is_some()
            || self.templates_open
            || self.export_open.is_some()
            || self.rename.is_some()
            || self.cal_pop
    }

    /// What the palette can always do, whatever is open: the label, a hint, and what it runs.
    fn fixed_actions() -> Vec<(&'static str, &'static str, Message)> {
        vec![
            ("New note", "Ctrl+N", Message::NewNote),
            (
                "New note from a template",
                "Daily note first",
                Message::TemplatesOpen,
            ),
            ("Quick capture", "Ctrl+J", Message::CaptureOpen),
            ("Go to Notes", "Tab", Message::ShowNotes),
            ("Go to Tasks", "Tab", Message::ShowTasks),
            ("Go to Chat", "Tab", Message::ShowChat),
            ("Settings", "", Message::ShowSettings),
            ("Recently deleted", "Notes", Message::ToggleDeleted),
            ("Graph", "Notes", Message::ToggleGraph),
            ("Find in this note", "Ctrl+F", Message::FindOpen),
            ("Find and replace", "Ctrl+H", Message::ReplaceToggle),
            ("Focus mode", "Ctrl+.", Message::ToggleFocus),
            ("Switch light and dark", "", Message::ToggleTheme),
            ("Show or hide the list", "Left panel", Message::ToggleList),
            (
                "Show or hide the panel",
                "Right panel",
                Message::ToggleContext,
            ),
            ("Save the note now", "Ctrl+S", Message::Save),
            ("Search notes", "Notes", Message::ToggleNoteSearch),
            ("Search tasks", "Tasks", Message::ToggleTaskSearch),
            ("Search chats", "Chat", Message::ToggleChatSearch),
            (
                "Tasks due today",
                "Tasks",
                Message::ShowTaskView(TaskView::Today),
            ),
            (
                "Tasks overdue",
                "Tasks",
                Message::ShowTaskView(TaskView::Overdue),
            ),
            (
                "Tasks coming up",
                "Tasks",
                Message::ShowTaskView(TaskView::Upcoming),
            ),
            (
                "All open tasks",
                "Tasks",
                Message::ShowTaskView(TaskView::Open),
            ),
            ("Habits", "Tasks", Message::ShowTaskMode(TaskMode::Habits)),
            (
                "The day in order of time",
                "Calendar",
                Message::Chain(vec![
                    Message::ShowTaskMode(TaskMode::Calendar),
                    Message::CalMode(calendar::CalMode::Day),
                ]),
            ),
            (
                "Calendar",
                "Tasks",
                Message::ShowTaskMode(TaskMode::Calendar),
            ),
            (
                "Calendar by the month",
                "Calendar",
                Message::Chain(vec![
                    Message::ShowTaskMode(TaskMode::Calendar),
                    Message::CalMode(calendar::CalMode::Month),
                ]),
            ),
            ("Show or hide done tasks", "Tasks", Message::ToggleDone),
            ("Clear done tasks", "Tasks", Message::AskClearDone),
            ("Back up now", "Settings", Message::BackUp),
            ("Invite someone", "Chat", Message::ShowInvite),
            ("Undo", "Ctrl+Z", Message::Undo),
            ("Redo", "Ctrl+Shift+Z", Message::Redo),
        ]
    }

    /// What the palette offers for what is typed: the things it can do, then the notes whose
    /// titles hold every word. Nothing here is a second copy of anything. Each row is a message
    /// the window already understands.
    /// What the palette can do with the group in view.
    fn group_actions(&self, actions: &mut Vec<(&'static str, &'static str, Message)>) {
        if self.tag.is_some() {
            actions.push((
                "Read this group, one note after another",
                "Notes",
                Message::ToggleRead,
            ));
            actions.push((
                "Export this group…",
                "ePub, Word, web page, Markdown",
                Message::ExportOpen(export_view::Subject::Group),
            ));
            actions.push((
                "Preview this group as a book",
                "Pages at a printed size",
                Message::PreviewOpen(export_view::Subject::Group),
            ));
            actions.push((
                "Export this group as Markdown",
                "One file, in order",
                Message::ExportGroup(export::Kind::Markdown),
            ));
            actions.push((
                "Print this group or save it as PDF",
                "One page, in order",
                Message::ExportGroup(export::Kind::Page),
            ));
        }
        if self.tag.is_some() {
            actions.push((
                "Corkboard of this group",
                "Cards with synopsis and status",
                Message::ShowGroupView(Some(GroupView::Board)),
            ));
            actions.push((
                "Outline of this group",
                "Rows with synopsis and status",
                Message::ShowGroupView(Some(GroupView::Outline)),
            ));
            actions.push((
                "Write this group as one page",
                "Every note, one after another",
                Message::ShowGroupEdit(true),
            ));
        }
        if let Some(group) = &self.tag {
            actions.push((
                "Rename or merge this group",
                "Every note in it",
                Message::RenameGroupOpen(group_key(&tag_path(group))),
            ));
        }
    }

    fn palette_rows(&self) -> Vec<PaletteRow> {
        let query = self.palette.as_deref().unwrap_or("");
        let mut actions = Self::fixed_actions();
        self.group_actions(&mut actions);
        if self.selected.is_some() {
            actions.push((
                "Export this note…",
                "ePub, Word, web page, Markdown",
                Message::ExportOpen(export_view::Subject::Note),
            ));
        }
        if self.reference.is_some() {
            actions.push((
                "Swap the note beside with this one",
                "Split view",
                Message::SwapBeside,
            ));
            actions.push(("Close the note beside", "Split view", Message::CloseBeside));
        }
        if self.selected.is_some() {
            actions.push((
                "Print this note or save it as PDF",
                "One page",
                Message::ExportNote(export::Kind::Page),
            ));
        }
        if self.editing_note() && markdown::in_table(&self.body.text(), &self.body.cursor()) {
            actions.extend(
                TABLE_ACTIONS
                    .iter()
                    .map(|(label, hint, op)| (*label, *hint, Message::TableOp(*op))),
            );
        }
        if let Some(id) = &self.selected {
            let held = self.pinned.contains(id);
            actions.push((
                if held {
                    "Unpin this note"
                } else {
                    "Pin this note"
                },
                "Top of the list",
                Message::TogglePin(id.clone()),
            ));
            actions.push((
                "Version history of this note",
                "Notes",
                Message::ToggleHistory,
            ));
            actions.push((
                "Delete this note",
                "Asks first",
                Message::AskDeleteNote(id.clone()),
            ));
        }
        let mut rows: Vec<PaletteRow> = actions
            .into_iter()
            .filter(|(label, _, _)| palette_matches(query, label))
            .map(|(label, hint, run)| PaletteRow {
                label: label.to_owned(),
                hint: hint.to_owned(),
                run,
            })
            .collect();
        let room = if query.trim().is_empty() { 5 } else { 8 };
        rows.extend(
            self.catalog
                .iter()
                .filter(|note| !is_foundation_note(note) && palette_matches(query, &note.title))
                .take(room)
                .map(|note| PaletteRow {
                    label: if note.title.is_empty() {
                        "Untitled note".to_owned()
                    } else {
                        note.title.clone()
                    },
                    hint: "Open".to_owned(),
                    run: Message::Select(note.id.clone()),
                }),
        );
        if !query.trim().is_empty() {
            rows.extend(self.palette_elsewhere(query));
        }
        // With nothing typed, a short list to choose from. Typing narrows all of them.
        rows.truncate(if query.trim().is_empty() { 14 } else { 24 });
        rows
    }

    /// What else the words typed in the palette name: groups, tasks, and conversations, by their
    /// names and by what was said in them.
    fn palette_elsewhere(&self, query: &str) -> Vec<PaletteRow> {
        let mut rows: Vec<PaletteRow> = Vec::new();
        for path in self
            .group_paths()
            .into_iter()
            .filter(|path| palette_matches(query, path))
            .take(4)
        {
            rows.push(PaletteRow {
                label: path.clone(),
                hint: "Group".to_owned(),
                run: Message::OpenGroup(group_key(&tag_path(&path))),
            });
        }
        for task in self
            .tasks
            .iter()
            .filter(|task| !task.done)
            .filter(|task| palette_matches(query, &markdown::task_words(&task.text)))
            .take(5)
        {
            rows.push(PaletteRow {
                label: markdown::task_words(&task.text),
                hint: format!("Task · {}", task.note_title),
                run: Message::Chain(vec![
                    Message::ShowTaskMode(TaskMode::List),
                    Message::PickTaskRow {
                        id: task.note_id.clone(),
                        line: task.line,
                    },
                ]),
            });
        }
        for chat in &self.chats {
            let name = self.chat_name(chat);
            let said = self
                .chat_texts
                .get(&chat.id)
                .is_some_and(|texts| texts.iter().any(|words| palette_matches(query, words)));
            let hint = if palette_matches(query, &name) {
                "Chat"
            } else if said {
                "Chat · said there"
            } else {
                continue;
            };
            rows.push(PaletteRow {
                label: name,
                hint: hint.to_owned(),
                run: Message::SelectChat(chat.id.clone()),
            });
            if rows.len() >= 14 {
                break;
            }
        }
        rows
    }

    fn palette_run(&mut self, at: usize) -> Task<Message> {
        let Some(row) = self.palette_rows().into_iter().nth(at) else {
            return Task::none();
        };
        self.palette = None;
        let from_notes = matches!(
            row.run,
            Message::NewNote
                | Message::ToggleDeleted
                | Message::ToggleGraph
                | Message::ToggleHistory
                | Message::FindOpen
                | Message::ReplaceToggle
                | Message::Select(_)
                | Message::ToggleNoteSearch
                | Message::Save
                | Message::Undo
                | Message::Redo
                | Message::AskDeleteNote(_)
        );
        let from_tasks = matches!(
            row.run,
            Message::ShowTaskView(_)
                | Message::ToggleTaskSearch
                | Message::ToggleDone
                | Message::AskClearDone
        );
        let first = if from_notes && self.screen != Screen::Notes {
            self.update(Message::ShowNotes)
        } else if from_tasks && self.screen != Screen::Tasks {
            self.update(Message::ShowTasks)
        } else {
            Task::none()
        };
        let then = self.update(row.run);
        Task::batch([first, then])
    }

    fn palette_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let query = self.palette.as_deref().unwrap_or("");
        let rows = self.palette_rows();
        let mut list = column![].spacing(2).width(Fill);
        for (at, row) in rows.iter().enumerate() {
            list = list.push(
                button(
                    iced::widget::row![
                        text(row.label.clone()).size(14).width(Fill),
                        text(row.hint.clone()).size(12).color(ink.muted),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                )
                .width(Fill)
                .padding([6.0, 10.0])
                .on_press(Message::PaletteRun(at))
                .style(list_row(at == self.palette_pick)),
            );
        }
        if rows.is_empty() {
            list = list.push(text("Nothing matches.").size(13).color(ink.muted));
        }
        container(
            column![
                text_input("Jump to a note, or do something", query)
                    .id(iced::widget::Id::new("palette-input"))
                    .on_input(Message::PaletteQuery)
                    .on_submit(Message::PaletteEnter)
                    .padding(10)
                    .width(Fill)
                    .style(field_style),
                container(vscroll(list)).max_height(340),
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(480)
        .padding(14)
        .style(card_style)
        .into()
    }

    /// Write what was typed in the capture box, as a task in the Tasks note or as a note of its
    /// own, without touching what is open in the editor.
    fn capture_save(&mut self) -> Task<Message> {
        let text = self.capture.clone().unwrap_or_default();
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.say("Write something first.");
            return Task::none();
        }
        if self.capture_task {
            let held_draft = std::mem::replace(&mut self.task_draft, text.clone());
            let held_due = std::mem::take(&mut self.new_due);
            let held_cite = self.task_cite.take();
            let held_literal = std::mem::take(&mut self.quick_literal);
            let follow = self.add_loose_task();
            self.quick_literal = held_literal;
            let failed = !self.task_draft.is_empty();
            self.task_draft = held_draft;
            self.new_due = held_due;
            self.task_cite = held_cite;
            if failed {
                return follow;
            }
            self.capture = None;
            if self.screen == Screen::Tasks {
                self.rebuild_tasks();
            }
            return follow;
        }
        self.capture = None;
        let title = clip_chars(text.lines().next().unwrap_or("").trim().to_owned(), 80);
        let rest: Vec<&str> = text.lines().skip(1).collect();
        let body = rest.join("\n").trim().to_owned();
        self.say("Saved as a note.");
        self.apply_note(None, title, body)
    }

    fn capture_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let text_now = self.capture.as_deref().unwrap_or("");
        container(
            column![
                text("Quick capture").font(serif()).size(18),
                text(if self.capture_task {
                    "One line, added to your Tasks."
                } else {
                    "The first line is the title. Saved as a new note."
                })
                .size(12)
                .color(ink.muted),
                text_input(
                    if self.capture_task {
                        "A task"
                    } else {
                        "A thought"
                    },
                    text_now,
                )
                .id(iced::widget::Id::new("capture-input"))
                .on_input(Message::CaptureText)
                .on_submit(Message::CaptureSave)
                .padding(10)
                .width(Fill)
                .style(field_style),
                row![
                    segment("Note", !self.capture_task, Message::CaptureMode(false)),
                    segment("Task", self.capture_task, Message::CaptureMode(true)),
                ]
                .spacing(6),
                row![
                    ghost_label("Cancel", Message::CloseOverlays),
                    space().width(Fill),
                    action_label("Save", Message::CaptureSave),
                ]
                .align_y(iced::Alignment::Center),
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(420)
        .padding(18)
        .style(card_style)
        .into()
    }

    /// The notes tagged `Templates`, in title order. A template is a note like any other: this is
    /// a view of the notes, and not a second kind of thing.
    fn template_notes(&self) -> Vec<&NoteSummary> {
        let key = group_key(&tag_path(TEMPLATES));
        let mut found: Vec<&NoteSummary> = self
            .catalog
            .iter()
            .filter(|note| !note.conflict && has_exact_tag(&note.tags, &key))
            .collect();
        found.sort_by(|a, b| natural_cmp(&a.title, &b.title));
        found
    }

    fn templates_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let pick = |label: String, hint: &'static str, from: Option<String>| {
            button(
                row![
                    text(label).size(14).width(Fill),
                    text(hint).size(12).color(ink.muted),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            )
            .width(Fill)
            .padding([8.0, 10.0])
            .on_press(Message::FromTemplate(from))
            .style(list_row(false))
        };
        let mut list = column![pick("Daily note".to_owned(), "Today, by date", None)]
            .spacing(2)
            .width(Fill);
        let own = self.template_notes();
        for note in &own {
            list = list.push(pick(
                if note.title.is_empty() {
                    "Untitled template".to_owned()
                } else {
                    note.title.clone()
                },
                "Template",
                Some(note.id.clone()),
            ));
        }
        if own.is_empty() {
            list = list.push(
                text("Tag any note Templates and it is offered here.")
                    .size(12)
                    .color(ink.muted),
            );
        }
        container(
            column![
                text("New note from").font(serif()).size(18),
                vscroll(list).height(Fill),
                row![ghost_label("Cancel", Message::CloseOverlays)],
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(400)
        .max_height(380)
        .padding(18)
        .style(card_style)
        .into()
    }

    /// Start a note from the daily page, or from a note tagged `Templates`. Nothing is made until
    /// this is chosen. The daily note of a day that already has one is opened, not made twice.
    fn note_from_template(&mut self, from: Option<&str>) -> Task<Message> {
        let today = self.clock.today;
        let (title, sealed) = match from {
            None => {
                let title = daily_title(today);
                if let Some(held) = self
                    .catalog
                    .iter()
                    .find(|note| note.title == title && !note.conflict)
                    .map(|note| note.id.clone())
                {
                    self.screen = Screen::Notes;
                    self.show_note(&held);
                    return Task::none();
                }
                (title, "## Plan\n\n## Notes\n".to_owned())
            }
            Some(id) => {
                let Some((body, _conflict, title)) = self.task_source(id) else {
                    self.say("That template is not here.");
                    return Task::none();
                };
                let (prose, mut meta) = ambient_cli::split_note_meta(&body);
                let key = group_key(&tag_path(TEMPLATES));
                meta.tags.retain(|tag| group_key(&tag_path(tag)) != key);
                let prose = prose.replace("{{date}}", &daily_title(today));
                (title, ambient_cli::join_meta(&prose, &meta))
            }
        };
        self.screen = Screen::Notes;
        self.clear_editor();
        self.title_text = title;
        self.load_sealed(&sealed);
        let follow = self.start_save(true);
        Task::batch([follow, focus_named("note-body")])
    }

    fn toggle_picked(&mut self) -> Task<Message> {
        if self.screen != Screen::Tasks
            || self.sheet != Sheet::None
            || self.task_rename.is_some()
            || self.overlay_open()
        {
            return Task::none();
        }
        let Some((id, line)) = self.task_pick.clone() else {
            return Task::none();
        };
        let done = self
            .tasks
            .iter()
            .find(|task| task.note_id == id && task.line == line)
            .is_none_or(|task| !task.done);
        self.set_task(&id, line, done)
    }

    fn nudge_task(&mut self, up: bool) -> Task<Message> {
        if self.screen != Screen::Tasks || self.sheet != Sheet::None || self.overlay_open() {
            return Task::none();
        }
        if self.task_pick.is_none() {
            self.pick_task(false);
        }
        let Some((id, line)) = self.task_pick.clone() else {
            return Task::none();
        };
        let moved = if up {
            line.saturating_sub(1)
        } else {
            line.saturating_add(1)
        };
        self.task_pick = Some((id.clone(), moved));
        self.move_listed_task(&id, line, up)
    }

    fn remember_place(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let line = self.body.cursor().position.line;
        let _ = profile::store_place(&self.dir, &id, line);
    }

    fn keep_draft(&mut self) {
        let Some(id) = self.chat_id.clone() else {
            return;
        };
        let text = self.draft_editor.text();
        if text.trim().is_empty() {
            self.drafts.remove(&id);
        } else {
            self.drafts.insert(id, text);
        }
        let _ = profile::store_drafts(&self.dir, &self.drafts);
    }

    fn take_draft(&mut self, id: &str) {
        let text = self.drafts.get(id).cloned().unwrap_or_default();
        self.draft_editor = text_editor::Content::with_text(&text);
    }

    fn task_neighbor(&self, task: &TaskRow, up: bool) -> bool {
        self.tasks.iter().any(|other| {
            other.note_id == task.note_id
                && if up {
                    other.line < task.line
                } else {
                    other.line > task.line
                }
        })
    }

    fn clear_confirm(&self) -> Element<'_, Message> {
        let ink = self.ink();
        column![
            text(
                "Clear done tasks? Those lines leave their notes. The older copy stays in the log."
            )
            .size(14)
            .color(ink.muted),
            row![
                action_label("Clear done", Message::ClearDone),
                ghost_label("Cancel", Message::CancelClearDone),
            ]
            .spacing(8),
        ]
        .spacing(8)
        .into()
    }

    fn tasks_tab(&self) -> String {
        let late = self
            .tasks
            .iter()
            .filter(|task| self.in_view(task, &TaskView::Overdue))
            .count();
        if late == 0 {
            "Tasks".to_owned()
        } else {
            format!("Tasks {late}")
        }
    }

    fn chat_tab(&self) -> String {
        let fresh = self
            .chats
            .iter()
            .filter(|chat| self.chat_is_new(&chat.id))
            .count();
        if fresh == 0 {
            "Chat".to_owned()
        } else {
            format!("Chat {fresh}")
        }
    }

    fn chat_is_new(&self, id: &str) -> bool {
        match (
            self.chat_count.get(id).copied(),
            self.seen_count.get(id).copied(),
        ) {
            (Some(count), Some(seen)) => count > seen,
            _ => false,
        }
    }

    fn store_task_edit(&mut self, id: &str, title: &str, next: &str) -> Task<Message> {
        let follow = self.put_note_text(id, title, next);
        if self.editor_dirty() && self.selected.as_deref() == Some(id) {
            Task::batch([follow, self.start_save(true)])
        } else {
            follow
        }
    }

    fn put_note_text(&mut self, id: &str, title: &str, next: &str) -> Task<Message> {
        if self.selected.as_deref() == Some(id) {
            let title = title.to_owned();
            let next = next.to_owned();
            self.revise(Burst::Break, |app| {
                let before = app.body.text();
                let before_title = app.title_text.clone();
                let cursor = app.body.cursor();
                app.title_text.clone_from(&title);
                app.body.load(&next);
                app.body.place(cursor);
                app.body.text() != before || app.title_text != before_title
            });
            if self.screen == Screen::Tasks {
                self.rebuild_tasks();
            }
            return Task::none();
        }
        if let Some(slot) = self
            .unsaved
            .iter_mut()
            .find(|(key, _, _)| key.as_deref() == Some(id))
        {
            title.clone_into(&mut slot.1);
            next.clone_into(&mut slot.2);
        }
        self.apply_note(Some(id.to_owned()), title.to_owned(), next.to_owned())
    }

    fn main(&self) -> Element<'_, Message> {
        let body = match self.sheet {
            Sheet::Invite => self.invite_sheet(),
            Sheet::Settings => self.settings_sheet(),
            Sheet::None if self.screen == Screen::Chat => self.chat_pane(),
            Sheet::None if self.screen == Screen::Tasks => self.tasks_pane(),
            Sheet::None if self.preview.is_some() && !self.compact() => self.preview_pane(),
            Sheet::None if self.group_view.is_some() && !self.compact() => self.group_pane(),
            Sheet::None if self.graph_open && !self.compact() => self.graph_pane(),
            Sheet::None if self.deleted_open && !self.compact() => self.deleted_pane(),
            Sheet::None if self.history_open && !self.compact() => self.history_pane(),
            Sheet::None => self.notes_pane(),
        };
        // The bar and its line are always in the column, empty in focus, so the page under them
        // keeps its place in the tree and keeps the caret.
        let (bar, line): (Element<'_, Message>, Element<'_, Message>) = if self.focused() {
            (space().height(0).into(), space().height(0).into())
        } else {
            (self.tab_bar(), hairline())
        };
        column![
            bar,
            line,
            container(body)
                .padding([self.gutter(), self.gutter_x()])
                .width(Fill)
                .height(Fill),
        ]
        .width(Fill)
        .height(Fill)
        .into()
    }

    /// The bar over the page of a wide window, for the tab that is open: what the thing is called,
    /// and the controls for the whole of it.
    fn tab_bar(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let plain = |words: &str| -> Element<'_, Message> {
            text(words.to_owned())
                .font(serif())
                .size(24)
                .color(ink.text)
                .into()
        };
        let content: Element<'_, Message> = match self.sheet {
            Sheet::Settings => plain("Settings"),
            Sheet::Invite => plain("Invite"),
            Sheet::None if self.screen == Screen::Chat => self.chat_bar(),
            Sheet::None if self.screen == Screen::Tasks => self.task_bar(),
            Sheet::None if self.preview.is_some() => plain("Preview"),
            Sheet::None if self.group_view.is_some() => plain("Group"),
            Sheet::None if self.graph_open => plain("Graph"),
            Sheet::None if self.deleted_open => plain("Recently deleted"),
            Sheet::None if self.history_open => plain("Version history"),
            Sheet::None if self.reading => plain(&self.read_title),
            Sheet::None if self.older.is_some() => plain("An earlier version"),
            Sheet::None => self.note_bar(),
        };
        // The content takes all the room there is, so it keeps its beginning and its end where
        // they are whether or not there is anything after it.
        let mut bar = row![container(content).width(Fill)]
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .width(Fill)
            .padding([10.0, self.gutter_x()]);
        // With the left panel hidden, what the window has to say is at the end of the bar. The
        // controls are in a pill at the corner (`status_pill`), not here.
        if !self.show_list {
            bar = bar.push(text(self.message.as_str()).size(12).color(ink.muted));
        }
        container(bar).width(Fill).into()
    }

    /// A note's bar: its title, its tags and link, the notes that link to and from it, and the
    /// button for writing with nothing else in view.
    fn note_bar(&self) -> Element<'_, Message> {
        let title: Element<'_, Message> = match group_note_key(&self.title_text) {
            Some(key) => text(format!("# {}", self.group_display(key)))
                .font(serif())
                .size(26)
                .into(),
            None => text_input("Title", &self.title_text)
                .id(iced::widget::Id::new("note-title"))
                .on_input(Message::TitleChanged)
                .on_submit(Message::TitleSubmit)
                .font(serif())
                .size(26)
                .padding([2.0, 0.0])
                .style(title_style)
                .into(),
        };
        // What goes at the end of the title: the tags and links, the count of links, and the
        // button for writing alone.
        let focus_button = || {
            mini_button(
                mini_handle(Mini::Focus, self.is_dark()),
                "Write without distractions",
                Message::ToggleFocus,
            )
        };
        let mut tail = row![self.meta_buttons()]
            .spacing(12)
            .align_y(iced::Alignment::Center);
        if let Some(line) = self.link_counts() {
            tail = tail.push(line);
        }
        if self.editing_note() {
            tail = tail.push(focus_button());
        }
        // The title has what the end leaves, and a small mark shows when it is cut off.
        let wide = markdown::measured(&self.title_text, serif(), 26.0);
        let cut = wide > self.pane_inner() - NOTE_TAIL;
        let title: Element<'_, Message> = if cut {
            let mark = container(text("…").font(serif()).size(26))
                .width(Fill)
                .align_x(iced::alignment::Horizontal::Right);
            iced::widget::stack![container(title).width(Fill).clip(true), mark].into()
        } else {
            container(title).width(Fill).clip(true).into()
        };
        if self.pane_inner() >= BAR_ONE_ROW {
            return row![title, tail]
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .width(Fill)
                .into();
        }
        // Not enough room: the title has the line with the focus button, and the rest the one under.
        let mut under = row![self.meta_buttons()]
            .spacing(12)
            .align_y(iced::Alignment::Center);
        if let Some(line) = self.link_counts() {
            under = under.push(line);
        }
        let mut top = row![title].spacing(12).align_y(iced::Alignment::Center);
        if self.editing_note() {
            top = top.push(focus_button());
        }
        column![top.width(Fill), under]
            .spacing(6)
            .width(Fill)
            .into()
    }

    /// The three modes of the Tasks tab, a second row of segments under Notes, Tasks, and Chat.
    fn task_modes(&self) -> Element<'_, Message> {
        let one = |label: &'static str, mode: TaskMode| -> Element<'_, Message> {
            button(
                text(label)
                    .size(13)
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Center),
            )
            .width(Fill)
            .padding([5.0, 6.0])
            .on_press(Message::ShowTaskMode(mode))
            .style(segment_style(self.task_mode == mode))
            .into()
        };
        row![
            one("List", TaskMode::List),
            one("Calendar", TaskMode::Calendar),
            one("Habits", TaskMode::Habits),
        ]
        .spacing(4)
        .into()
    }

    /// The Tasks bar: what the mode is, and beside it what that mode has to say and its controls.
    fn task_bar(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let (title, said) = match self.task_mode {
            TaskMode::Calendar => ("Calendar".to_owned(), self.cal_title()),
            TaskMode::Habits => {
                let left = self.habits_left();
                (
                    "Habits".to_owned(),
                    format!(
                        "{left} {} left today",
                        if left == 1 { "habit" } else { "habits" }
                    ),
                )
            }
            TaskMode::List => {
                let open = self.open_tasks().len();
                (
                    self.task_view_name(),
                    format!("{open} {}", if open == 1 { "task" } else { "tasks" }),
                )
            }
        };
        // The count sits on the title's baseline. A small sans line centered beside a larger
        // serif one rides high, because the two fonts keep their letters at different heights
        // in their lines, so it is moved down by the difference.
        let name = row![
            text(title).font(serif()).size(24),
            container(text(said).size(13).color(ink.muted)).padding(iced::Padding {
                top: 7.0,
                ..iced::Padding::ZERO
            }),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center);
        let tools: Element<'_, Message> = match self.task_mode {
            TaskMode::List => {
                let searching = self.task_search || !self.task_query.trim().is_empty();
                self.task_tools(searching)
            }
            TaskMode::Calendar if !self.compact() => self.cal_controls(),
            _ => space().into(),
        };
        if self.pane_inner() >= BAR_ONE_ROW {
            // The name has what is left, and is cut when it is long, so the tools keep their
            // place and nothing runs past the edge.
            return row![container(name).width(Fill).clip(true), tools]
                .spacing(16)
                .align_y(iced::Alignment::Center)
                .width(Fill)
                .into();
        }
        // Not enough room for the tools beside the name, so they have the line under it.
        column![container(name).width(Fill).clip(true), tools]
            .spacing(6)
            .width(Fill)
            .into()
    }

    /// The Chat bar: who the conversation is with, and the pencil and search.
    fn chat_bar(&self) -> Element<'_, Message> {
        if self.chat_id.is_none() {
            return text("Chat").font(serif()).size(24).into();
        }
        self.chat_title_row()
    }

    fn unlock_screen(&self) -> Element<'_, Message> {
        let ink = self.ink();
        container(
            column![
                text("This folder is locked").font(serif()).size(32),
                text("The passphrase unwraps the key file for this run. It is not the root, not the recovery phrase, and not a platform passkey.")
                    .size(14)
                    .color(ink.muted),
                text_input("Passphrase", &self.unlock_input)
                    .on_input(Message::UnlockChanged)
                    .on_submit(Message::SubmitUnlock)
                    .secure(true)
                    .padding(10)
                    .style(field_style),
                action_label("Unlock", Message::SubmitUnlock),
                text(self.message.as_str()).size(13).color(ink.muted),
            ]
            .spacing(14)
            .max_width(460),
        )
        .padding(48)
        .width(Fill)
        .height(Fill)
        .into()
    }

    fn notes_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut body = column![].spacing(14).height(Fill);
        if self.compact() && self.detail {
            body = body.push(Self::detail_header(
                "‹ Notes",
                vec![
                    ghost_label("New", Message::NewNote),
                    mini_button(
                        mini_handle(Mini::Gear, self.is_dark()),
                        "Links and note settings",
                        Message::ToggleContext,
                    ),
                ],
            ));
        }
        if !self.open_error.is_empty() {
            body = body.push(text(format!(
                "Could not open this folder. {}",
                self.open_error
            )));
        }
        if !self.conflicts.is_empty() {
            let mut versions = column![
                text("Two versions. Write the one you want to keep, then save.").color(ink.muted)
            ]
            .spacing(8);
            for (index, (writer, title, note_body)) in self.conflicts.iter().enumerate() {
                let number = index.saturating_add(1);
                versions = versions.push(text(format!("Version {number} · {writer}: {title}")));
                versions = versions.push(text(note_body).color(ink.muted));
            }
            body = body.push(vscroll(versions).height(160));
        }
        body = body.push(self.note_column());
        let page: Element<'_, Message> = body.into();
        self.focus_chrome(page)
    }

    /// The icon at the top right of a note that goes in and out of focus. In focus it has the
    /// small title beside it, and a button that brings the formatting bar in or sends it away.
    fn focus_chrome<'a>(&'a self, page: Element<'a, Message>) -> Element<'a, Message> {
        if !self.focused() {
            return page;
        }
        let mut corner = row![].spacing(6).align_y(iced::Alignment::Center);
        if self.focused() {
            corner = corner
                .push(
                    text_input("Title", &self.title_text)
                        .id(iced::widget::Id::new("note-title"))
                        .on_input(Message::TitleChanged)
                        .on_submit(Message::TitleSubmit)
                        .font(serif())
                        .size(15)
                        .padding([2.0, 0.0])
                        .width(220)
                        .align_x(iced::alignment::Horizontal::Right)
                        .style(title_style),
                )
                .push(ghost_label("Aa", Message::FocusBar));
        }
        if self.focused() {
            corner = corner.push(mini_button(
                mini_handle(Mini::Lamp, self.is_dark()),
                if self.spotlight {
                    "Leave spotlight"
                } else {
                    "Spotlight this paragraph"
                },
                Message::ToggleSpotlight,
            ));
        }
        corner = corner.push(mini_button(
            mini_handle(Mini::Focus, self.is_dark()),
            if self.focus {
                "Leave focus"
            } else {
                "Write without distractions"
            },
            Message::ToggleFocus,
        ));
        stack![
            page,
            container(corner)
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Top)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 2.0,
                    bottom: 0.0,
                    left: 0.0,
                }),
        ]
        .width(Fill)
        .height(Fill)
        .into()
    }

    fn delete_confirm(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let saved = self.selected.is_some();
        let prompt = if saved {
            "Delete this note? It leaves the list. Unsaved edits are dropped. The older copy stays in the log."
        } else {
            "Discard this unsaved note?"
        };
        let verb = if saved { "Delete note" } else { "Discard" };
        container(
            column![
                text(prompt).size(14).color(ink.muted),
                row![
                    ghost_label("Cancel", Message::CancelDelete),
                    space().width(Fill),
                    action_label(verb, Message::DeleteNote),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            ]
            .spacing(12),
        )
        .width(Fill)
        .max_width(320)
        .padding(14)
        .style(card_style)
        .into()
    }

    fn chat_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut lines = column![].spacing(8);
        if self.chat.is_empty() && self.pending_files.is_empty() {
            lines = lines.push(text("No messages yet.").color(ink.muted));
            lines = lines.push(action_label("Invite someone", Message::ShowInvite));
        }
        let query = self.chat_query.trim().to_lowercase();
        let width = self.bubble_width();
        let group = self
            .chats
            .iter()
            .find(|chat| self.chat_id.as_deref() == Some(chat.id.as_str()))
            .is_some_and(|chat| chat.members > 2);
        let mut day = String::new();
        let mut shown = 0_usize;
        let mut previous = String::new();
        let mut previous_at: Option<u64> = None;
        let last = self
            .chat
            .iter()
            .rposition(|line| query.is_empty() || line.text.to_lowercase().contains(&query));
        for (index, line) in self.chat.iter().enumerate() {
            if !query.is_empty() && !line.text.to_lowercase().contains(&query) {
                continue;
            }
            shown = shown.saturating_add(1);
            if !line.day.is_empty() && line.day != day {
                day.clone_from(&line.day);
                lines = lines.push(
                    container(text(&line.day).size(12).color(ink.muted))
                        .width(Fill)
                        .align_x(iced::alignment::Horizontal::Center)
                        .padding([6, 0]),
                );
            }
            let show_who = group && !line.mine && line.sender != previous;
            let hour_gap = match (previous_at, line.unix) {
                (Some(before), Some(now)) => {
                    now.saturating_sub(before) >= 3_600_000
                        || before.saturating_sub(now) >= 3_600_000
                }
                _ => true,
            };
            let show_time = Some(index) == last || line.sender != previous || hour_gap;
            previous.clone_from(&line.sender);
            previous_at = line.unix.or(previous_at);
            lines = lines.push(self.chat_bubble(line, width, show_who, show_time));
        }
        if shown == 0 && !query.is_empty() {
            lines = lines.push(text("No messages match.").color(ink.muted));
        }
        let composer = self.composer();
        let mut page = column![].spacing(12).width(Fill).height(Fill);
        if self.compact() {
            page = page.push(Self::detail_header(
                "‹ Chats",
                vec![ghost_label("Details", Message::ToggleContext)],
            ));
        }
        if self.chat_id.is_some() {
            page = page.push(self.chat_header());
        }
        let log = vscroll(lines.width(Fill))
            .id(iced::widget::Id::new("chat-log"))
            .height(Fill)
            .width(Fill)
            .on_scroll(chat_at_end)
            .anchor_bottom();
        page = page.push(log);
        if self.chat_behind {
            page = page.push(
                button(text("Latest").size(13))
                    .padding([6, 12])
                    .on_press(Message::ChatLatest)
                    .style(ghost_style),
            );
        }
        page = page.push(composer);
        container(page).width(Fill).height(Fill).clip(true).into()
    }

    fn composer(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let field = text_editor::TextEditor::new(&self.draft_editor)
            .placeholder("Message")
            .height(72)
            .padding(10)
            .on_action(Message::DraftEdited)
            .key_binding(composer_binding)
            .style(editor_style);
        // One box: the add menu, the message, and send are all inside it, with no line between
        // them. The same at every width.
        let controls: Element<'_, Message> = container(
            row![
                self.add_button(),
                field,
                panel_icon(
                    mini_handle(Mini::Send, self.is_dark()),
                    "Send",
                    Message::SendChat,
                    false,
                ),
            ]
            .spacing(2)
            .align_y(iced::Alignment::End)
            .width(Fill),
        )
        .padding(4)
        .width(Fill)
        .style(composer_box)
        .into();
        let mut composer = column![].spacing(8).width(Fill);
        if !self.pending_files.is_empty() {
            let mut chips = column![].spacing(4);
            for (index, path) in self.pending_files.iter().enumerate() {
                let name = path
                    .file_name()
                    .and_then(|text| text.to_str())
                    .unwrap_or("file");
                chips = chips.push(
                    row![
                        text(name).size(13).width(Fill),
                        ghost_label_owned("Remove".to_owned(), Message::DropPending(index)),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                );
            }
            composer = composer.push(chips);
            composer = composer.push(
                text(
                    "The file is sealed to the other people in this conversation on the next sync.",
                )
                .size(12)
                .color(ink.muted),
            );
        }
        if let Some((_, title)) = &self.chat_cite {
            composer = composer.push(
                row![
                    text(title.clone()).size(13).width(Fill),
                    ghost_label("Remove", Message::ClearChatCite),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );
        }
        composer
            .push(controls)
            .push(
                text("Shift+Enter for a new line.")
                    .size(12)
                    .color(ink.muted),
            )
            .into()
    }

    /// The conversation's name, with the pencil and the search button, and who is in it. In the
    /// bar over the page on a wide window, and at the top of the page on a narrow one.
    fn chat_title_row(&self) -> Element<'_, Message> {
        let Some(id) = &self.chat_id else {
            return space().height(0).into();
        };
        let searching = self.chat_search || !self.chat_query.trim().is_empty();
        let search = mini_button(
            mini_handle(Mini::Search, self.is_dark()),
            if searching { "Close search" } else { "Search" },
            Message::ToggleChatSearch,
        );
        // The name is plain words. Changing it, and the people, are in the right panel, which the
        // pencil opens.
        let open = self.chats.iter().find(|chat| &chat.id == id).cloned();
        let name = open
            .as_ref()
            .map_or_else(|| "Conversation".to_owned(), |chat| self.chat_name(chat));
        // The people, when there are more than two, follow the name on the same line, and give
        // way to the buttons when the line is short.
        let who = open
            .as_ref()
            .filter(|chat| chat.members > 2)
            .map(|chat| self.who_line(chat))
            .filter(|who| !who.is_empty());
        let mut head = row![text(name).font(serif()).size(22)]
            .spacing(10)
            .align_y(iced::Alignment::Center)
            .width(Fill);
        head = match who {
            Some(who) => head.push(
                container(
                    button(
                        text(who)
                            .size(12)
                            .style(muted_style)
                            .wrapping(iced::advanced::text::Wrapping::None),
                    )
                    .padding(0)
                    .on_press(Message::EditAlias)
                    .style(quiet_style),
                )
                .width(Fill)
                .clip(true),
            ),
            None => head.push(space().width(Fill)),
        };
        head.push(mini_button(
            mini_handle(Mini::Pencil, self.is_dark()),
            if open.as_ref().is_some_and(|chat| chat.members > 2) {
                "Names and people"
            } else {
                "Rename"
            },
            Message::EditAlias,
        ))
        .push(search)
        .into()
    }

    /// What is at the top of the conversation's page: on a narrow window its name and buttons,
    /// and on every window the search field when search is open.
    fn chat_header(&self) -> Element<'_, Message> {
        if self.chat_id.is_none() {
            return space().height(0).into();
        }
        let searching = self.chat_search || !self.chat_query.trim().is_empty();
        let mut head = column![].spacing(4);
        if self.compact() {
            head = head.push(self.chat_title_row());
        }
        if searching {
            head = head.push(
                text_input("Search this conversation", &self.chat_query)
                    .id(iced::widget::Id::new("chat-search"))
                    .on_input(Message::ChatQuery)
                    .padding(10)
                    .style(field_style),
            );
        }
        head.into()
    }

    /// Add someone, under the conversation name. Nothing when this window did not start it.
    fn add_row(&self, chat: &ambient_cli::ConversationSummary) -> Option<Element<'_, Message>> {
        if !chat.started {
            return None;
        }
        let ink = self.ink();
        let mut rows = column![].spacing(4);
        if self.adding {
            rows = rows
                .push(
                    text("Paste their Invite link. They wait. They do not start a conversation.")
                        .size(13)
                        .color(ink.muted),
                )
                .push(
                    text_input("Their link", &self.add_draft)
                        .on_input(Message::AddDraft)
                        .padding(10)
                        .style(field_style),
                )
                .push(
                    text("What do you call them? Leave it blank to use the name on their link. Only this computer remembers it.")
                        .size(13)
                        .color(ink.muted),
                )
                .push(
                    text_input("A name on this computer", &self.add_call)
                        .on_input(Message::AddCall)
                        .padding(10)
                        .style(field_style),
                )
                .push(
                    row![
                        action_label("Add", Message::AddToChat),
                        ghost_label("Cancel", Message::ToggleAdd),
                    ]
                    .spacing(8),
                );
        } else {
            rows = rows.push(ghost_label("Add someone", Message::ToggleAdd));
        }
        Some(rows.into())
    }

    fn person_name(&self, key: &str) -> String {
        self.people
            .get(key)
            .filter(|name| !name.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| key.chars().take(8).collect())
    }

    /// "3 people · Sam, Rin" for a group. Empty for a 1:1.
    fn who_line(&self, chat: &ambient_cli::ConversationSummary) -> String {
        if chat.members <= 2 {
            return String::new();
        }
        let names: Vec<String> = chat
            .others
            .iter()
            .map(|key| self.person_name(key))
            .collect();
        if names.is_empty() {
            return format!("{} people", chat.members);
        }
        format!("{} people · {}", chat.members, names.join(", "))
    }

    /// Remove or block one person. Remove is only for the window that started the conversation.
    fn member_actions(&self, key: &str, can_remove: bool) -> Element<'static, Message> {
        let ink = self.ink();
        let name = self.person_name(key);
        if let Some((asked, kind)) = &self.member_ask
            && asked == key
        {
            let (question, yes) = match kind {
                MemberAsk::Remove => (
                    format!(
                        "Remove {name} from this conversation? They keep what was already sealed to them."
                    ),
                    "Remove",
                ),
                MemberAsk::Block => (
                    format!(
                        "This computer will not invite {name} again. They stay in conversations they are already in."
                    ),
                    "Block",
                ),
            };
            return column![
                text(question).size(13).color(ink.muted),
                row![
                    action_label(yes, Message::ConfirmMember),
                    ghost_label("Cancel", Message::CancelMember),
                ]
                .spacing(8),
            ]
            .spacing(4)
            .into();
        }
        let mut row = row![].spacing(8);
        if can_remove {
            row = row.push(ghost_label("Remove", Message::AskRemove(key.to_owned())));
        }
        row = row.push(ghost_label("Block", Message::AskBlock(key.to_owned())));
        row.into()
    }

    fn confirm_member(&mut self) {
        let Some((key, kind)) = self.member_ask.clone() else {
            return;
        };
        match kind {
            MemberAsk::Remove => {
                let Some(id) = self.chat_id.clone() else {
                    self.say("Open a conversation first.");
                    return;
                };
                match ambient_cli::remove_member_in(&self.dir, &id, &key) {
                    Ok(()) => {
                        self.member_ask = None;
                        self.say("Removed. They keep what was already sealed to them.");
                        self.sync_watch();
                        self.post(lane::Job::Inbox);
                        self.mark_pending();
                    }
                    Err(err) => self.message = err.to_string(),
                }
            }
            MemberAsk::Block => match ambient_cli::block_key(&self.dir, &key) {
                Ok(()) => {
                    self.member_ask = None;
                    self.say(
                        "Blocked on this computer. An invite from here will not include them.",
                    );
                }
                Err(err) => self.message = err.to_string(),
            },
        }
    }

    fn invite_sheet(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut sheet = column![
            Self::sheet_title("Invite"),
            text("One of you starts. The other waits.")
                .size(14)
                .color(ink.muted),
            row![
                choice_button(
                    "I have their link",
                    self.invite_pick == Some(InvitePick::Theirs),
                    Message::PickInvite(InvitePick::Theirs),
                ),
                choice_button(
                    "Send them my link",
                    self.invite_pick == Some(InvitePick::Mine),
                    Message::PickInvite(InvitePick::Mine),
                ),
            ]
            .spacing(8)
            .width(Fill),
        ]
        .spacing(14);
        sheet = match self.invite_pick {
            Some(InvitePick::Theirs) => sheet.push(self.invite_theirs()),
            Some(InvitePick::Mine) => sheet.push(self.invite_mine()),
            None => sheet.push(
                text("Pick one. You do not do both.")
                    .size(13)
                    .color(ink.muted),
            ),
        };
        vscroll(sheet).height(Fill).into()
    }

    fn invite_theirs(&self) -> Element<'_, Message> {
        let ink = self.ink();
        column![
            text("Paste the link they sent you. You start the conversation. They wait.")
                .size(14)
                .color(ink.muted),
            text_input("Their link", &self.their_card)
                .on_input(Message::TheirCardChanged)
                .padding(10)
                .style(field_style),
            text("What do you call them? Leave it blank to use the name on their link. Only this computer remembers it.")
                .size(13)
                .color(ink.muted),
            text_input("A name on this computer", &self.call_draft)
                .on_input(Message::CallDraft)
                .padding(10)
                .style(field_style),
            action_label("Start conversation", Message::StartConversation),
        ]
        .spacing(12)
        .into()
    }

    fn invite_mine(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut body = column![
            text("Copy this and send it. They paste it and start. You wait. Do not paste anything here.")
                .size(14)
                .color(ink.muted),
            text("Your link").size(12).color(ink.muted),
            container(text(&self.contact_link).size(14))
                .padding(14)
                .width(Fill)
                .style(field_well),
            row![
                ghost_label("Copy link", Message::CopyLink),
                ghost_label(
                    if self.show_qr { "Hide QR" } else { "Show QR" },
                    Message::ToggleQr,
                ),
            ]
            .spacing(8),
        ]
        .spacing(12);
        if self.show_qr
            && let Some(bytes) = &self.qr_bytes
        {
            body = body.push(
                iced_image::Image::new(iced_image::Handle::from_bytes(bytes.clone()))
                    .width(200)
                    .height(200),
            );
        }
        body = body.push(
            text("They show up in Chat once they start. Nothing else happens on this page.")
                .size(13)
                .color(ink.muted),
        );
        body.into()
    }

    fn devices_sheet(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut body =
            column![
            text("A passphrase locks the key file on this computer. It is not the recovery phrase.")
                .size(14)
                .color(ink.muted),
            text(self.dir.display().to_string())
                .size(13)
                .color(ink.muted),
            text_input("Passphrase", &self.unlock_input)
                .on_input(Message::UnlockChanged)
                .secure(true)
                .padding(12)
                .style(field_style),
            action_label("Lock the key file", Message::SubmitUnlock),
        ]
            .spacing(12);
        body = body.push(text("Computers").size(13).color(ink.muted));
        if self.devices.is_empty() {
            body = body.push(text("No other computers yet.").size(14).color(ink.muted));
        }
        let can_revoke = self.notebook.as_ref().is_some_and(Notebook::holds_root);
        for device in &self.devices {
            body = body.push(Self::device_row(device, can_revoke));
        }
        if self.notebook.as_ref().is_some_and(Notebook::holds_root) {
            body = body.push(
                text("Another window on this computer does not hold the main key. Revoke only stops new notes. Notes already written stay.")
                    .size(14)
                    .color(ink.muted),
            );
            body = body.push(
                row![
                    ghost_label("Open the other window", Message::OpenPaired),
                    ghost_label("Open another person", Message::OpenPerson),
                ]
                .spacing(8),
            );
            body = body.push(ghost_label("Open one more person", Message::OpenOneMore));
        }
        settings_card("Devices", body.into())
    }

    fn device_row(device: &ambient_cli::DeviceLine, can_revoke: bool) -> Element<'static, Message> {
        let state = if device.revoked {
            "Revoked"
        } else if device.current {
            "This computer"
        } else {
            "Active"
        };
        let label = device.label.clone();
        let mut line = row![
            column![
                text(label.clone()).size(16),
                text(state).size(12).style(|theme: &Theme| {
                    let ink = ink_of(theme);
                    iced::widget::text::Style {
                        color: Some(ink.muted),
                    }
                }),
            ]
            .spacing(2)
            .width(Fill)
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center);
        if can_revoke && !device.current && !device.revoked {
            line = line.push(ghost_label_owned(
                format!("Revoke {label}"),
                Message::Revoke(device.id.clone()),
            ));
        }
        line.into()
    }

    fn recovery_sheet(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut body = column![
            text("The 24 words are your identity. With a backup they bring your notes back on a new computer. On their own they restore nothing: no copy of your notes is kept anywhere else. Keep the words offline, and keep a backup. A backup made by Back up holds a recovery file that only the words can open.")
                .size(14)
                .color(ink.muted),
            action_label("Show recovery phrase", Message::ShowPhrase),
        ]
        .spacing(14);
        if !self.recovery_phrase.is_empty() {
            body = body.push(
                container(text(&self.recovery_phrase).size(15))
                    .padding(14)
                    .width(Fill)
                    .style(field_well),
            );
            body = body.push(ghost_label("Copy phrase", Message::CopyPhrase));
        }
        body = body.push(hairline());
        body = body.push(
            text("Restore on a new computer: the words, and where the backup is. It makes a new device key here. The old device keys are not brought back, and you can revoke them.")
                .size(13)
                .color(ink.muted),
        );
        body = body.push(
            text_input("Paste the 24 words", &self.restore_phrase)
                .on_input(Message::RestorePhraseChanged)
                .padding(12)
                .style(field_style),
        );
        body = body.push(
            row![
                text_input(
                    "The backup folder, or its recovery file",
                    &self.restore_from
                )
                .on_input(Message::RestoreFromChanged)
                .padding(12)
                .width(Fill)
                .style(field_style),
                ghost_label("Choose a folder", Message::ChooseRestoreFolder),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        );
        body = body.push(action_label(
            "Restore on a new computer",
            Message::StartRestore,
        ));
        settings_card("Recovery", body.into())
    }

    fn sheet_title(title: &str) -> Element<'static, Message> {
        let title = title.to_owned();
        row![
            text(title).font(serif()).size(32).width(Fill),
            ghost_label("Back", Message::CloseSheet),
        ]
        .align_y(iced::Alignment::Center)
        .into()
    }

    fn reload(&mut self) {
        let found = {
            let Some(book) = self.notebook.as_ref() else {
                self.tasks.clear();
                self.catalog.clear();
                self.notes.clear();
                return;
            };
            book.list_held()
        };
        match found {
            Ok(notes) => {
                self.catalog = notes;
                self.refresh_entries();
            }
            Err(err) => self.message = err.to_string(),
        }
        if self
            .tag
            .as_ref()
            .is_some_and(|tag| !self.catalog.iter().any(|note| in_group(&note.tags, tag)))
        {
            self.tag = None;
        }
        self.refresh_shown();
        if self.screen == Screen::Tasks {
            self.rebuild_tasks();
        }
    }

    fn refresh_shown(&mut self) {
        let base = if self.query.is_empty() {
            self.catalog.clone()
        } else if let Some(hits) = &self.search_hits {
            hits.clone()
        } else {
            let needle = self.query.to_lowercase();
            self.catalog
                .iter()
                .filter(|note| note.title.to_lowercase().contains(&needle))
                .cloned()
                .collect()
        };
        // The Tasks note is the Tasks tab's. It is not in the list of notes.
        let base = base.into_iter().filter(|note| !is_foundation_note(note));
        // Only the notes changed within the time asked for. One written before notes carried a
        // time has no date, and is left out when a time is asked for.
        let cutoff = self
            .date_filter
            .reach()
            .map(|reach| clock::now_ms().saturating_sub(reach));
        let base = base.filter(|note| {
            cutoff.is_none_or(|cutoff| note.modified.is_some_and(|at| at >= cutoff))
        });
        self.notes = match &self.tag {
            Some(tag) => base.filter(|note| in_group(&note.tags, tag)).collect(),
            None => base.collect(),
        };
    }

    /// Read the deleted notes again from what is held in memory.
    fn refresh_deleted(&mut self) {
        self.deleted = self
            .notebook
            .as_ref()
            .and_then(|book| book.deleted_held().ok())
            .unwrap_or_default();
    }

    /// Read the versions of the open note again from what is held in memory.
    fn refresh_history(&mut self) {
        self.versions = match (self.notebook.as_ref(), self.selected.as_deref()) {
            (Some(book), Some(id)) => book.versions_held(id).unwrap_or_default(),
            _ => Vec::new(),
        };
    }

    /// Write a note's words as they were, as a new snapshot after the others, so nothing in the
    /// log is changed. A deleted note and an older version come back the same way. It is not
    /// done over words that have not been saved, so those are not lost.
    fn restore_text(&mut self, id: String, title: String, body: String) -> Task<Message> {
        if self.saving {
            self.say("Still saving. Try again in a moment.");
            return Task::none();
        }
        if self.selected.as_deref() == Some(id.as_str()) && self.editor_dirty() {
            self.say("Finish saving this note first, then bring the old words back.");
            return Task::none();
        }
        self.saving = true;
        let dir = self.dir.clone();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = write_snapshot(&dir, Some(&id), &title, &body);
                    let _ = sender.send(result);
                });
                receiver
                    .await
                    .unwrap_or_else(|_| Err("Restore stopped before it finished.".to_owned()))
            },
            Message::Restored,
        )
    }

    fn finish_restore(
        &mut self,
        result: Result<(String, Vec<NoteSummary>), String>,
    ) -> Task<Message> {
        self.saving = false;
        match result {
            Ok((id, notes)) => {
                self.writes = self.writes.saturating_add(1);
                self.pending = true;
                if !self.install_latest() {
                    self.take_notes(notes);
                }
                self.refresh_deleted();
                self.show_note(&id);
                self.say("Restored.");
            }
            Err(err) => self.message = err,
        }
        Task::none()
    }

    /// Every version the open note has had, newest first, each to read or to make the note again.
    fn history_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let count = self.versions.len();
        let summary = format!(
            "{count} {}",
            if count == 1 { "version" } else { "versions" }
        );
        let head: Element<'_, Message> = if self.compact() {
            row![
                ghost_label("‹ Note", Message::ToggleHistory),
                space().width(Fill),
                text(summary).size(13).color(ink.muted),
            ]
            .align_y(iced::Alignment::Center)
            .into()
        } else {
            row![
                text("Version history").font(serif()).size(26).width(Fill),
                text(summary).size(13).color(ink.muted),
                ghost_label("Back to the note", Message::ToggleHistory),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .into()
        };
        let now = clock::now_ms();
        let mut list = column![].spacing(10).width(Fill);
        if self.versions.is_empty() {
            list = list.push(
                text("This note has no earlier versions.")
                    .size(14)
                    .color(ink.muted),
            );
        }
        for item in &self.versions {
            list = list.push(self.version_row(item, now));
        }
        column![head, vscroll(list).height(Fill).width(Fill)]
            .spacing(14)
            .into()
    }

    /// One version in the list: when and by whom, its first line, and what can be done with it.
    fn version_row(&self, item: &ambient_cli::NoteVersion, now: u64) -> Element<'_, Message> {
        let ink = self.ink();
        let title = if item.title.trim().is_empty() {
            "Untitled".to_owned()
        } else {
            item.title.clone()
        };
        let deleted = ambient_cli::note_is_deleted(&item.body);
        let (prose, _) = ambient_cli::split_note_tags(&item.body);
        let first = if deleted {
            "Deleted".to_owned()
        } else {
            prose
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("")
                .chars()
                .take(120)
                .collect()
        };
        let when = item.unix_ms.map_or_else(String::new, |at| {
            let found = clock::when(Some(at), &self.zone, now);
            format!("{} {}", found.day, found.time)
        });
        let mut who = when;
        if !item.writer.is_empty() {
            if !who.is_empty() {
                who.push_str(" · ");
            }
            who.push_str(&item.writer);
        }
        if item.current {
            who.push_str(" · now");
        }
        let mut actions = row![ghost_label(
            "Read",
            Message::ViewVersion(item.version.clone())
        )]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        if !item.current && !deleted {
            actions = actions.push(action_label(
                "Restore",
                Message::RestoreVersion(item.version.clone()),
            ));
        }
        container(
            row![
                column![
                    text(title).font(serif()).size(17),
                    text(first).size(13).color(ink.muted),
                    text(who).size(12).color(ink.muted),
                ]
                .spacing(2)
                .width(Fill),
                actions,
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center),
        )
        .padding(12)
        .width(Fill)
        .style(card_style)
        .into()
    }

    /// The notes that were deleted, each with its last words and a button to bring it back.
    fn deleted_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let count = self.deleted.len();
        let summary = format!(
            "{count} {}",
            if count == 1 {
                "deleted note"
            } else {
                "deleted notes"
            }
        );
        let head: Element<'_, Message> = if self.compact() {
            Self::detail_header(
                "‹ Notes",
                vec![text(summary).size(13).color(ink.muted).into()],
            )
        } else {
            row![
                text("Recently deleted").font(serif()).size(26).width(Fill),
                text(summary).size(13).color(ink.muted),
                ghost_label("Back to the note", Message::ToggleDeleted),
            ]
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .into()
        };
        let now = clock::now_ms();
        let mut list = column![].spacing(10).width(Fill);
        if self.deleted.is_empty() {
            list = list.push(text("Nothing has been deleted.").size(14).color(ink.muted));
        }
        for note in &self.deleted {
            let title = if note.title.trim().is_empty() {
                "Untitled".to_owned()
            } else {
                note.title.clone()
            };
            let (prose, _) = ambient_cli::split_note_tags(&note.body);
            let first = prose
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("");
            let preview: String = first.chars().take(120).collect();
            let when = note.deleted_at.map_or_else(String::new, |at| {
                let found = clock::when(Some(at), &self.zone, now);
                format!("Deleted {} {}", found.day, found.time)
            });
            list = list.push(
                container(
                    row![
                        column![
                            text(title).font(serif()).size(17),
                            text(preview).size(13).color(ink.muted),
                            text(when).size(12).color(ink.muted),
                        ]
                        .spacing(2)
                        .width(Fill),
                        action_label("Bring back", Message::RestoreNote(note.id.clone())),
                    ]
                    .spacing(12)
                    .align_y(iced::Alignment::Center),
                )
                .padding(12)
                .width(Fill)
                .style(card_style),
            );
        }
        column![head, vscroll(list).height(Fill).width(Fill)]
            .spacing(14)
            .into()
    }

    /// The Tasks note's words, for showing it over the Tasks tab.
    fn graph_pane(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let Some(data) = self.graph.clone() else {
            return space().into();
        };
        let (dots, lines) = (
            data.nodes.len(),
            data.edges.len()
                + data.group_edges.len()
                + data.from_groups.len()
                + data.group_pairs.len(),
        );
        let summary = format!(
            "{dots} {} · {lines} {}",
            if dots == 1 { "note" } else { "notes" },
            if lines == 1 { "link" } else { "links" },
        );
        let head: Element<'_, Message> = if self.compact() {
            Self::detail_header(
                "‹ Notes",
                vec![text(summary).size(13).color(ink.muted).into()],
            )
        } else {
            row![
                text(summary).size(13).color(ink.muted).width(Fill),
                ghost_label("Back to the note", Message::ToggleGraph),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into()
        };
        // One chip for each group, to look at it alone, and a way back to the whole.
        let mut tops: BTreeMap<String, String> = BTreeMap::new();
        for note in self.catalog.iter().filter(|note| !is_foundation_note(note)) {
            if let Some((key, shown)) = graph_top(note) {
                tops.entry(key).or_insert(shown);
            }
        }
        let chip = |label: String, key: Option<String>| {
            let on = self.graph_group == key;
            button(text(label).size(12))
                .padding([4.0, 8.0])
                .on_press(Message::GraphGroup(key))
                .style(list_row(on))
        };
        let mut chips = row![chip("All".to_owned(), None)]
            .spacing(6)
            .align_y(iced::Alignment::Center);
        for (key, shown) in tops {
            chips = chips.push(chip(shown, Some(key)));
        }
        let fit = (self.graph_cam != GraphCam::default())
            .then(|| ghost_label("Fit", Message::GraphCamera(GraphCam::default())));
        let mut bar = row![container(chips.wrap().vertical_spacing(4)).width(Fill)]
            .spacing(8)
            .align_y(iced::Alignment::Center);
        if let Some(fit) = fit {
            bar = bar.push(fit);
        }
        column![
            head,
            bar,
            text("Scroll to zoom. Drag the page to move it.")
                .size(11)
                .color(ink.muted),
            container(
                canvas::Canvas::new(GraphView {
                    cam: self.graph_cam,
                    data,
                    selected: self.selected.clone(),
                })
                .width(Fill)
                .height(Fill),
            )
            .padding(4)
            .width(Fill)
            .height(Fill)
            .style(card_style),
        ]
        .spacing(12)
        .into()
    }

    fn tasks_note_text(&self) -> Option<String> {
        let id = self
            .catalog
            .iter()
            .find(|note| is_tasks_note(note))
            .map(|note| note.id.clone())?;
        self.task_source(&id).map(|(body, _, _)| body)
    }

    fn tasks_note_card(&self) -> Element<'_, Message> {
        self.foundation_card(
            "The Tasks note",
            "Every task added here is a line in it. Check one in the list, not here.",
            self.tasks_note_text().unwrap_or_default(),
            Message::ToggleTasksNote,
            None,
        )
    }

    /// The Habits note's words, as it is now.
    fn habits_note_text(&self) -> Option<String> {
        let id = self.habits_note_id()?;
        self.task_source(&id).map(|(body, _, _)| body)
    }

    fn habits_note_card(&self) -> Element<'_, Message> {
        // Editing is in the note itself, which opens in the editor.
        let edit = self
            .habits_note_id()
            .map(|id| chain_edit(Message::ToggleHabitsNote, Message::OpenAt { id, line: 0 }));
        self.foundation_card(
            "The Habits note",
            "Every habit is a line in it. Check one off in the list, not here. To change a name or a schedule, edit the note.",
            self.habits_note_text().unwrap_or_default(),
            Message::ToggleHabitsNote,
            edit,
        )
    }

    /// A card over a tab, showing the note the tab keeps. `edit` is a message that opens it to
    /// be written in, for a note that is meant to be edited by hand.
    fn foundation_card(
        &self,
        title: &'static str,
        hint: &'static str,
        body: String,
        close: Message,
        edit: Option<Message>,
    ) -> Element<'_, Message> {
        let ink = self.ink();
        let shown = if body.trim().is_empty() {
            "Nothing in it yet.".to_owned()
        } else {
            body
        };
        let mut head = row![text(title).font(serif()).size(18), space().width(Fill)]
            .spacing(8)
            .align_y(iced::Alignment::Center);
        if let Some(edit) = edit {
            head = head.push(ghost_label("Edit in the note", edit));
        }
        head = head.push(ghost_label("Close", close));
        container(
            column![
                head,
                text(hint).size(12).color(ink.muted),
                vscroll(text(shown).size(14).width(Fill))
                    .height(Fill)
                    .width(Fill),
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(460)
        .height(360)
        .padding(16)
        .style(card_style)
        .into()
    }

    fn reading_chat(&self) -> bool {
        self.screen == Screen::Chat && self.sheet == Sheet::None && (!self.compact() || self.detail)
    }

    fn mark_open_chat(&mut self) {
        let Some(id) = self.chat_id.clone() else {
            return;
        };
        let Some(count) = self.chat_count.get(&id).copied() else {
            return;
        };
        if self.seen_count.get(&id).copied() == Some(count) {
            return;
        }
        self.seen_count.insert(id, count);
        self.persist_seen();
    }

    fn persist_seen(&mut self) {
        let rows: Vec<(String, usize)> = self
            .seen_count
            .iter()
            .map(|(id, count)| (id.clone(), *count))
            .collect();
        if let Err(err) = profile::store_seen(&self.dir, &rows) {
            self.message = err;
        }
    }

    fn show_note(&mut self, id: &str) {
        self.meta_menu = None;
        // The note being opened is not also beside.
        if self.reference.as_deref() == Some(id) {
            self.reference = None;
            self.beside = None;
        }
        self.leave_group_view();
        // A note outside the group takes the page away from the group written as one.
        if self.group_edit {
            let inside = self.tag.as_ref().is_some_and(|tag| {
                self.catalog
                    .iter()
                    .any(|note| note.id == id && in_group(&note.tags, tag))
            });
            if !inside {
                self.leave_group_edit();
            }
        }
        self.remember_place();
        self.history_open = false;
        self.deleted_open = false;
        self.graph_open = false;
        self.graph = None;
        self.older = None;
        self.version_wait = None;
        self.send_open = false;
        self.confirm_delete = false;
        if self.selected.as_deref() == Some(id) && self.editor_dirty() {
            self.screen = Screen::Notes;
            self.sheet = Sheet::None;
            return;
        }
        if self.selected.as_deref() != Some(id) {
            self.remember_unsaved();
            self.find_at = usize::MAX;
            self.swap_history(id);
        }
        let stash = self
            .unsaved
            .iter()
            .find(|(key, _, _)| key.as_deref() == Some(id))
            .map(|(_, title, body)| (title.clone(), body.clone()));
        let Some(book) = self.notebook.as_ref() else {
            return;
        };
        match book.show_held(id) {
            Ok(note) => {
                let draft = Draft::from_note(&note);
                self.selected = Some(id.to_owned());
                self.disk_title.clone_from(&draft.title);
                self.disk_body.clone_from(&draft.body);
                if let Some((title, body)) = stash {
                    self.title_text = title;
                    self.load_sealed(&body);
                    self.arm_pause();
                } else {
                    self.title_text.clone_from(&draft.title);
                    self.load_sealed(&draft.body);
                    self.disarm_pause();
                }
                self.conflicts = draft.conflicts;
                self.note_writer = note
                    .heads
                    .first()
                    .map(|head| head.writer.clone())
                    .unwrap_or_default();
                self.save_token = self.save_token.wrapping_add(1);
                self.screen = Screen::Notes;
                self.sheet = Sheet::None;
                self.detail = true;
                self.message.clear();
                self.reading = false;
                self.post_side();
                self.reset_proof();
                self.maybe_proof();
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    fn clear_editor(&mut self) {
        self.meta_menu = None;
        self.leave_group_view();
        self.leave_group_edit();
        self.older = None;
        self.version_wait = None;
        self.send_open = false;
        self.confirm_delete = false;
        self.remember_unsaved();
        self.find_at = usize::MAX;
        self.swap_history("");
        self.save_token = self.save_token.wrapping_add(1);
        let stash = self
            .unsaved
            .iter()
            .find(|(key, _, _)| key.is_none())
            .map(|(_, title, body)| (title.clone(), body.clone()));
        self.selected = None;
        self.disk_title.clear();
        self.disk_body.clear();
        self.conflicts.clear();
        self.note_writer.clear();
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.detail = true;
        self.reading = false;
        if let Some((title, body)) = stash {
            self.title_text = title;
            self.load_sealed(&body);
            self.arm_pause();
            self.reset_proof();
            self.maybe_proof();
            self.post_side();
            return;
        }
        self.title_text.clear();
        self.tags.clear();
        self.link.clear();
        self.refs.clear();
        self.synopsis.clear();
        self.is_list = false;
        self.status.clear();
        self.link_draft.clear();
        self.tag_draft.clear();
        self.body.load("");
        self.disarm_pause();
        self.message.clear();
        self.reset_proof();
        self.maybe_proof();
        self.post_side();
    }

    fn remember_unsaved(&mut self) {
        if !self.editor_dirty() {
            return;
        }
        let key = self.selected.clone();
        self.unsaved.retain(|(id, _, _)| id != &key);
        self.unsaved
            .push((key, self.title_text.clone(), self.stored_body()));
    }

    fn stored_body(&self) -> String {
        ambient_cli::join_meta(
            &self.body.text(),
            &ambient_cli::NoteMeta {
                tags: self.tags.clone(),
                link: self.link.clone(),
                refs: self.refs.clone(),
                synopsis: self.synopsis.clone(),
                status: self.status.clone(),
                entries: self.is_list,
            },
        )
    }

    fn load_sealed(&mut self, sealed: &str) {
        let (prose, meta) = ambient_cli::split_note_meta(sealed);
        self.tags = meta.tags;
        self.link = meta.link;
        self.refs = meta.refs;
        self.synopsis = meta.synopsis;
        self.status = meta.status;
        self.is_list = meta.entries;
        self.entry_hover = None;
        self.entry_draft = None;
        self.link_draft.clear();
        self.tag_draft.clear();
        self.body.load(&prose);
        self.refresh_entry_words();
    }

    fn editor_dirty(&self) -> bool {
        self.title_text != self.disk_title || self.stored_body() != self.disk_body
    }

    fn add_tag(&mut self) {
        let Some(tag) = clean_tag(&self.tag_draft) else {
            return;
        };
        if self.tags.iter().any(|have| have.eq_ignore_ascii_case(&tag)) {
            self.tag_draft.clear();
            return;
        }
        self.tags.push(tag);
        self.tag_draft.clear();
        self.arm_pause();
    }

    /// Notes and groups that fit what is typed in the link field, and are not linked already:
    /// the entry to keep, and the words to show. Those that start with it come first.
    fn link_options(&self) -> Vec<(String, String)> {
        let typed = self
            .link_draft
            .trim()
            .trim_start_matches('#')
            .to_lowercase();
        if typed.is_empty() || typed.contains("://") {
            return Vec::new();
        }
        let have = |entry: &str| {
            self.refs
                .iter()
                .any(|each| each.eq_ignore_ascii_case(entry))
        };
        let mut found: Vec<(bool, String, String)> = Vec::new();
        for note in &self.catalog {
            if is_foundation_note(note)
                || note.title.is_empty()
                || self.selected.as_deref() == Some(note.id.as_str())
                || have(&note.id)
                || !note.title.to_lowercase().contains(&typed)
            {
                continue;
            }
            found.push((
                note.title.to_lowercase().starts_with(&typed),
                note.id.clone(),
                note.title.clone(),
            ));
        }
        for path in self.group_paths() {
            let entry = format!("#{path}");
            if have(&entry) || !path.to_lowercase().contains(&typed) {
                continue;
            }
            found.push((
                path.to_lowercase().starts_with(&typed),
                entry,
                format!("# {path}"),
            ));
        }
        found.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
        });
        found
            .into_iter()
            .take(6)
            .map(|(_, entry, label)| (entry, label))
            .collect()
    }

    /// Link the note to a note or a group from the field at the top.
    fn add_ref(&mut self, entry: &str) {
        let Some(entry) = ambient_cli::clean_ref(entry) else {
            return;
        };
        if !self
            .refs
            .iter()
            .any(|have| have.eq_ignore_ascii_case(&entry))
        {
            self.refs.push(entry);
            self.arm_pause();
        }
        self.link_draft.clear();
    }

    /// What is typed in the link field and entered. A note's title or a group's path links to it.
    /// An address is kept as the note's one web link, and a bare one gets `https://`. Words that
    /// fit just one note or group link to it.
    fn set_link(&mut self) {
        let typed = self.link_draft.trim().to_owned();
        if typed.is_empty() {
            return;
        }
        let options = self.link_options();
        let exact = options
            .iter()
            .find(|(_, label)| {
                label
                    .trim_start_matches("# ")
                    .eq_ignore_ascii_case(typed.trim_start_matches('#').trim())
            })
            .cloned();
        if let Some((entry, _)) = exact {
            self.add_ref(&entry);
            return;
        }
        let address_like = typed.contains("://") || (typed.contains('.') && !typed.contains(' '));
        if !address_like {
            if let [(entry, _)] = options.as_slice() {
                self.add_ref(entry);
            } else {
                self.say("Pick a note or a group from the list, or write an https:// address.");
            }
            return;
        }
        // Only an address with no scheme at all is given one. `javascript:` and its kind are not.
        let address = if typed.contains(':') {
            typed
        } else {
            format!("https://{typed}")
        };
        let Some(address) = ambient_cli::clean_link(&address).filter(|a| files::link_ok(a)) else {
            self.say("That is not a link this window can keep. Use an https:// address.");
            return;
        };
        self.link = address;
        self.link_draft.clear();
        self.arm_pause();
    }

    /// What a link at the top of the note says: a note's title, or `# ` and a group's path.
    fn ref_label(&self, entry: &str) -> String {
        match entry.strip_prefix('#') {
            Some(path) => format!("# {}", path.trim()),
            None => self
                .catalog
                .iter()
                .find(|note| note.id == entry)
                .map_or_else(
                    || "A note that is gone".to_owned(),
                    |note| {
                        if note.title.is_empty() {
                            "Untitled".to_owned()
                        } else {
                            note.title.clone()
                        }
                    },
                ),
        }
    }

    fn remove_tag(&mut self, tag: &str) {
        let before = self.tags.len();
        self.tags.retain(|have| !have.eq_ignore_ascii_case(tag));
        if self.tags.len() != before {
            self.arm_pause();
        }
    }

    /// `2 links · 1 linked from`, under the tags, when the note has any. It opens the panel.
    fn link_counts(&self) -> Option<Element<'_, Message>> {
        let (out, back) = (self.links_to.len(), self.cached_backlinks.len());
        if out == 0 && back == 0 {
            return None;
        }
        let mut parts = Vec::new();
        if out > 0 {
            parts.push(format!("{out} {}", if out == 1 { "link" } else { "links" }));
        }
        if back > 0 {
            parts.push(format!("{back} linked from"));
        }
        Some(
            button(text(parts.join(" · ")).size(12).color(self.ink().muted))
                .padding(0)
                .on_press(Message::ShowLinks)
                .style(ghost_style)
                .into(),
        )
    }

    /// The tags and the links of a note, as two small buttons that open a dropdown each, so the bar
    /// stays small however many there are.
    fn meta_buttons(&self) -> Element<'_, Message> {
        row![
            self.meta_button(MetaMenu::Tags),
            self.meta_button(MetaMenu::Links),
            self.meta_button(MetaMenu::About)
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .into()
    }

    fn meta_button(&self, kind: MetaMenu) -> Element<'_, Message> {
        let (name, count) = match kind {
            MetaMenu::About => (
                "Synopsis",
                usize::from(!self.synopsis.trim().is_empty() || !self.status.is_empty()),
            ),
            MetaMenu::Tags => ("Tags", self.tags.len()),
            MetaMenu::Links => (
                "Links",
                self.refs.len() + usize::from(!self.link.is_empty()),
            ),
        };
        let open = self.meta_menu == Some(kind);
        let label = if count == 0 {
            name.to_owned()
        } else if kind == MetaMenu::About {
            format!("{name} ●")
        } else {
            format!("{name} · {count}")
        };
        let face = button(text(label).size(13))
            .padding([4, 10])
            .on_press(Message::ToggleMetaMenu(kind))
            .style(list_row(open));
        anchored(
            face,
            open.then(|| self.meta_card(kind)),
            Message::CloseMetaMenu,
        )
    }

    /// What is in a dropdown: the field, what fits what is typed, and what the note has. The
    /// pieces are always there, empty or not, so the field keeps its place and its caret as
    /// options come and go.
    fn meta_card(&self, kind: MetaMenu) -> Element<'_, Message> {
        let ink = self.ink();
        if kind == MetaMenu::About {
            return container(self.about_this_note("note-synopsis"))
                .padding(10)
                .width(300)
                .style(card_style)
                .into();
        }
        let (field, options, have) = match kind {
            MetaMenu::Tags => (
                text_input("Add a tag or group", &self.tag_draft)
                    .id(iced::widget::Id::new("note-tag"))
                    .on_input(Message::TagDraft)
                    .on_submit(Message::AddTag),
                self.tag_options(),
                self.tag_rows(),
            ),
            MetaMenu::Links | MetaMenu::About => (
                text_input("Add a note, a group, or an address", &self.link_draft)
                    .id(iced::widget::Id::new("note-link"))
                    .on_input(Message::LinkDraft)
                    .on_submit(Message::SetLink),
                self.link_option_rows(),
                self.link_rows(),
            ),
        };
        let empty = match kind {
            MetaMenu::Tags => "No tags. A tag with a slash is a group inside a group.",
            MetaMenu::Links | MetaMenu::About => {
                "No links. Link to a note, a group, or a web address."
            }
        };
        let have: Element<'_, Message> = if have.is_empty() {
            text(empty).size(12).color(ink.muted).into()
        } else {
            column(have).spacing(2).into()
        };
        container(
            column![
                field.padding([6, 8]).size(13).style(field_style),
                column(options).spacing(2),
                hairline(),
                have,
            ]
            .spacing(8),
        )
        .padding(10)
        .width(300)
        .style(card_style)
        .into()
    }

    /// A row in a dropdown that does one thing when pressed.
    fn drop_row(label: String, message: Message) -> Element<'static, Message> {
        button(text(label).size(13).width(Fill))
            .width(Fill)
            .padding([5, 8])
            .on_press(message)
            .style(list_row(false))
            .into()
    }

    /// A row for something the note has: its name, which opens it, and a cross that removes it.
    fn have_row(
        label: String,
        open: Option<Message>,
        remove: Message,
    ) -> Element<'static, Message> {
        let name = button(text(label).size(13).width(Fill))
            .width(Fill)
            .padding([5, 8])
            .style(list_row(false));
        let name = match open {
            Some(message) => name.on_press(message),
            None => name,
        };
        row![
            name,
            hover_label(
                button(text("×").size(13))
                    .padding([5, 8])
                    .on_press(remove)
                    .style(ghost_style),
                "Remove",
            ),
        ]
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// Tags that fit what is typed, as rows to press.
    fn tag_options(&self) -> Vec<Element<'_, Message>> {
        self.tag_suggestions()
            .into_iter()
            .map(|tag| Self::drop_row(tag.clone(), Message::PickSuggestion(tag)))
            .collect()
    }

    fn tag_rows(&self) -> Vec<Element<'_, Message>> {
        self.tags
            .iter()
            .map(|tag| Self::have_row(tag.clone(), None, Message::RemoveTag(tag.clone())))
            .collect()
    }

    /// Notes and groups that fit what is typed, and the web address if that is what it is.
    fn link_option_rows(&self) -> Vec<Element<'_, Message>> {
        let mut rows: Vec<Element<'_, Message>> = self
            .link_options()
            .into_iter()
            .map(|(entry, label)| Self::drop_row(label, Message::AddRef(entry)))
            .collect();
        let typed = self.link_draft.trim();
        if typed.contains("://") || (typed.contains('.') && !typed.contains(' ')) {
            rows.push(Self::drop_row(
                format!("Use {typed} as the web address"),
                Message::SetLink,
            ));
        }
        rows
    }

    fn link_rows(&self) -> Vec<Element<'_, Message>> {
        let mut rows: Vec<Element<'_, Message>> = self
            .refs
            .iter()
            .map(|entry| {
                Self::have_row(
                    self.ref_label(entry),
                    Some(Message::OpenRef(entry.clone())),
                    Message::RemoveRef(entry.clone()),
                )
            })
            .collect();
        if !self.link.is_empty() {
            rows.push(Self::have_row(
                format!("↗ {}", link_host(&self.link)),
                Some(Message::OpenNoteLink),
                Message::RemoveLink,
            ));
        }
        rows
    }

    /// Tags already used in other notes that fit what is typed, and are not on this note. Those
    /// that start with it come first, then those that contain it, then the most used.
    fn tag_suggestions(&self) -> Vec<String> {
        let typed = self.tag_draft.trim().trim_start_matches('#').to_lowercase();
        if typed.is_empty() {
            return Vec::new();
        }
        let mut counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for note in &self.catalog {
            for tag in &note.tags {
                let entry = counts
                    .entry(tag.to_lowercase())
                    .or_insert_with(|| (tag.clone(), 0));
                entry.1 = entry.1.saturating_add(1);
            }
        }
        let mut fits: Vec<(bool, usize, String)> = counts
            .into_iter()
            .filter(|(key, _)| {
                key.contains(typed.as_str())
                    && *key != typed
                    && !self.tags.iter().any(|have| have.to_lowercase() == *key)
            })
            .map(|(key, (shown, count))| (key.starts_with(typed.as_str()), count, shown))
            .collect();
        fits.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.cmp(&a.1))
                .then_with(|| a.2.to_lowercase().cmp(&b.2.to_lowercase()))
        });
        fits.into_iter().take(6).map(|(_, _, tag)| tag).collect()
    }

    fn post(&self, job: lane::Job) {
        let _ = self.lane.send(job);
    }

    fn post_side(&self) {
        self.post(lane::Job::Side(lane::OpenSnap {
            selected: self.selected.clone(),
            title: self.title_text.clone(),
            stored: self.stored_body(),
            unsaved: self.unsaved.clone(),
        }));
    }

    fn sync_watch(&self) {
        let id = if self.screen == Screen::Chat {
            self.chat_id.clone()
        } else {
            None
        };
        self.post(lane::Job::Watch(id));
    }

    fn apply_side(&mut self, side: lane::SideDone) {
        self.links_to = side.links_to;
        self.graph_edges = side.edges;
        self.group_edges = side.group_edges;
        self.group_out = side.group_out;
        self.group_pairs = side.group_pairs;
        self.refresh_beside();
        if self.group_edit {
            self.rebuild_group_quiet();
        }
        self.group_links_to = side.group_links_to;
        self.group_backlinks = side.group_backlinks;
        self.cached_backlinks = side.backlinks;
        self.known_links = Some(Arc::new(side.known));
        markdown::set_known_links(self.known_links.clone());
        self.refresh_graph();
    }

    /// The shape of the room the graph is drawn in, width over height.
    fn graph_aspect(&self) -> f32 {
        let width = if self.compact() {
            self.size.width
        } else {
            self.pane_inner() + 56.0
        };
        (width / (self.size.height - 120.0).max(200.0)).clamp(0.4, 2.5)
    }

    fn refresh_graph(&mut self) {
        if !self.graph_open {
            self.graph = None;
            return;
        }
        let one: Vec<NoteSummary> = self
            .graph_group
            .as_ref()
            .map(|key| {
                self.catalog
                    .iter()
                    .filter(|note| graph_top(note).is_some_and(|(have, _)| have == *key))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        // A group that is gone, because it was renamed or emptied, is no longer the one in view.
        if one.is_empty() {
            self.graph_group = None;
        }
        let shown: &[NoteSummary] = if self.graph_group.is_some() {
            &one
        } else {
            &self.catalog
        };
        let aspect = self.graph_aspect();
        self.graph = Some(Arc::new(build_graph_linked(
            shown,
            &self.graph_edges,
            &GroupLinks {
                to_group: &self.group_edges,
                from_group: &self.group_out,
                between: &self.group_pairs,
            },
            aspect,
        )));
    }

    fn install_latest(&mut self) -> bool {
        let Some((generation, book)) = lane::take_latest(self.book_gen) else {
            return false;
        };
        self.book_gen = generation;
        self.devices = book.devices_held().unwrap_or_default();
        if let Ok(notes) = book.list_held() {
            self.catalog = notes;
            self.refresh_entries();
            self.refresh_shown();
        }
        self.notebook = Some(book);
        true
    }

    fn apply_inbox(&mut self, rows: &[lane::ChatRow]) {
        self.chats = rows
            .iter()
            .map(|row| ambient_cli::ConversationSummary {
                id: row.id.clone(),
                label: row.label.clone(),
                other: row.other.clone(),
                members: row.members,
                started: row.started,
                others: row.others.clone(),
            })
            .collect();
        let known = self
            .chat_id
            .as_ref()
            .is_some_and(|id| self.chats.iter().any(|chat| &chat.id == id));
        if !known {
            self.chat_id = self.chats.first().map(|chat| chat.id.clone());
            if self.screen == Screen::Chat && self.chat_id.is_some() {
                self.post(lane::Job::Pull);
            }
        }
        self.chat_last.clear();
        self.chat_cited.clear();
        self.chat_texts.clear();
        let mut learned = false;
        for row in rows {
            for note in &row.cited {
                self.chat_cited
                    .entry(note.clone())
                    .or_default()
                    .push(row.id.clone());
            }
            self.chat_texts.insert(row.id.clone(), row.texts.clone());
            self.chat_count.insert(row.id.clone(), row.count);
            if let std::collections::btree_map::Entry::Vacant(slot) =
                self.seen_count.entry(row.id.clone())
            {
                slot.insert(row.count);
                learned = true;
            }
            if row.count > 0 {
                self.chat_last
                    .insert(row.id.clone(), (row.preview.clone(), row.time.clone()));
            }
        }
        if learned {
            self.persist_seen();
        }
        if self.reading_chat() {
            self.mark_open_chat();
        }
    }

    fn apply_lane(&mut self, done: lane::Done) {
        match done {
            lane::Done::Side(side) => self.apply_side(side),
            lane::Done::Chat { id, messages } => {
                if self.chat_id.as_deref() == Some(id.as_str()) {
                    let grew = messages.len() > self.chat.len();
                    self.chat = bubbles(messages);
                    if grew && !self.chat_follow {
                        self.chat_behind = true;
                    }
                    if self.reading_chat() {
                        self.mark_open_chat();
                    }
                }
            }
            lane::Done::Inbox(rows) => self.apply_inbox(&rows),
            lane::Done::Found {
                query,
                notes,
                chats,
            } => {
                if self.query == query {
                    self.search_lines = notes
                        .iter()
                        .map(|hit| (hit.note.id.clone(), hit.line.clone()))
                        .collect();
                    self.search_at = notes
                        .iter()
                        .filter(|hit| !hit.line.is_empty())
                        .map(|hit| (hit.note.id.clone(), hit.at))
                        .collect();
                    self.search_chats = chats;
                    self.search_hits = Some(notes.into_iter().map(|hit| hit.note).collect());
                    self.refresh_shown();
                }
            }
            lane::Done::Proof {
                text,
                warning,
                words,
            } => self.apply_proof(&text, warning, words),
            lane::Done::Version {
                id,
                title,
                body,
                current,
            } => self.apply_version(id, title, body, current),
            lane::Done::SendFailed { text, message } => {
                self.message = message;
                // A reaction that did not send is not put back as a draft.
                if self.draft_editor.text().trim().is_empty()
                    && !text.starts_with("%%ambient-react:")
                {
                    self.draft_editor = text_editor::Content::with_text(&text);
                }
            }
            lane::Done::Notice(text) => self.message = text,
            lane::Done::Synced {
                detail,
                failed,
                transport,
                pending,
                writes,
                notes,
                side,
            } => {
                self.syncing = false;
                if failed {
                    self.pending = true;
                    if transport {
                        self.net_up = false;
                        if self.net_mode == ambient_cli::NetMode::ThisComputer
                            && detail.contains("unreachable")
                            && !self.relay_ours
                        {
                            self.relay_ready = false;
                        }
                        "No relay answered.".clone_into(&mut self.sync_detail);
                    } else {
                        self.sync_detail = detail;
                    }
                    return;
                }
                self.net_up = true;
                self.sync_detail = detail.clone();
                self.pending = pending || self.writes != writes;
                let installed = self.install_latest();
                if content_arrived(&detail) {
                    if !installed {
                        self.catalog = notes;
                        self.refresh_entries();
                        self.refresh_shown();
                    }
                    if self.screen == Screen::Tasks {
                        self.rebuild_tasks();
                    }
                    self.apply_side(side);
                    self.refresh_open_note();
                }
            }
        }
    }

    fn apply_proof(&mut self, text: &str, warning: Option<String>, words: BTreeSet<String>) {
        if self.body.text() != text {
            return;
        }
        self.proof_warning = warning.unwrap_or_default();
        self.misspellings = Arc::new(words);
        markdown::set_misspellings(Arc::clone(&self.misspellings));
    }

    fn apply_version(&mut self, id: String, title: String, body: String, current: bool) {
        if self.version_wait.as_deref() != Some(id.as_str()) {
            return;
        }
        self.version_wait = None;
        if current {
            self.older = None;
            self.show_note(&id);
            return;
        }
        self.older = Some(OlderNote { id, title, body });
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.detail = true;
        self.reading = false;
    }

    fn note_named(&self, title: &str) -> Option<(String, String)> {
        let title = title.trim();
        if title.is_empty() || markdown::is_note_id(title) {
            return None;
        }
        self.catalog.iter().find_map(|note| {
            note.title
                .eq_ignore_ascii_case(title)
                .then(|| (note.id.clone(), note.title.clone()))
        })
    }

    fn complete_link(&mut self, id: &str, version: Option<&str>) -> Task<Message> {
        let Some(title) = self
            .catalog
            .iter()
            .find(|note| note.id == id)
            .map(|note| note.title.clone())
        else {
            return Task::none();
        };
        let text = self.body.text();
        let caret = self.body.caret_byte();
        let Some((start, _)) = markdown::open_wiki(&text, caret) else {
            return Task::none();
        };
        let label = title.replace(['|', '[', ']'], "");
        let insert = match version {
            Some(version) => format!("[[{id}@{version}|{label}]]"),
            None => format!("[[{id}|{label}]]"),
        };
        let mut next = String::new();
        next.push_str(text.get(..start).unwrap_or(""));
        next.push_str(&insert);
        next.push_str(text.get(caret..).unwrap_or(""));
        let at = start.saturating_add(insert.len());
        self.revise(Burst::Break, |app| {
            app.body.load(&next);
            app.body.place_byte(at);
            true
        });
        self.note_follow(false)
    }

    fn maybe_proof(&mut self) {
        if self.reading || self.older.is_some() {
            return;
        }
        let text = self.body.text();
        if text == self.proof_body {
            return;
        }
        self.proof_body.clone_from(&text);
        self.post(lane::Job::Proof(text));
    }

    fn reset_proof(&mut self) {
        self.proof_body.clear();
        self.proof_warning.clear();
        self.misspellings = Arc::new(BTreeSet::new());
        markdown::set_misspellings(Arc::clone(&self.misspellings));
    }

    fn close_version(&mut self) {
        let id = self.older.as_ref().map(|note| note.id.clone());
        self.older = None;
        if let Some(id) = id {
            self.show_note(&id);
        }
    }

    fn older_page(&self, older: &OlderNote) -> Element<'_, Message> {
        let ink = self.ink();
        let title = if older.title.is_empty() {
            "Untitled".to_owned()
        } else {
            older.title.clone()
        };
        let page = column![
            text("This is an older version.").size(13).color(ink.muted),
            row![
                ghost_label("Current note", Message::CloseVersion),
                action_label("Restore this version", Message::RestoreOlder),
            ]
            .spacing(8),
            text(title)
                .font(serif())
                .size(if self.compact() { 32.0 } else { 36.0 }),
            vscroll(text(older.body.clone()).size(16)).height(Fill),
        ]
        .spacing(12)
        .width(Fill)
        .height(Fill);
        self.writing_frame(page)
    }

    /// Every group a note is in, and every group that holds it, by path as written. A group once.
    fn group_paths(&self) -> Vec<String> {
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for note in &self.catalog {
            for tag in &note.tags {
                let parts = tag_path(tag);
                for end in 1..=parts.len() {
                    let path = parts.get(..end).unwrap_or(&[]);
                    seen.entry(group_key(path))
                        .or_insert_with(|| path.join("/"));
                }
            }
        }
        seen.into_values().collect()
    }

    /// A task made of a chat message: its first line, kept as written. A day or a priority in the
    /// words is not read out of them, since they were not typed as a task.
    fn task_from_message(&mut self, words: &str) -> Task<Message> {
        let first = words
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("");
        let first: String = first.chars().take(200).collect();
        if first.is_empty() {
            self.say("There is nothing in that message to make a task of.");
            return Task::none();
        }
        let held_draft = std::mem::replace(&mut self.task_draft, first);
        let held_due = std::mem::take(&mut self.new_due);
        let held_cite = self.task_cite.take();
        let held_literal = std::mem::replace(&mut self.quick_literal, true);
        let follow = self.add_loose_task();
        self.quick_literal = held_literal;
        let failed = !self.task_draft.is_empty();
        self.task_draft = held_draft;
        self.new_due = held_due;
        self.task_cite = held_cite;
        if !failed {
            self.say("Added to your tasks.");
        }
        follow
    }

    /// The words of a chat message in the open note, as a quotation of their own, at the caret.
    fn quote_into_note(&mut self, words: &str) -> Task<Message> {
        if !self.editing_note() && self.selected.is_none() {
            self.say("Open a note first.");
            return Task::none();
        }
        let mut quote = String::new();
        for line in words.trim().lines() {
            quote.push_str("> ");
            quote.push_str(line);
            quote.push('\n');
        }
        if quote.is_empty() {
            return Task::none();
        }
        let text = self.body.text();
        let caret = self.body.caret_byte().min(text.len());
        let mut next = String::new();
        next.push_str(text.get(..caret).unwrap_or(""));
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&quote);
        let at = next.len();
        next.push_str(text.get(caret..).unwrap_or(""));
        self.revise(Burst::Break, |app| {
            app.body.load(&next);
            app.body.place_byte(at);
            true
        });
        self.say("Added to the open note.");
        self.note_follow(false)
    }

    /// A group's own note, in the editor. It is made the first time it is asked for, and is not in
    /// the list of notes. What is written in it, and what it links to, is the group's.
    fn view_group_note(&mut self, path: &str) -> Task<Message> {
        let key = group_key(&tag_path(path));
        if !self
            .group_paths()
            .iter()
            .any(|have| group_key(&tag_path(have)) == key)
        {
            self.say("No group with that name.");
            return Task::none();
        }
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.graph_open = false;
        self.graph = None;
        self.deleted_open = false;
        self.history_open = false;
        let title = group_note_title(&key);
        let held = self
            .catalog
            .iter()
            .find(|note| note.title == title && !note.conflict)
            .map(|note| note.id.clone());
        if let Some(id) = held {
            self.show_note(&id);
            return focus_named("note-body");
        }
        self.clear_editor();
        self.title_text = title;
        self.load_sealed("");
        let follow = self.start_save(true);
        Task::batch([follow, focus_named("note-body")])
    }

    /// How many open tasks are written in notes of a group, or of a group inside it.
    fn open_tasks_in_group(&self, key: &str) -> usize {
        self.tasks
            .iter()
            .filter(|task| !task.done)
            .filter(|task| {
                self.catalog
                    .iter()
                    .find(|note| note.id == task.note_id)
                    .is_some_and(|note| in_group(&note.tags, key))
            })
            .count()
    }

    /// Show one group in the notes list, from a link to it.
    fn open_group(&mut self, key: &str) {
        if !self
            .group_paths()
            .iter()
            .any(|path| group_key(&tag_path(path)) == key)
        {
            self.say("No group with that name.");
            return;
        }
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.graph_open = false;
        self.graph = None;
        self.tag = Some(key.to_owned());
        self.refresh_shown();
    }

    /// Finish the open `[[` as a link to a group.
    fn complete_group_link(&mut self, path: &str) -> Task<Message> {
        let text = self.body.text();
        let caret = self.body.caret_byte();
        let Some((start, _)) = markdown::open_wiki(&text, caret) else {
            return Task::none();
        };
        let path = path.replace(['|', '[', ']', '#'], "");
        let insert = format!("[[#{path}]]");
        let mut next = String::new();
        next.push_str(text.get(..start).unwrap_or(""));
        next.push_str(&insert);
        next.push_str(text.get(caret..).unwrap_or(""));
        let at = start.saturating_add(insert.len());
        self.revise(Burst::Break, |app| {
            app.body.load(&next);
            app.body.place_byte(at);
            true
        });
        self.note_follow(false)
    }

    /// Put `[[#` at the caret, so the groups to link to are offered.
    fn start_group_link(&mut self) -> Task<Message> {
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        let text = self.body.text();
        let caret = self.body.caret_byte().min(text.len());
        let mut next = String::new();
        next.push_str(text.get(..caret).unwrap_or(""));
        next.push_str("[[#");
        next.push_str(text.get(caret..).unwrap_or(""));
        self.revise(Burst::Break, |app| {
            app.body.load(&next);
            app.body.place_byte(caret.saturating_add(3));
            true
        });
        self.note_follow(true)
    }

    fn open_note_link(&mut self, name: &str, version: Option<&str>) {
        if let Some(path) = name.strip_prefix('#') {
            self.open_group(&group_key(&tag_path(path)));
            return;
        }
        let id = if markdown::is_note_id(name) {
            self.catalog
                .iter()
                .find(|note| note.id == name)
                .map(|note| note.id.clone())
        } else {
            self.catalog
                .iter()
                .find(|note| !note.title.is_empty() && note.title.eq_ignore_ascii_case(name))
                .map(|note| note.id.clone())
        };
        let Some(id) = id else {
            if markdown::is_note_id(name) {
                self.say("That note is gone.");
            } else {
                self.say("No note with that name.");
            }
            return;
        };
        let Some(version) = version else {
            self.show_note(&id);
            return;
        };
        if self
            .catalog
            .iter()
            .any(|note| note.id == id && note.version == version)
        {
            self.show_note(&id);
            return;
        }
        self.post(lane::Job::Version {
            id: id.clone(),
            version: version.to_owned(),
        });
        self.version_wait = Some(id);
    }

    fn pick_cite(&mut self, id: &str, task: bool) {
        let Some(note) = self.catalog.iter().find(|note| note.id == id) else {
            return;
        };
        let chosen = (note.id.clone(), note.title.clone());
        if task {
            self.task_cite = Some(chosen);
            self.task_cite_open = false;
        } else {
            self.chat_cite = Some(chosen);
            self.cite_open = false;
            self.add_menu_open = false;
        }
    }

    fn cite_menu(&self, task: bool) -> Element<'_, Message> {
        container(self.cite_list(task))
            .padding(6)
            .width(280)
            .style(card_style)
            .into()
    }

    /// The notes that can be cited, a row each, with nothing around them.
    fn cite_list(&self, task: bool) -> Element<'_, Message> {
        let ink = self.ink();
        let mut notes: Vec<_> = self
            .catalog
            .iter()
            .filter(|note| !note.title.is_empty())
            .collect();
        notes.sort_by(|left, right| left.title.cmp(&right.title));
        notes.truncate(8);
        if notes.is_empty() {
            return text("No notes to cite.").size(12).color(ink.muted).into();
        }
        let mut list = column![].spacing(2).width(Fill);
        for note in notes {
            let id = note.id.clone();
            list = list.push(
                button(text(note.title.clone()).size(14).width(Fill))
                    .width(Fill)
                    .padding([4, 8])
                    .on_press(if task {
                        Message::PickTaskCite(id)
                    } else {
                        Message::PickChatCite(id)
                    })
                    .style(list_row(false)),
            );
        }
        list.into()
    }

    fn link_menu(&self, query: &str) -> Element<'_, Message> {
        let ink = self.ink();
        let typed = query.trim().to_lowercase();
        // `#` starts a link to a group, and then only groups are offered.
        let groups_only = typed.starts_with('#');
        let needle = typed.trim_start_matches('#').trim().to_owned();
        let mut group_rows: Vec<String> = self
            .group_paths()
            .into_iter()
            .filter(|path| needle.is_empty() || path.to_lowercase().contains(&needle))
            .collect();
        group_rows.sort_by_key(|path| {
            (
                !path.to_lowercase().starts_with(&needle),
                path.to_lowercase(),
            )
        });
        group_rows.truncate(6);
        let mut matches: Vec<&NoteSummary> = self
            .catalog
            .iter()
            .filter(|note| {
                !groups_only
                    && !is_foundation_note(note)
                    && !note.title.is_empty()
                    && (needle.is_empty() || note.title.to_lowercase().contains(&needle))
                    && self.selected.as_deref() != Some(note.id.as_str())
            })
            .take(6)
            .collect();
        matches.sort_by(|left, right| {
            let left_rank = left.title.to_lowercase().starts_with(&needle);
            let right_rank = right.title.to_lowercase().starts_with(&needle);
            right_rank
                .cmp(&left_rank)
                .then_with(|| left.title.cmp(&right.title))
        });
        if matches.is_empty() && group_rows.is_empty() {
            return container(
                text(
                    "No note or group with that name yet. Close the link and it stays unresolved.",
                )
                .size(12)
                .color(ink.muted),
            )
            .padding(10)
            .width(280)
            .style(card_style)
            .into();
        }
        let mut list = column![].spacing(2).width(Fill);
        for note in matches {
            let id = note.id.clone();
            let version = note.version.clone();
            let mut line = row![
                button(text(note.title.clone()).size(14).width(Fill))
                    .width(Fill)
                    .padding([4, 8])
                    .on_press(Message::CompleteLink(id.clone()))
                    .style(list_row(false))
            ]
            .spacing(4)
            .align_y(iced::Alignment::Center);
            if !note.conflict && markdown::is_note_id(&version) {
                line = line.push(
                    button(text("version").size(12))
                        .padding([4, 8])
                        .on_press(Message::CompleteVersion { id, version })
                        .style(ghost_style),
                );
            }
            list = list.push(line);
        }
        if !group_rows.is_empty() {
            list = list.push(text("GROUPS").size(11).color(ink.muted));
        }
        for path in group_rows {
            list = list.push(
                button(text(path.clone()).size(14).width(Fill))
                    .width(Fill)
                    .padding([4, 8])
                    .on_press(Message::CompleteGroupLink(path))
                    .style(list_row(false)),
            );
        }
        container(list)
            .padding(6)
            .width(280)
            .style(card_style)
            .into()
    }

    fn ink(&self) -> Ink {
        Ink::from_dark(self.is_dark())
    }

    fn is_dark(&self) -> bool {
        match self.appearance {
            profile::Appearance::Light => false,
            profile::Appearance::Dark => true,
            profile::Appearance::System => self.system_dark,
        }
    }

    fn arm_pause(&mut self) {
        self.edited_at = Some(Instant::now());
        self.pause_token = self.pause_token.wrapping_add(1);
        self.pause_armed = true;
    }

    fn disarm_pause(&mut self) {
        self.edited_at = None;
        self.pause_armed = false;
        self.pause_token = self.pause_token.wrapping_add(1);
    }

    fn arm_search(&mut self) {
        self.search_token = self.search_token.wrapping_add(1);
        self.search_armed = true;
    }

    fn disarm_search(&mut self) {
        self.search_armed = false;
        self.search_token = self.search_token.wrapping_add(1);
    }

    fn start_save(&mut self, force: bool) -> Task<Message> {
        if self.notebook.is_none() || !self.editor_dirty() {
            return Task::none();
        }
        if self.saving {
            self.save_again = true;
            return Task::none();
        }
        if !force
            && self
                .edited_at
                .is_none_or(|at| at.elapsed() < Duration::from_millis(700))
        {
            return Task::none();
        }
        self.maybe_proof();
        self.post_side();
        self.saving = true;
        self.save_again = false;
        let token = self.save_token;
        save_task(
            self.dir.clone(),
            self.selected.clone(),
            self.title_text.clone(),
            self.stored_body(),
            token,
        )
    }

    fn begin_sync(&mut self) -> Task<Message> {
        if self.notebook.is_none()
            || self.syncing
            || (self.net_mode == ambient_cli::NetMode::ThisComputer && !self.relay_ready)
        {
            return Task::none();
        }
        self.syncing = true;
        self.post(lane::Job::Sync {
            writes: self.writes,
        });
        Task::none()
    }

    fn refresh_open_note(&mut self) {
        if self.editor_dirty() {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        let Some(book) = self.notebook.as_ref() else {
            return;
        };
        let Ok(note) = book.show_held(&id) else {
            return;
        };
        let draft = Draft::from_note(&note);
        let writer = note
            .heads
            .first()
            .map(|head| head.writer.clone())
            .unwrap_or_default();
        if draft.title == self.disk_title
            && draft.body == self.disk_body
            && draft.conflicts == self.conflicts
        {
            self.note_writer = writer;
            return;
        }
        self.note_writer = writer;
        self.conflicts = draft.conflicts;
        self.disk_title.clone_from(&draft.title);
        self.disk_body.clone_from(&draft.body);
        self.title_text.clone_from(&draft.title);
        self.load_sealed(&draft.body);
        self.disarm_pause();
        self.post_side();
    }

    fn compact(&self) -> bool {
        self.size.width < 720.0
    }

    /// Whether the panel on the right can sit beside the page. There is room for it, and for the
    /// list, and for a page worth writing on, from this wide. Narrower, it comes in over the page
    /// as a sheet, so it never squeezes the writing.
    fn side_by_side_context(&self) -> bool {
        !self.compact() && self.size.width >= 1020.0
    }

    fn side_width(&self) -> f32 {
        if self.size.width < 1040.0 {
            210.0
        } else {
            280.0
        }
    }

    /// Width of the middle pane, inside its padding. The list and the group panel take their share first.
    fn pane_inner(&self) -> f32 {
        if self.compact() {
            return (self.size.width - self.gutter_x() * 2.0).max(160.0);
        }
        let mut chrome = self.gutter_x() * 2.0 + 28.0;
        if self.show_list {
            chrome += self.side_width() + 1.0;
        }
        if self.context_room() {
            chrome += 28.0;
            if self.show_context && self.side_by_side_context() {
                chrome += CONTEXT_WIDTH + 1.0;
            }
        }
        (self.size.width - chrome).max(160.0)
    }

    /// The writing column. It grows with the middle pane, and stops at a readable measure.
    fn writing_column(&self) -> f32 {
        // Beside another note the writing has a half of the page.
        let room = if self.split_open() {
            (self.pane_inner() - split_view::SPLIT_GAP) / 2.0
        } else {
            self.pane_inner()
        };
        room.min(self.writing.width.px())
    }

    /// Where a paragraph wraps. A little inside the column, so the scrollbar is not the margin.
    fn writing_width(&self) -> f32 {
        (self.writing_column() - 8.0).max(120.0)
    }

    fn gutter(&self) -> f32 {
        if self.compact() { 12.0 } else { 22.0 }
    }

    /// Whether things move: the person's choice, or the computer's when they left it to it.
    fn animates(&self) -> bool {
        match self.motion {
            profile::Motion::On => true,
            profile::Motion::Off => false,
            profile::Motion::System => !self.system_still,
        }
    }

    /// With motion off, whatever was set to slide is already where it is going.
    fn settle_slides(&mut self) {
        if !self.animates() {
            self.slide_bar.jump(self.slide_bar.open);
            self.slide_panels.jump(self.slide_panels.open);
        }
    }

    /// How much of the veil over a page that has just changed is left, 1 to 0, or `None` once it
    /// has faded.
    fn veil(&self) -> Option<f32> {
        let t = self.fade?.elapsed().as_secs_f32() / FADE.as_secs_f32();
        (t < 1.0).then_some(0.8 * (1.0 - t) * (1.0 - t))
    }

    fn gutter_x(&self) -> f32 {
        if self.compact() {
            12.0
        } else if self.size.width < 1000.0 {
            20.0
        } else {
            32.0
        }
    }

    /// Writing with nothing else in view. Only in the wide layout, and only for a note being
    /// written, not a book being read or an older version.
    /// How much of the side panels is in view, 0 to 1. In focus they are away. Leaving focus,
    /// or turning on a layout where focus does not apply, brings them back.
    fn panel_shown(&self) -> f32 {
        if self.focused() || self.slide_panels.moving() {
            self.slide_panels.shown()
        } else {
            1.0
        }
    }

    fn focused(&self) -> bool {
        self.focus
            && self.editing_note()
            && !self.compact()
            && !self.reading
            && self.older.is_none()
    }

    fn editing_note(&self) -> bool {
        self.sheet == Sheet::None
            && self.screen == Screen::Notes
            && (!self.compact() || self.detail)
    }

    fn chat_inner(&self) -> f32 {
        let chrome = if self.compact() {
            self.gutter_x() * 2.0
        } else {
            let side = if self.show_list {
                self.side_width() + 1.0
            } else {
                0.0
            };
            side + self.gutter_x() * 2.0
        };
        (self.size.width - chrome).max(120.0)
    }

    fn bubble_width(&self) -> f32 {
        let inner = self.chat_inner();
        (inner - 36.0).clamp(96.0, 460.0)
    }

    /// The formatting bar. In focus it slides down from the top edge of the page, or away.
    fn format_slot(&self) -> Element<'static, Message> {
        if !self.focused() {
            return Self::format_bar(self.insert_open);
        }
        let shown = self.slide_bar.shown();
        if shown <= 0.0 {
            return space().height(0).into();
        }
        if shown >= 1.0 {
            return Self::format_bar(self.insert_open);
        }
        // The bar is kept against the bottom of a box that grows, so it comes down into view.
        // It is clipped, and it is only in the tree while it is partly or fully shown.
        container(Self::format_bar(self.insert_open))
            .width(Fill)
            .height(FORMAT_BAR * shown)
            .align_y(iced::alignment::Vertical::Bottom)
            .clip(true)
            .into()
    }

    fn format_bar(insert_open: bool) -> Element<'static, Message> {
        let mut bar = row![
            format_caption("Word"),
            format_button("B", "Bold", FormatKind::Bold),
            format_button("I", "Italic", FormatKind::Italic),
            format_button("S", "Strike", FormatKind::Strike),
            format_button("==", "Highlight", FormatKind::Highlight),
            format_button("</>", "Code", FormatKind::Code),
            space().width(14),
            format_caption("Line"),
            format_button("H", "Heading", FormatKind::Heading),
            format_button("List", "List", FormatKind::List),
            format_button("Task", "Task", FormatKind::Task),
            format_button("Quote", "Quote", FormatKind::Quote),
            space().width(14),
            pill_button(
                "Insert",
                if insert_open {
                    "Hide inserts"
                } else {
                    "Insert"
                },
                Message::ToggleInsert,
            ),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .padding([2, 0]);
        if insert_open {
            bar = bar.push(format_button("Link", "Link", FormatKind::Link));
            bar = bar.push(format_button("[[]]", "Link a note", FormatKind::Wiki));
            bar = bar.push(format_button("Image", "Image", FormatKind::Image));
            bar = bar.push(format_button("Table", "Table", FormatKind::Table));
            bar = bar.push(format_button("—", "Rule", FormatKind::Rule));
            bar = bar.push(format_button("Callout", "Callout", FormatKind::Callout));
            bar = bar.push(format_button("```", "Code block", FormatKind::CodeBlock));
        }
        hscroll(bar).width(Fill).into()
    }

    fn bottom_bar(&self) -> Element<'_, Message> {
        let mut bar = column![].width(Fill);
        if self.editing_note() {
            bar = bar
                .push(Self::format_bar(self.insert_open))
                .push(hairline());
        }
        let tasks_name = self.tasks_tab();
        let chat_name = self.chat_tab();
        let mut nav = row![
            segment(
                "Notes",
                self.screen == Screen::Notes && self.sheet == Sheet::None,
                Message::ShowNotes,
            ),
            segment(
                &tasks_name,
                self.screen == Screen::Tasks && self.sheet == Sheet::None,
                Message::ShowTasks,
            ),
            segment(
                &chat_name,
                self.screen == Screen::Chat && self.sheet == Sheet::None,
                Message::ShowChat,
            ),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .width(Fill);
        if self.notebook.is_some() && !self.editor_dirty() {
            nav = nav.push(text("✓").size(18).color(Color::from_rgb8(46, 140, 96)));
        }
        nav = nav.push(icon_button(
            gear_handle(self.is_dark()),
            Message::ShowSettings,
        ));
        nav = nav.push(icon_button(
            mode_handle(self.is_dark()),
            Message::ToggleTheme,
        ));
        nav = nav.push(anchored(
            icon_button(globe_handle(self.globe_color()), Message::ToggleSyncPop),
            self.sync_open.then(|| self.sync_card()),
            Message::ToggleSyncPop,
        ));
        bar = bar.push(container(nav).padding([6, 8]).width(Fill));
        bar.into()
    }

    fn compact_title(&self) -> Element<'_, Message> {
        let ink = self.ink();
        row![
            text("Aerodash").font(serif()).size(20),
            text(self.message.as_str())
                .size(12)
                .color(ink.muted)
                .width(Fill),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .padding([8, 12])
        .into()
    }

    fn compact_body(&self) -> Element<'_, Message> {
        let body = match self.sheet {
            Sheet::Invite => self.invite_sheet(),
            Sheet::Settings => self.settings_sheet(),
            // Every tab is the same two steps on a narrow window: its list, then the thing chosen
            // from it, with a way back at the top of the second.
            Sheet::None if self.screen == Screen::Tasks && !self.detail => self.task_browser(),
            Sheet::None if self.screen == Screen::Tasks => self.tasks_pane(),
            Sheet::None if self.screen == Screen::Chat && !self.detail => self.chat_browser(),
            Sheet::None if self.screen == Screen::Chat => self.chat_pane(),
            Sheet::None if self.preview.is_some() && self.detail => self.preview_pane(),
            Sheet::None if self.group_view.is_some() && self.detail => self.group_pane(),
            Sheet::None if self.graph_open && self.detail => self.graph_pane(),
            Sheet::None if self.deleted_open && self.detail => self.deleted_pane(),
            Sheet::None if self.history_open && self.detail => self.history_pane(),
            Sheet::None if !self.detail => self.note_browser(),
            Sheet::None => self.notes_pane(),
        };
        container(body)
            .padding([self.gutter(), self.gutter_x()])
            .width(Fill)
            .height(Fill)
            .into()
    }

    /// The list at the top of a detail screen on a narrow window: the way back, named for the list,
    /// and what else goes with it.
    fn detail_header<'a>(
        back: &'static str,
        trailing: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let mut head = row![ghost_label(back, Message::BackToList), space().width(Fill)]
            .spacing(4)
            .align_y(iced::Alignment::Center);
        for item in trailing {
            head = head.push(item);
        }
        head.into()
    }

    /// The Tasks tab's list on a narrow window: the ways to look at the tasks, which the panel on
    /// the left is on a wide one.
    fn task_browser(&self) -> Element<'_, Message> {
        column![
            self.task_modes(),
            vscroll(self.task_side()).height(Fill).width(Fill)
        ]
        .spacing(10)
        .height(Fill)
        .width(Fill)
        .into()
    }

    fn note_browser(&self) -> Element<'_, Message> {
        self.note_index()
    }

    fn chat_browser(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut side = column![action_fill("Invite", Message::ShowInvite)]
            .spacing(8)
            .width(Fill);
        if self.chats.is_empty() {
            side = side.push(text("No conversations yet.").size(13).color(ink.muted));
        }
        for chat in &self.chats {
            let selected = self.chat_id.as_deref() == Some(chat.id.as_str());
            let (preview, time) = self.chat_last.get(&chat.id).cloned().unwrap_or_default();
            side = side.push(chat_row(
                &self.chat_name(chat),
                &self.who_line(chat),
                &preview,
                &time,
                &chat.id,
                selected,
                self.chat_is_new(&chat.id),
            ));
        }
        side.into()
    }

    fn note_media(&self) -> Element<'_, Message> {
        let found = files::note_media(&self.dir, &self.body.text());
        if found.is_empty() {
            return space().height(0).into();
        }
        let mut row = row![].spacing(8);
        for item in found {
            match item {
                files::NoteMedia::Picture(path) => {
                    // Pressing a picture opens it in the program the system uses for pictures.
                    row = row.push(
                        button(
                            iced_image::Image::new(iced_image::Handle::from_path(path.clone()))
                                .content_fit(iced::ContentFit::Contain)
                                .height(140)
                                .width(180),
                        )
                        .padding(0)
                        .on_press(Message::OpenPath(path))
                        .style(ghost_style),
                    );
                }
                files::NoteMedia::Video(path, name) => {
                    row = row.push(ghost_label_owned(
                        format!("Video · {name}"),
                        Message::OpenPath(path),
                    ));
                }
                files::NoteMedia::File(path, name) => {
                    row = row.push(ghost_label_owned(name, Message::OpenPath(path)));
                }
            }
        }
        hscroll(row).height(156).into()
    }

    /// The reactions on a message, as small chips under it. Pressing one gives the same, or takes
    /// yours back.
    fn reaction_chips(line: &ChatBubble) -> Element<'static, Message> {
        let mut chips = row![].spacing(4);
        for reaction in &line.reactions {
            let label = if reaction.count > 1 {
                format!("{} {}", reaction.mark, reaction.count)
            } else {
                reaction.mark.clone()
            };
            chips = chips.push(hover_label(
                button(text(label).size(12))
                    .padding([1, 7])
                    .on_press(Message::React {
                        id: line.id.clone(),
                        mark: reaction.mark.clone(),
                        on: !reaction.mine,
                    })
                    .style(list_row(reaction.mine)),
                if reaction.mine {
                    "Take your reaction back"
                } else {
                    "React the same"
                },
            ));
        }
        chips.into()
    }

    fn chat_bubble(
        &self,
        line: &ChatBubble,
        width: f32,
        show_who: bool,
        show_time: bool,
    ) -> Element<'static, Message> {
        let ink = self.ink();
        let copy_text = line.text.clone();
        let words = line.text.clone();
        let when = line.time.clone();
        let mine = line.mine;
        let conv = self.chat_id.clone().unwrap_or_default();
        let parts = files::pieces(&self.dir, &conv, &words);
        let mut body = column![].spacing(6);
        if parts.is_empty() {
            body = body.push(chat_words(words));
        }
        for part in parts {
            match part {
                files::Piece::Text(words) => {
                    body = body.push(chat_words(words));
                }
                files::Piece::Picture { name, path } => {
                    if let Some(path) = path {
                        body = body.push(
                            iced_image::Image::new(iced_image::Handle::from_path(path))
                                .content_fit(iced::ContentFit::Contain)
                                .width((width - 28.0).max(64.0))
                                .height(180),
                        );
                    } else {
                        body = body.push(
                            text(format!("{name} · not on this computer"))
                                .size(13)
                                .color(if mine { ink.on_accent } else { ink.text }),
                        );
                    }
                }
                files::Piece::Video { name, path } => {
                    body = body.push(file_chip(&name, path, true, mine));
                }
                files::Piece::File { name, path } => {
                    body = body.push(file_chip(&name, path, false, mine));
                }
            }
        }
        let time_color = if mine {
            Color {
                a: 0.72,
                ..ink.on_accent
            }
        } else {
            ink.muted
        };
        let mut meta = row![].spacing(8).align_y(iced::Alignment::Center);
        if show_time && !when.is_empty() {
            meta = meta.push(text(when).size(11).color(time_color));
        }
        if let Some(cite) = line.cite.clone() {
            let label = self
                .catalog
                .iter()
                .find(|note| note.id == cite)
                .map(|note| note.title.clone())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| "Note".to_owned());
            meta = meta.push(
                button(text(label).size(11))
                    .padding([0, 2])
                    .on_press(Message::OpenCited(cite))
                    .style(move |theme, status| copy_style(theme, status, mine)),
            );
        }
        body = body.push(meta);
        let bubble = container(body)
            .padding([8, 12])
            .max_width(width)
            .clip(true)
            .style(if mine { mine_style } else { theirs_style });
        let mut stack = column![].spacing(4);
        if show_who && !line.sender.is_empty() {
            stack = stack.push(speaker(&self.person_name(&line.sender), &line.sender));
        }
        // Copy and the reactions are in the message's menu: right-press it.
        stack = stack.push(mouse_area(bubble).on_right_press(Message::OpenContext(
            context::Target::Bubble(copy_text, line.id.clone()),
        )));
        if !line.reactions.is_empty() {
            stack = stack.push(Self::reaction_chips(line));
        }
        container(stack)
            .width(Fill)
            .align_x(if mine {
                iced::alignment::Horizontal::Right
            } else {
                iced::alignment::Horizontal::Left
            })
            .into()
    }

    fn stage_file(&mut self, path: PathBuf) {
        if !path.is_file() {
            self.say("Choose a file, not a folder.");
            return;
        }
        if self.screen == Screen::Chat {
            if self.chat_id.is_none() {
                self.say("Invite someone before adding a file.");
                return;
            }
            self.pending_files.push(path);
            self.detail = true;
            self.sheet = Sheet::None;
            return;
        }
        match files::store_for_note(&self.dir, &path) {
            Ok(markdown) => {
                self.insert_note_markdown(&markdown);
                self.screen = Screen::Notes;
                self.sheet = Sheet::None;
                self.detail = true;
                self.say("Added to the note on this computer.");
            }
            Err(err) => self.message = err,
        }
    }

    /// Put a line of markdown, a picture or a file, at the caret. A line of its own: it starts on
    /// a new line unless the caret is at the start of one.
    /// Make the page look as the settings say: the size, the line height, and the typeface.
    fn apply_writing(&self) {
        markdown::set_look(
            self.writing.size.px(),
            self.writing.density.leading(),
            self.writing.font == profile::WriteFont::Serif,
        );
    }

    /// The window moved or changed size. It is kept a moment after it stops.
    fn arm_window(&mut self) {
        if !self.win_armed {
            self.win_armed = true;
            self.win_token = self.win_token.wrapping_add(1);
        }
    }

    fn remember_window(&mut self) {
        let place = profile::WindowPlace {
            width: self.size.width,
            height: self.size.height,
            at: self.win_at,
        };
        // A window the program was never asked to size, such as a test's, is not kept.
        if self.size.width < 1.0 || self.size.height < 1.0 {
            return;
        }
        if let Err(err) = profile::store_window(&self.dir, place) {
            self.say(&err);
        }
    }

    /// Change the table the caret is in. Nothing happens when it is not in one.
    fn table_op(&mut self, op: table::Op) -> Task<Message> {
        let Some(change) = markdown::table_change(&self.body.text(), &self.body.cursor(), op)
        else {
            return Task::none();
        };
        self.drag_from = None;
        self.apply_change(change);
        self.note_follow(true)
    }

    fn insert_note_markdown(&mut self, markdown: &str) {
        let before_caret = {
            let text = self.body.text();
            let cursor = self.body.cursor().position;
            text.split('\n')
                .nth(cursor.line)
                .map_or("", |line| line)
                .chars()
                .take(cursor.column)
                .collect::<String>()
        };
        let insert = if before_caret.is_empty() {
            markdown.to_owned()
        } else {
            format!("\n{markdown}")
        };
        self.revise(Burst::Break, |app| {
            let before = app.body.text();
            app.body
                .perform(&text_editor::Action::Edit(text_editor::Edit::Paste(
                    Arc::new(insert),
                )));
            app.body.text() != before
        });
    }

    fn pick_file(&mut self) -> Task<Message> {
        if self.screen == Screen::Chat && self.chat_id.is_none() {
            self.say("Invite someone before adding a file.");
            return Task::none();
        }
        Task::perform(
            async {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(files::choose());
                });
                rx.recv()
                    .unwrap_or_else(|_| Err("No file chosen.".to_owned()))
            },
            Message::FilePicked,
        )
    }

    fn insert_mark(&mut self, kind: FormatKind) {
        let change = markdown::format_change(&self.body.text(), self.body.cursor(), kind);
        if kind == FormatKind::Wiki
            && let Some(inner) = change
                .insert
                .strip_prefix("[[")
                .and_then(|rest| rest.strip_suffix("]]"))
            && let Some((id, title)) = self.note_named(inner)
        {
            let change =
                markdown::note_link_change(&self.body.text(), &self.body.cursor(), &id, &title);
            self.apply_change(change);
            return;
        }
        self.apply_change(change);
    }

    fn apply_change(&mut self, change: markdown::Change) {
        self.revise(Burst::Break, |app| {
            let before = app.body.text();
            if change.anchor == change.end {
                app.body.place(text_editor::Cursor {
                    position: change.anchor,
                    selection: None,
                });
            } else {
                app.body.place(text_editor::Cursor {
                    position: change.end,
                    selection: Some(change.anchor),
                });
            }
            app.body
                .perform(&text_editor::Action::Edit(text_editor::Edit::Paste(
                    Arc::new(change.insert),
                )));
            app.body.place(change.after);
            app.body.text() != before
        });
    }

    fn revise(&mut self, burst: Burst, change: impl FnOnce(&mut Self) -> bool) {
        let now = Instant::now();
        let gate = if self.history.coalesced(burst, now) {
            self.history.begin("", "", self.body.cursor(), burst, now)
        } else {
            let cursor = self.body.cursor();
            let title = self.title_text.clone();
            let body = self.body.text();
            self.history.begin(&title, &body, cursor, burst, now)
        };
        if change(self) {
            self.arm_pause();
        } else {
            self.history.abort(gate);
        }
    }

    fn snap(&self) -> EditSnap {
        EditSnap {
            title: self.title_text.clone(),
            body: self.body.text(),
            cursor: self.body.cursor(),
        }
    }

    fn restore_snap(&mut self, snap: EditSnap) {
        self.title_text = snap.title;
        self.body.load(&snap.body);
        self.body.place(snap.cursor);
        self.drag_from = None;
        self.last_press = None;
        if self.editor_dirty() {
            self.arm_pause();
        } else {
            self.disarm_pause();
        }
    }

    fn undo_note(&mut self) {
        let Some(previous) = self.history.undo(self.snap()) else {
            return;
        };
        self.restore_snap(previous);
    }

    fn redo_note(&mut self) {
        let Some(next) = self.history.redo(self.snap()) else {
            return;
        };
        self.restore_snap(next);
    }

    fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Keeps the steps with the note that just left. Memory only, and not the log.
    fn swap_history(&mut self, next: &str) {
        if self.history_key == next {
            return;
        }
        let leaving = std::mem::take(&mut self.history);
        let key = self.history_key.clone();
        if leaving.undo.is_empty() && leaving.redo.is_empty() {
            self.histories.remove(&key);
            self.history_order.retain(|id| id != &key);
        } else {
            self.histories.insert(key.clone(), leaving);
            self.history_order.retain(|id| id != &key);
            self.history_order.push(key);
        }
        while self.history_order.len() > 8 {
            let oldest = self.history_order.remove(0);
            self.histories.remove(&oldest);
        }
        self.history = self.histories.remove(next).unwrap_or_default();
        self.history_order.retain(|id| id != next);
        next.clone_into(&mut self.history_key);
    }

    fn try_open_at(&mut self, byte: usize) -> bool {
        let Some(link) = markdown::opened_at(&self.body.text(), byte) else {
            return false;
        };
        match link {
            markdown::OpenLink::Url(url) => {
                if let Err(err) = files::open_url(&url) {
                    self.message = err;
                }
            }
            markdown::OpenLink::Note(target) => {
                self.open_note_link(&target.name, target.version.as_deref());
            }
        }
        true
    }

    fn find_bar(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let hits = markdown::find_bytes(&self.body.text(), &self.find_query);
        let place = if self.find_query.trim().is_empty() {
            String::new()
        } else if hits.is_empty() {
            "None".to_owned()
        } else if self.find_at == usize::MAX || self.find_at >= hits.len() {
            format!("{} found", hits.len())
        } else {
            format!("{} of {}", self.find_at.saturating_add(1), hits.len())
        };
        let mut bar = row![
            text_input("Find in this note", &self.find_query)
                .on_input(Message::FindQuery)
                .on_submit(Message::FindNext)
                .padding(8)
                .width(Fill)
                .style(field_style),
            ghost_label("Previous", Message::FindPrev),
            ghost_label("Next", Message::FindNext),
            ghost_label(
                if self.replace_open {
                    "Hide replace"
                } else {
                    "Replace"
                },
                Message::ReplaceToggle,
            ),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);
        if !place.is_empty() {
            bar = bar.push(text(place).size(13).color(ink.muted));
        }
        if !self.replace_open {
            return bar.wrap().vertical_spacing(4).into();
        }
        column![
            bar.wrap().vertical_spacing(4),
            row![
                text_input("Replace with", &self.replace_text)
                    .on_input(Message::ReplaceText)
                    .on_submit(Message::ReplaceOne)
                    .padding(8)
                    .width(Fill)
                    .style(field_style),
                ghost_label("Replace", Message::ReplaceOne),
                ghost_label("Replace all", Message::ReplaceAll),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(6)
        .into()
    }

    /// Replace the match the find bar is on, or the first one after the caret, and go to the next.
    fn replace_one(&mut self) {
        let query = self.find_query.trim().to_owned();
        if query.is_empty() {
            self.say("Type what to find.");
            return;
        }
        let text = self.body.text();
        let hits = markdown::find_bytes(&text, &query);
        let caret = self.body.caret_byte();
        let pick = if self.find_at < hits.len() {
            Some(self.find_at)
        } else {
            hits.iter()
                .position(|hit| *hit >= caret)
                .or(if hits.is_empty() { None } else { Some(0) })
        };
        let Some(start) = pick.and_then(|at| hits.get(at).copied()) else {
            self.say("Not in this note.");
            return;
        };
        let change = markdown::replace_change(&text, start, query.len(), &self.replace_text);
        self.apply_change(change);
        // What was next is at this place now.
        self.find_at = usize::MAX;
        self.seek_find(true);
    }

    fn replace_all(&mut self) {
        let query = self.find_query.trim().to_owned();
        if query.is_empty() {
            self.say("Type what to find.");
            return;
        }
        let text = self.body.text();
        let hits = markdown::find_bytes(&text, &query);
        let Some(change) =
            markdown::replace_all_change(&text, &hits, query.len(), &self.replace_text)
        else {
            self.say("Not in this note.");
            return;
        };
        self.apply_change(change);
        self.find_at = usize::MAX;
        let word = if hits.len() == 1 { "match" } else { "matches" };
        self.say(&format!("Replaced {} {word}.", hits.len()));
    }

    fn seek_find(&mut self, forward: bool) {
        let query = self.find_query.trim().to_owned();
        if query.is_empty() {
            self.say("Type what to find.");
            return;
        }
        let hits = markdown::find_bytes(&self.body.text(), &query);
        if hits.is_empty() {
            self.find_at = usize::MAX;
            self.say("Not in this note.");
            return;
        }
        let next = if self.find_at == usize::MAX || self.find_at >= hits.len() {
            if forward {
                0
            } else {
                hits.len().saturating_sub(1)
            }
        } else if forward {
            self.find_at.saturating_add(1) % hits.len()
        } else if self.find_at == 0 {
            hits.len().saturating_sub(1)
        } else {
            self.find_at.saturating_sub(1)
        };
        self.find_at = next;
        let Some(&start) = hits.get(next) else {
            self.find_at = usize::MAX;
            return;
        };
        let end = start.saturating_add(query.len());
        self.body.select_between(start, end);
        self.body.end_select();
        self.message.clear();
    }

    fn note_reveal(&mut self) -> Task<Message> {
        let top = self.body.reveal(self.writing_width());
        Task::batch([
            iced::widget::operation::focus(iced::widget::Id::new("note-body")),
            self.scroll_to_caret(top),
        ])
    }

    fn arm_press(&mut self, byte: usize) {
        self.pointer_down = true;
        self.kept_click = false;
        let text = self.body.text();
        let byte = markdown::snap_caret(&text, byte);
        if self.shift_down {
            let anchor = self
                .body
                .anchor_byte()
                .unwrap_or_else(|| self.body.caret_byte());
            self.drag_from = Some(anchor);
            self.kept_click = true;
            self.body.select_between(anchor, byte);
            self.last_press = None;
            return;
        }
        let repeat = self.last_press.is_some_and(|(when, previous, _)| {
            when.elapsed() < Duration::from_millis(400)
                && markdown::same_line(&text, previous, byte)
        });
        let count = if repeat {
            self.last_press
                .map_or(1, |(_, _, count)| count.saturating_add(1))
        } else {
            1
        };
        if count >= 3 {
            let (from, to) = markdown::line_bounds(&text, byte);
            self.body.select_between(from, to);
            self.drag_from = Some(from);
            self.kept_click = true;
            self.last_press = None;
            return;
        }
        if count == 2
            && self
                .last_press
                .is_some_and(|(_, previous, _)| markdown::same_word(&text, previous, byte))
        {
            let (from, to) = markdown::word_bounds(&text, byte);
            self.body.select_between(from, to);
            self.drag_from = Some(from);
            self.kept_click = true;
            self.last_press = Some((Instant::now(), byte, 2));
            return;
        }
        self.last_press = Some((Instant::now(), byte, 1));
        self.drag_from = Some(byte);
        if markdown::line_index(&text, byte) == self.body.open_line() {
            self.body.place_byte(byte);
        } else {
            // Opening that line now would reflow the page under the pointer.
            self.body.place_byte_soft(byte);
        }
    }

    fn note_column(&self) -> Element<'_, Message> {
        if let Some(older) = &self.older {
            return self.older_page(older);
        }
        let chapters = &self.cached_chapters;
        let mut page = column![].spacing(14).width(Fill).height(Fill);
        if self.reading && !chapters.is_empty() {
            page = page.push(
                row![
                    text(self.read_title.clone())
                        .font(serif())
                        .size(if self.compact() { 32.0 } else { 36.0 })
                        .width(Fill),
                    ghost_label("Back to writing", Message::ToggleRead),
                ]
                .align_y(iced::Alignment::Center),
            );
            page = page.push(self.read_pages(chapters));
        } else if self.writing_group() {
            page = self.group_page(page);
        } else {
            let focused = self.focused();
            if focused {
                // The title is small, at the top right of the note, so the writing starts a
                // little below it. This keeps a line from running under it.
                page = page.push(space().height(FOCUS_TOP));
            } else if self.compact() {
                // A wide window has these in the bar over the page. A narrow one has no bar.
                page = page.push(match group_note_key(&self.title_text) {
                    Some(key) => Element::from(
                        text(format!("# {}", self.group_display(key)))
                            .font(serif())
                            .size(32),
                    ),
                    None => text_input("Title", &self.title_text)
                        .id(iced::widget::Id::new("note-title"))
                        .on_input(Message::TitleChanged)
                        .on_submit(Message::TitleSubmit)
                        .font(serif())
                        .size(32)
                        .padding([2.0, 0.0])
                        .style(title_style)
                        .into(),
                });
                page = page.push(self.meta_buttons());
                if let Some(line) = self.link_counts() {
                    page = page.push(line);
                }
            }
            if self.find_open {
                page = page.push(self.find_bar());
            }
            if !self.compact() {
                page = page.push(self.format_slot());
            }
            if !self.proof_warning.is_empty() && !focused {
                page = page.push(
                    text(self.proof_warning.clone())
                        .size(12)
                        .color(self.ink().muted),
                );
            }
            page = page.push(
                vscroll_flush(self.editor_page())
                    .id(iced::widget::Id::new("note-scroll"))
                    .height(Fill),
            );
            page = page.push(self.note_media());
        }
        let framed = self.writing_frame(page);
        if self.split_open() {
            return self.with_beside(framed);
        }
        framed
    }

    fn writing_frame<'a>(&self, page: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        container(page.max_width(self.writing_column()).clip(true))
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .into()
    }

    fn editor_page(&self) -> Element<'_, Message> {
        markdown::set_known_links(self.known_links.clone());
        markdown::set_misspellings(Arc::clone(&self.misspellings));
        markdown::set_entry_words(Arc::clone(&self.entry_words));
        let dragging = self.pointer_down && self.drag_from.is_some();
        // The note suggestions while a `[[` is open float under the line being typed in.
        let menu = markdown::open_wiki(&self.body.text(), self.body.caret_byte())
            .map(|(_, query)| self.link_menu(&query));
        let page = markdown::view(
            &self.body,
            self.is_dark(),
            dragging,
            self.writing_width(),
            self.spotlight && self.focused(),
            menu,
        );
        // A right-press anywhere in the writing the lines did not take, such as the line being
        // typed in, opens the menu at the caret.
        let page: Element<'_, Message> = mouse_area(page)
            .on_right_press(Message::OpenContext(context::Target::Editor))
            .into();
        let Some((y, height)) = (!dragging)
            .then(|| self.body.selection_origin(self.writing_width()))
            .flatten()
        else {
            return page;
        };
        let lift = if y >= 38.0 {
            y - 34.0
        } else {
            y + height + 4.0
        };
        stack![
            page,
            container(Self::format_pill()).padding(iced::Padding {
                top: lift,
                right: 8.0,
                bottom: 0.0,
                left: 0.0,
            })
        ]
        .into()
    }

    fn format_pill() -> Element<'static, Message> {
        container(
            row![
                pill_button("B", "Bold", Message::Format(FormatKind::Bold)),
                pill_button("I", "Italic", Message::Format(FormatKind::Italic)),
                pill_button("S", "Strike", Message::Format(FormatKind::Strike)),
                pill_button("==", "Highlight", Message::Format(FormatKind::Highlight)),
                pill_button("Link", "Link", Message::Format(FormatKind::Link)),
                pill_button("Copy", "Copy", Message::CopyNote),
                pill_button("Cut", "Cut", Message::CutNote),
                pill_button("Paste", "Paste", Message::PasteNote),
                pill_button(
                    "Send",
                    "Send this selection to a chat",
                    Message::SendSelection
                ),
            ]
            .spacing(2)
            .align_y(iced::Alignment::Center),
        )
        .padding([4, 6])
        .style(pill_style)
        .into()
    }

    /// Whether the right panel can be shown: on the Notes, Tasks, and Chat tabs, each with its own
    /// content, and not over a settings or invite page.
    fn context_room(&self) -> bool {
        self.sheet == Sheet::None
    }

    fn context_pane(&self) -> Element<'_, Message> {
        match self.screen {
            Screen::Tasks => return self.task_panel(),
            Screen::Chat => return self.chat_panel(),
            Screen::Notes => {}
        }
        let block = column![self.panel_header("This note")]
            .spacing(14)
            .padding(iced::Padding {
                top: 18.0,
                right: 20.0,
                bottom: 18.0,
                left: 20.0,
            })
            .width(Fill)
            .height(Fill);
        container(self.note_settings(block))
            .width(CONTEXT_WIDTH)
            .height(Fill)
            .style(surface_pane)
            .into()
    }

    /// The panel's title, large, with the switch for settings or links at its right, and a line
    /// under both.
    fn panel_header(&self, title: &'static str) -> Element<'_, Message> {
        let ink = self.ink();
        let mut head = row![
            text(title).font(serif()).size(22).color(ink.text),
            space().width(Fill),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        if !self.side_by_side_context() {
            // As a sheet over the page it has a way to go, as well as a press on the page.
            head = head.push(ghost_label("Close", Message::ToggleContext));
        }
        column![head, hairline(),].spacing(12).into()
    }

    /// The notes this one links to and the notes that link here, in the panel of this note. With
    /// none of either, a line that says how to make one.
    fn note_links(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut links = column![].spacing(10).width(Fill);
        if self.cached_backlinks.is_empty()
            && self.links_to.is_empty()
            && self.group_links_to.is_empty()
            && self.tasks_in_note().is_empty()
            && self.tasks_citing_note().is_empty()
            && self.chats_citing_note().is_empty()
        {
            links = links.push(
                text("Notes this one links to, and notes that link here, gather in this panel. Link with [[, and to a group with [[#. Tags under the title make groups: Novel/Part 1 is a group inside Novel.")
                    .size(13)
                    .color(ink.muted)
                    .line_height(1.4),
            );
        }
        if !self.links_to.is_empty() {
            links = links.push(self.link_section("Links to", &self.links_to));
        }
        if !self.group_links_to.is_empty() {
            let mut list = column![
                text("LINKS TO GROUPS")
                    .size(11)
                    .color(ink.muted)
                    .width(Fill),
            ]
            .spacing(2)
            .padding([0, 8]);
            for (key, shown) in &self.group_links_to {
                list = list.push(
                    button(text(shown.clone()).size(14).width(Fill))
                        .width(Fill)
                        .padding([7, 10])
                        .on_press(Message::OpenGroup(key.clone()))
                        .style(list_row(false)),
                );
            }
            links = links.push(list);
        }
        if !self.cached_backlinks.is_empty() {
            links = links.push(self.link_section("Linked from", &self.cached_backlinks));
        }
        // The other tabs: the tasks written in this note, the tasks that cite it, and the chats
        // that cite it.
        for (heading, tasks) in [
            ("Tasks in this note", self.tasks_in_note()),
            ("Tasks that cite this note", self.tasks_citing_note()),
        ] {
            if !tasks.is_empty() {
                links = links.push(self.task_section(heading, &tasks));
            }
        }
        let chats = self.chats_citing_note();
        if !chats.is_empty() {
            links = links.push(self.chat_section(&chats));
        }
        links = links.push(ghost_label("Link to a group", Message::StartGroupLink));
        links.into()
    }

    /// The open tasks written in the open note.
    fn tasks_in_note(&self) -> Vec<(String, usize, String)> {
        let Some(id) = &self.selected else {
            return Vec::new();
        };
        self.tasks
            .iter()
            .filter(|task| !task.done && task.note_id == *id)
            .map(|task| {
                (
                    task.note_id.clone(),
                    task.line,
                    markdown::task_words(&task.text),
                )
            })
            .take(30)
            .collect()
    }

    /// The open tasks, in any note, that cite the open note.
    fn tasks_citing_note(&self) -> Vec<(String, usize, String)> {
        let Some(id) = &self.selected else {
            return Vec::new();
        };
        self.tasks
            .iter()
            .filter(|task| {
                !task.done
                    && task.note_id != *id
                    && markdown::task_cites(&task.text)
                        .iter()
                        .any(|(target, _)| target == id)
            })
            .map(|task| {
                (
                    task.note_id.clone(),
                    task.line,
                    markdown::task_words(&task.text),
                )
            })
            .take(30)
            .collect()
    }

    /// The conversations with a message that cites the open note: the conversation's id and name.
    fn chats_citing_note(&self) -> Vec<(String, String)> {
        let Some(id) = &self.selected else {
            return Vec::new();
        };
        self.chat_cited
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|chat| {
                let found = self.chats.iter().find(|have| have.id == *chat)?;
                Some((chat.clone(), self.chat_name(found)))
            })
            .collect()
    }

    /// A heading with a count, and a button for each task, that opens the Tasks tab on it.
    fn task_section(
        &self,
        heading: &str,
        tasks: &[(String, usize, String)],
    ) -> Element<'static, Message> {
        let ink = self.ink();
        let mut list = column![
            row![
                text(heading.to_uppercase())
                    .size(11)
                    .color(ink.muted)
                    .width(Fill),
                text(tasks.len().to_string()).size(11).color(ink.muted),
            ]
            .padding([0, 8])
        ]
        .spacing(2)
        .width(Fill);
        for (id, line, words) in tasks {
            list = list.push(
                button(text(words.clone()).size(14).width(Fill))
                    .width(Fill)
                    .padding([7, 10])
                    .on_press(Message::Chain(vec![
                        Message::ShowTaskMode(TaskMode::List),
                        Message::PickTaskRow {
                            id: id.clone(),
                            line: *line,
                        },
                    ]))
                    .style(list_row(false)),
            );
        }
        list.into()
    }

    /// A heading with a count, and a button for each conversation that cites the note.
    fn chat_section(&self, chats: &[(String, String)]) -> Element<'static, Message> {
        let ink = self.ink();
        let mut list = column![
            row![
                text("CHATS THAT CITE THIS NOTE")
                    .size(11)
                    .color(ink.muted)
                    .width(Fill),
                text(chats.len().to_string()).size(11).color(ink.muted),
            ]
            .padding([0, 8])
        ]
        .spacing(2)
        .width(Fill);
        for (id, name) in chats {
            list = list.push(
                button(text(name.clone()).size(14).width(Fill))
                    .width(Fill)
                    .padding([7, 10])
                    .on_press(Message::SelectChat(id.clone()))
                    .style(list_row(false)),
            );
        }
        list.into()
    }

    /// A small heading with a count, and one button per note under it.
    fn link_section<'a>(
        &'a self,
        heading: &'a str,
        notes: &'a [(String, String)],
    ) -> Element<'a, Message> {
        let ink = self.ink();
        let mut list = column![
            row![
                text(heading.to_uppercase())
                    .size(11)
                    .color(ink.muted)
                    .width(Fill),
                text(notes.len().to_string()).size(11).color(ink.muted),
            ]
            .padding([0, 8])
        ]
        .spacing(2)
        .width(Fill);
        for (id, title) in notes {
            list = list.push(
                button(text(title.clone()).size(14).width(Fill))
                    .width(Fill)
                    .padding([7, 10])
                    .on_press(Message::Select(id.clone()))
                    .style(list_row(false)),
            );
        }
        list.into()
    }

    /// The note's synopsis, which says what it is in a line or two, and where it is in the
    /// writing. Both are kept on hidden lines of the note, so they go wherever the note goes.
    fn about_this_note(&self, field: &'static str) -> Element<'_, Message> {
        let ink = self.ink();
        let mut states = row![].spacing(4);
        for name in STATUSES {
            let chosen = self.status == *name;
            states = states.push(
                button(text(*name).size(12))
                    .padding([4, 8])
                    .on_press(Message::SetStatus(if chosen {
                        String::new()
                    } else {
                        (*name).to_owned()
                    }))
                    .style(list_row(chosen)),
            );
        }
        column![
            text("SYNOPSIS").size(11).color(ink.muted),
            text_input("What is this note, in a line or two?", &self.synopsis)
                .id(iced::widget::Id::new(field))
                .on_input(Message::SynopsisChanged)
                .on_submit(Message::FieldDone)
                .padding([6, 8])
                .size(13)
                .style(field_style),
            text("STATUS").size(11).color(ink.muted),
            states.wrap().vertical_spacing(4),
        ]
        .spacing(6)
        .padding([0, 8])
        .into()
    }

    /// What belongs to this one note and not to the page: where it was written, and what can be
    /// done with it as a whole.
    fn note_settings<'a>(
        &'a self,
        mut block: iced::widget::Column<'a, Message>,
    ) -> iced::widget::Column<'a, Message> {
        let ink = self.ink();
        let saved = self.selected.is_some();
        block = block.push(self.about_this_note("panel-synopsis"));
        block = block.push(self.entry_panel());
        let mut facts = column![].spacing(10).padding([0, 8]);
        let mut shown_any = false;
        for (key, label) in NOTE_FACTS {
            if self.hidden_props.contains(*key) {
                continue;
            }
            let Some(value) = self.note_fact(key) else {
                continue;
            };
            shown_any = true;
            let small = *key == "id";
            facts = facts.push(
                column![
                    text(label.to_uppercase()).size(11).color(ink.muted),
                    text(value)
                        .size(if small { 13 } else { 15 })
                        .color(if small { ink.muted } else { ink.text }),
                ]
                .spacing(4),
            );
        }
        if shown_any {
            block = block.push(facts);
        }
        block = block.push(self.props_picker());
        block = block.push(hairline());
        block = block.push(self.note_links());
        let has_words = saved || !self.body.text().is_empty() || !self.title_text.is_empty();
        if has_words || saved || self.editor_dirty() {
            block = block.push(hairline());
        }
        if saved {
            block = block.push(ghost_label("Version history", Message::ToggleHistory));
        }
        if has_words {
            block = block.push(action_fill("Send to a chat", Message::SendNoteToChat));
            block = block.push(ghost_label(
                "Export…",
                Message::ExportOpen(export_view::Subject::Note),
            ));
        }
        if saved || self.editor_dirty() {
            block = block.push(ghost_label(
                if saved { "Delete note" } else { "Discard" },
                Message::AskDelete,
            ));
        }
        block
    }

    /// The value of one fact about the open note, as the panel shows it, or none when there is
    /// nothing to say: a note with no link has no Link line.
    fn note_fact(&self, key: &str) -> Option<String> {
        let saved = self.selected.is_some();
        match key {
            "home" => Some(if !saved {
                "Not saved yet.".to_owned()
            } else if self.note_writer.is_empty() {
                "This computer.".to_owned()
            } else {
                self.note_writer.clone()
            }),
            "tags" => (saved || !self.tags.is_empty()).then(|| {
                if self.tags.is_empty() {
                    "No tags.".to_owned()
                } else {
                    self.tags.join(", ")
                }
            }),
            "link" => (!self.link.is_empty()).then(|| self.link.clone()),
            "changed" => {
                let at = self
                    .catalog
                    .iter()
                    .find(|note| Some(&note.id) == self.selected.as_ref())?
                    .modified?;
                let found = clock::when(Some(at), &self.zone, clock::now_ms());
                Some(format!("{} {}", found.day, found.time))
            }
            "words" => {
                let count = self.body.text().split_whitespace().count();
                Some(format!(
                    "{count} {}",
                    if count == 1 { "word" } else { "words" }
                ))
            }
            "id" => self.selected.clone(),
            _ => None,
        }
    }

    /// A line that opens the list of facts, and the list, one box each, to show or hide them.
    fn props_picker(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut picker = column![
            button(
                text(if self.props_open {
                    "Hide this list"
                } else {
                    "Choose what shows here"
                })
                .size(12)
                .color(ink.muted),
            )
            .padding([2, 8])
            .on_press(Message::ToggleProps)
            .style(ghost_style)
        ]
        .spacing(6);
        if self.props_open {
            for (key, label) in NOTE_FACTS {
                picker = picker.push(
                    container(
                        checkbox(!self.hidden_props.contains(*key))
                            .label(*label)
                            .size(16)
                            .text_size(13)
                            .on_toggle(|_| Message::ToggleProp(key)),
                    )
                    .padding([0, 8]),
                );
            }
        }
        picker.into()
    }

    fn edge_toggle(&self, list: bool) -> Element<'_, Message> {
        let open = if list {
            self.show_list
        } else {
            self.show_context
        };
        let mark = match (list, open) {
            (true, true) | (false, false) => "‹",
            _ => "›",
        };
        let hint = match (list, open) {
            (true, true) => "Hide the list",
            (true, false) => "Show the list",
            (false, true) => "Hide the group",
            (false, false) => "Show the group",
        };
        let message = if list {
            Message::ToggleList
        } else {
            Message::ToggleContext
        };
        let face = button(
            container(text(mark).size(18))
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .width(28)
        .height(Fill)
        .padding(0)
        .on_press(message)
        .style(icon_style);
        hover_label(face, hint)
    }

    fn read_pages(&self, chapters: &[Chapter]) -> Element<'_, Message> {
        markdown::set_known_links(self.known_links.clone());
        markdown::set_misspellings(Arc::clone(&self.misspellings));
        let ink = self.ink();
        let mut pages = column![].spacing(0).width(Fill);
        for (index, chapter) in chapters.iter().enumerate() {
            if index > 0 {
                pages = pages.push(space().height(36));
                pages = pages.push(hairline());
                pages = pages.push(space().height(36));
            }
            let mut part = column![text(chapter.name.clone()).font(serif()).size(24)]
                .spacing(16)
                .width(Fill);
            if chapter.body.trim().is_empty() {
                part = part.push(text("Not written yet.").size(14).color(ink.muted));
            } else {
                part = part.push(markdown::reading(&chapter.body, self.is_dark()));
            }
            pages = pages.push(part);
        }
        vscroll(pages).height(Fill).into()
    }

    fn find_title(&self, name: &str) -> Option<String> {
        if name.is_empty() {
            return None;
        }
        if self.title_text.eq_ignore_ascii_case(name)
            && let Some(id) = &self.selected
        {
            return Some(id.clone());
        }
        for (key, title, _) in &self.unsaved {
            if title.eq_ignore_ascii_case(name)
                && let Some(id) = key
            {
                return Some(id.clone());
            }
        }
        self.catalog
            .iter()
            .find(|note| !note.title.is_empty() && note.title.eq_ignore_ascii_case(name))
            .map(|note| note.id.clone())
    }

    /// Read the notes of the group in view, one after another, in title order. The notes are
    /// not changed and no combined note is written.
    /// The mouse button came up. If a note was being dragged and the pointer is over a note in
    /// its group, or over the group's name, it goes there.
    fn finish_list_drag(&mut self) {
        let Some(drag) = self.list_drag.take() else {
            return;
        };
        let Some(over) = drag.over else {
            return;
        };
        let mut members = self.exact_members(&drag.group);
        let ids: Vec<String> = members.iter().map(|(id, _)| id.clone()).collect();
        let target = if over == top_of(&drag.group) {
            None
        } else if ids.contains(&over) {
            Some(over)
        } else {
            return;
        };
        let moved = move_in_order(&ids, &drag.id, target.as_deref());
        if moved == ids {
            return;
        }
        members.clear();
        self.orders.insert(drag.group, moved);
        if let Err(err) = profile::store_order(&self.dir, &self.orders) {
            self.say(&err);
        }
    }

    /// The notes tagged with exactly this group, as id and title, in the order they are shown.
    fn exact_members(&self, group: &str) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = self
            .catalog
            .iter()
            .filter(|note| !is_foundation_note(note) && has_exact_tag(&note.tags, group))
            .map(|note| (note.id.clone(), note.title.clone()))
            .collect();
        order_ids(
            &mut found,
            self.orders.get(group).map_or(&[][..], Vec::as_slice),
        );
        found
    }

    /// The notes of a group and the groups inside it, one after another: in the order set by hand
    /// for the group, then by title. What reading the group shows and what exporting it writes.
    fn group_chapters(&self, group: &str) -> Vec<Chapter> {
        let mut members: Vec<(String, String)> = self
            .catalog
            .iter()
            .filter(|note| !is_foundation_note(note) && in_group(&note.tags, group))
            .map(|note| (note.id.clone(), note.title.clone()))
            .collect();
        order_ids(
            &mut members,
            self.orders
                .get(&group_key(&tag_path(group)))
                .map_or(&[][..], Vec::as_slice),
        );
        members
            .into_iter()
            .map(|(id, title)| {
                let body = self
                    .task_source(&id)
                    .map(|(body, _, _)| ambient_cli::split_note_tags(&body).0)
                    .unwrap_or_default();
                Chapter {
                    name: if title.is_empty() {
                        "Untitled".to_owned()
                    } else {
                        title
                    },
                    body,
                }
            })
            .collect()
    }

    /// Write the group in view as one file, and for a page open it, so it can be printed.
    fn export_group(&mut self, kind: export::Kind) {
        let Some(group) = self.tag.clone() else {
            return;
        };
        let pieces: Vec<export::Piece> = self
            .group_chapters(&group)
            .into_iter()
            .map(|chapter| export::Piece {
                title: chapter.name,
                body: chapter.body,
            })
            .collect();
        if pieces.is_empty() {
            self.say("Nothing in this group to export.");
            return;
        }
        // The name as it was written in the tags, with its capitals, and not the lowercase key.
        let shown = self.group_display(&group_key(&tag_path(&group)));
        let name = tag_path(&shown)
            .last()
            .map_or_else(|| shown.clone(), |last| (*last).to_owned());
        let made = self.write_export(&name, &pieces, true, kind);
        self.finish_export(made, kind);
    }

    /// Write the open note, as it is in the window now, as one file.
    fn export_open_note(&mut self, kind: export::Kind) {
        let body = self.body.text();
        if body.trim().is_empty() && self.title_text.trim().is_empty() {
            self.say("Nothing in this note to export.");
            return;
        }
        let title = self.title_text.clone();
        let name = if title.trim().is_empty() {
            "note".to_owned()
        } else {
            title.clone()
        };
        let pieces = [export::Piece { title, body }];
        let made = self.write_export(&name, &pieces, false, kind);
        self.finish_export(made, kind);
    }

    /// What a book is made with now: the author, the size, and how the words are set.
    fn book_options(&self) -> export::book::Options {
        let defaults = export::layout_defaults();
        export::book::Options {
            author: self.book.author.clone(),
            trim: export::trim_of(&self.book.trim),
            typeset: export::Typeset {
                size: self.book.size,
                justify: self.book.justify,
                heads: self.book.heads,
                ..defaults
            },
            bleed: if self.book.bleed { 9.0 } else { 0.0 },
        }
    }

    /// Take a change to what a book is made with, and keep it on this computer.
    fn change_book(&mut self, change: export_view::BookChange) {
        use export_view::BookChange;
        match change {
            BookChange::Author(words) => self.book.author = words.chars().take(120).collect(),
            BookChange::Trim(key) => self.book.trim = key,
            BookChange::Size(size) => self.book.size = size,
            BookChange::Justify(on) => self.book.justify = on,
            BookChange::Heads(on) => self.book.heads = on,
            BookChange::Bleed(on) => self.book.bleed = on,
        }
        if let Err(err) = profile::store_book(&self.dir, &self.book) {
            self.say(&err);
        }
        // A book being looked at is set again with the new choice.
        if let Some(subject) = self.preview.as_ref().map(|held| held.subject) {
            self.open_preview(subject);
            self.export_open = Some(subject);
        }
    }

    /// Write the pieces as this kind of file.
    fn write_export(
        &self,
        name: &str,
        pieces: &[export::Piece],
        group: bool,
        kind: export::Kind,
    ) -> Result<PathBuf, String> {
        if kind.is_book() {
            return export::write_book(
                &self.dir,
                name,
                pieces,
                group,
                kind,
                &self.book_options(),
                clock::now_ms(),
            );
        }
        export::write(&self.dir, name, pieces, group, kind)
    }

    fn finish_export(&mut self, result: Result<PathBuf, String>, kind: export::Kind) {
        let path = match result {
            Ok(path) => path,
            Err(err) => {
                self.say(&err);
                return;
            }
        };
        if kind == export::Kind::Page {
            // The page is opened in the browser. Printing from there is how a PDF is made.
            #[cfg(not(test))]
            if let Err(err) = files::open_with_system(&path) {
                self.say(&err);
                return;
            }
            self.say("Opened in your browser. Print it and choose Save as PDF. The export is readable text with no lock.");
        } else if kind.is_book() {
            self.say(&format!("Exported to {}. It has no lock.", path.display()));
        } else {
            self.say(&format!(
                "Exported to {}. It is readable text with no lock.",
                path.display()
            ));
        }
    }

    fn toggle_read(&mut self) {
        if self.reading {
            self.reading = false;
            return;
        }
        self.leave_group_edit();
        let Some(group) = self.tag.clone() else {
            return;
        };
        let chapters = self.group_chapters(&group);
        if chapters.is_empty() {
            return;
        }
        self.read_title = tag_path(&group)
            .last()
            .map_or_else(String::new, |last| (*last).to_owned());
        self.cached_chapters = chapters;
        self.deleted_open = false;
        self.graph_open = false;
        self.graph = None;
        self.reading = true;
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.detail = true;
    }

    fn open_chapter(&mut self, name: &str) -> Task<Message> {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Task::none();
        }
        if markdown::is_note_id(&name) {
            if self.catalog.iter().any(|note| note.id == name) {
                self.reading = false;
                self.show_note(&name);
            } else {
                self.say("That note is gone.");
            }
            return Task::none();
        }
        if let Some(id) = self.find_title(&name) {
            self.reading = false;
            self.show_note(&id);
            return Task::none();
        }
        if self.saving {
            self.pending_chapter = Some(name);
            return Task::none();
        }
        self.saving = true;
        let dir = self.dir.clone();
        let current = if self.editor_dirty() {
            Some((
                self.selected.clone(),
                self.title_text.clone(),
                self.stored_body(),
            ))
        } else {
            None
        };
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = write_chapter(&dir, current.as_ref(), &name);
                    let _ = sender.send(result);
                });
                receiver
                    .await
                    .unwrap_or_else(|_| Err("Could not add that chapter.".to_owned()))
            },
            Message::ChapterMade,
        )
    }

    fn finish_chapter(&mut self, result: Result<MadeChapter, String>) -> Task<Message> {
        self.saving = false;
        let made = match result {
            Ok(made) => made,
            Err(err) => {
                self.message = err;
                return self.take_pending_chapter();
            }
        };
        if let Some(saved) = made.saved {
            if self.title_text == saved.title && self.stored_body() == saved.body {
                self.disk_title = saved.title;
                self.disk_body = saved.body;
                self.disarm_pause();
            }
            if self.selected.is_none() {
                if self.history_key.is_empty() {
                    self.history_key.clone_from(&saved.id);
                }
                self.selected = Some(saved.id.clone());
            }
        }
        if self.install_latest() {
            self.post_side();
        } else {
            self.take_notes(made.notes);
        }
        self.reading = false;
        self.show_note(&made.id);
        self.take_pending_chapter()
    }

    fn take_pending_chapter(&mut self) -> Task<Message> {
        let Some(name) = self.pending_chapter.take() else {
            return Task::none();
        };
        self.open_chapter(&name)
    }

    fn note_follow(&mut self, scroll: bool) -> Task<Message> {
        let jump = if scroll {
            self.body.follow(self.writing_width())
        } else {
            None
        };
        let focus = iced::widget::operation::focus(iced::widget::Id::new("note-body"));
        if let Some(top) = jump {
            return Task::batch([focus, self.scroll_to_caret(top)]);
        }
        focus
    }

    /// Copy the notebook folder to the place typed in settings.
    ///
    /// A note that was typed in the last moment is saved first, so it is in the copy. The copy
    /// runs on its own thread and holds the notes lock and the chat lock, so no save or sync lands
    /// in the middle of it.
    /// Whether a backup is due, and the program is free to make it: nothing to say, nothing in
    /// the way. A note being typed is saved first, and the check comes round again in a minute.
    fn backup_check(&mut self) -> Task<Message> {
        let ready = self.notebook.is_some()
            && self.welcome.is_none()
            && !self.breeze_on()
            && self.backup_problem.is_empty()
            && !self.backup_busy
            && !self.saving
            && !self.editor_dirty();
        if ready
            && backups::due(
                self.backup_plan,
                self.backup_at,
                clock::now_ms(),
                !self.catalog.is_empty(),
            )
        {
            return self.begin_backup(true);
        }
        Task::none()
    }

    /// Make a copy. `automatic` is a copy the program decided on: it does not interrupt, and
    /// when it fails the problem is kept for the person to decide about.
    fn begin_backup(&mut self, automatic: bool) -> Task<Message> {
        if self.backup_busy {
            return Task::none();
        }
        if self.notebook.is_none() {
            if !automatic {
                self.say("Folder is not open.");
            }
            return Task::none();
        }
        if self.saving || self.editor_dirty() {
            if automatic {
                return Task::none();
            }
            self.say("Saving your note first. Press Back up again in a moment.");
            return self.start_save(true);
        }
        let typed = self.backup_to.trim();
        let dest = if typed.is_empty() {
            profile::default_backup_dir()
        } else {
            profile::expand_home(typed)
        };
        self.backup_to = dest.display().to_string();
        self.backup_busy = true;
        self.backup_auto_run = automatic;
        if !automatic {
            self.say("Backing up.");
        }
        let keep = self.backup_plan.keep;
        let sealed = self.backup_plan.sealed;
        let dir = self.dir.clone();
        let name = format!(
            "aerodash-{}",
            clock::stamp(clock::now_ms(), &clock::load_zone().0)
        );
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let _ = sender.send(make_backup(&dir, &dest, &name, keep, sealed));
                });
                receiver
                    .await
                    .unwrap_or_else(|_| Err("The copy stopped before it finished.".to_owned()))
            },
            Message::BackedUp,
        )
    }

    fn finish_backup(&mut self, result: Result<profile::BackupReport, String>) {
        use std::fmt::Write as _;
        self.backup_busy = false;
        let automatic = std::mem::take(&mut self.backup_auto_run);
        match result {
            Ok(report) => {
                self.backup_at = clock::now_ms();
                // A copy that worked ends any problem that was waiting.
                self.backup_problem.clear();
                self.persist_profile();
                let mut said = format!(
                    "Backed up {} files, {}, to {}.",
                    report.files,
                    size_label(report.bytes),
                    report.path.display()
                );
                if report.removed > 0 {
                    let _ = write!(
                        said,
                        " Cleared {} older {} to keep the last {}.",
                        report.removed,
                        if report.removed == 1 {
                            "copy"
                        } else {
                            "copies"
                        },
                        self.backup_plan.keep
                    );
                }
                if let Some(why) = report.clear_failed {
                    let _ = write!(
                        said,
                        " The copy was made, but old copies were not cleared: {why}"
                    );
                }
                self.say(&said);
            }
            Err(err) if automatic => {
                // Not a message that goes by. It stays, in words, until the person decides.
                self.backup_problem = err;
                self.persist_profile();
            }
            Err(err) => self.message = err,
        }
    }

    /// Type a key that the editor ignored. Only while the writing page is the thing on screen and
    /// nothing else, such as a popup, wants keys. A field that has focus takes its own keys, so
    /// those never get here.
    fn type_ignored(&mut self, typed: &Typed) -> Task<Message> {
        let writing = self.notebook.is_some()
            && !self.overlay_open()
            && self.welcome.is_none()
            && !self.breeze_on()
            && self.editing_note()
            && !self.reading
            && self.older.is_none()
            && !self.confirm_delete
            && !self.send_open
            && self.conflicts.is_empty();
        if !writing {
            return Task::none();
        }
        let edit = |edit: text_editor::Edit| Message::BodyEdited(text_editor::Action::Edit(edit));
        let messages: Vec<Message> = match typed {
            Typed::Text(text) => text
                .chars()
                .map(|ch| edit(text_editor::Edit::Insert(ch)))
                .collect(),
            Typed::Enter => vec![edit(text_editor::Edit::Enter)],
            Typed::Backspace => vec![edit(text_editor::Edit::Backspace)],
            Typed::Delete => vec![edit(text_editor::Edit::Delete)],
        };
        Task::batch(messages.into_iter().map(|message| self.update(message)))
    }

    fn share_words(&self) {
        let words: Vec<String> = self.my_words.iter().cloned().collect();
        markdown::set_personal_words(&words);
    }

    /// Add the word at the caret to the dictionary, and check the page again so its underline goes.
    fn add_word(&mut self) {
        if !self.editing_note() {
            return;
        }
        let Some(word) = markdown::word_at(&self.body.text(), self.body.caret_byte()) else {
            self.say("Put the cursor in a word first.");
            return;
        };
        if !self.my_words.insert(word.clone()) {
            self.say("That word is already in your dictionary.");
            return;
        }
        self.keep_words(&format!("Added {word} to your dictionary."));
    }

    /// Put the typed word in the personal dictionary, from the box in Settings.
    fn add_typed_word(&mut self) {
        let Some(word) = profile::clean_word(&self.words_new) else {
            self.say("A word is three or more letters. Accented words are not checked, so they need no entry.");
            return;
        };
        self.words_new.clear();
        if !self.my_words.insert(word.clone()) {
            self.say("That word is already in your dictionary.");
            return;
        }
        self.keep_words(&format!("Added {word} to your dictionary."));
    }

    /// Take a word out of the personal dictionary, so it is underlined again where it is wrong.
    fn remove_word(&mut self, word: &str) {
        if self.my_words.remove(word) {
            self.keep_words(&format!("Removed {word} from your dictionary."));
        }
    }

    /// Write the personal words, hand them to the spellchecker, and check the page again.
    fn keep_words(&mut self, said: &str) {
        let words: Vec<String> = self.my_words.iter().cloned().collect();
        if let Err(err) = profile::store_words(&self.dir, &words) {
            self.message = err;
            return;
        }
        self.share_words();
        self.proof_body.clear();
        self.maybe_proof();
        self.say(said);
    }

    fn say(&mut self, text: &str) {
        text.clone_into(&mut self.message);
    }

    fn start_relay(&mut self) {
        match ambient_cli::start_loopback_relay() {
            Ok(()) => {
                self.relay_ready = true;
                self.relay_ours = true;
                "Relay is listening on 127.0.0.1:8787.".clone_into(&mut self.sync_detail);
            }
            Err(err) => {
                if err.to_string().contains("already running") {
                    self.relay_ready = true;
                    self.relay_ours = false;
                    self.sync_detail = err.to_string();
                } else {
                    self.relay_ready = false;
                    self.relay_ours = false;
                    self.sync_detail = err.to_string();
                }
            }
        }
    }

    fn stop_relay(&mut self) {
        match ambient_cli::stop_loopback_relay() {
            Ok(()) => {
                self.relay_ready = false;
                self.relay_ours = false;
                self.net_up = false;
                "Relay stopped.".clone_into(&mut self.sync_detail);
            }
            Err(err) => self.sync_detail = err.to_string(),
        }
    }

    fn use_this_computer(&mut self) {
        let choice = ambient_cli::net_setting(&self.dir)
            .map(|setting| setting.choice)
            .unwrap_or_default();
        let setting = ambient_cli::NetSetting {
            mode: ambient_cli::NetMode::ThisComputer,
            pin: self.pin_draft.clone(),
            backup: self.backup_draft.clone(),
            choice,
        };
        if let Err(err) = ambient_cli::set_net_setting(&self.dir, &setting) {
            self.sync_detail = err.to_string();
            return;
        }
        self.net_mode = ambient_cli::NetMode::ThisComputer;
        self.net_up = false;
        self.start_relay();
    }

    fn save_pinned(&mut self) {
        let choice = ambient_cli::net_setting(&self.dir)
            .map(|setting| setting.choice)
            .unwrap_or_default();
        let setting = ambient_cli::NetSetting {
            mode: ambient_cli::NetMode::Pin,
            pin: self.pin_draft.trim().to_owned(),
            backup: self.backup_draft.trim().to_owned(),
            choice,
        };
        match ambient_cli::set_net_setting(&self.dir, &setting) {
            Ok(()) => {
                self.net_mode = ambient_cli::NetMode::Pin;
                self.net_up = false;
                "Pinned relay saved.".clone_into(&mut self.sync_detail);
            }
            Err(err) => self.sync_detail = err.to_string(),
        }
    }

    fn mark_pending(&mut self) {
        self.pending = true;
        self.writes = self.writes.saturating_add(1);
    }

    fn open_paired(&mut self) {
        if !self.notebook.as_ref().is_some_and(Notebook::holds_root) {
            self.say("This window is the paired device. It does not hold the root.");
            return;
        }
        let path = sibling(&self.dir, "-device");
        if path.join("key").exists() {
            self.spawn_at(
                &path,
                "Opened the paired window. Close a duplicate if one was already open.",
            );
            return;
        }
        let offer = match ambient_cli::device_offer(&path, "other-computer") {
            Ok(offer) => offer,
            Err(err) => {
                self.message = err.to_string();
                return;
            }
        };
        match self
            .notebook
            .as_ref()
            .map(|book| book.pair_device(&offer, "other-computer"))
        {
            Some(Err(err)) => {
                let _ = std::fs::remove_dir_all(&path);
                self.message = err.to_string();
                return;
            }
            None => return,
            Some(Ok(())) => {}
        }
        self.spawn_at(
            &path,
            "Paired. That window does not hold the root. Both windows sync while the relay is on.",
        );
    }

    fn open_person(&mut self) {
        if !self.notebook.as_ref().is_some_and(Notebook::holds_root) {
            self.say("Open the other person from the window that holds the root.");
            return;
        }
        let path = sibling(&self.dir, "-person");
        if !path.join("key").exists()
            && let Err(err) = Notebook::create(&path)
        {
            self.message = err.to_string();
            return;
        }
        self.spawn_at(
            &path,
            "Opened the other person. In that window open Invite and copy the link. Paste it here. Only this window presses Start conversation.",
        );
    }

    fn open_one_more(&mut self) {
        if !self.notebook.as_ref().is_some_and(Notebook::holds_root) {
            self.say("Open another person from the window that holds the root.");
            return;
        }
        for n in 2..=8 {
            let path = sibling(&self.dir, &format!("-person-{n}"));
            if path.join("key").exists() {
                continue;
            }
            if let Err(err) = Notebook::create(&path) {
                self.message = err.to_string();
                return;
            }
            self.spawn_at(
                &path,
                "Opened one more person. In that window open Invite and copy the link. Paste it in the conversation and press Add someone. They wait. They do not start a conversation.",
            );
            return;
        }
        self.say("Eight extra people are already on this computer.");
    }

    fn add_to_chat(&mut self) {
        let Some(id) = self.chat_id.clone() else {
            self.say("Open a conversation first.");
            return;
        };
        let card = self.add_draft.trim().to_owned();
        if card.is_empty() {
            self.say("Paste their link first. In their window open Invite and copy the link.");
            return;
        }
        let before = self
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map(|chat| chat.others.clone())
            .unwrap_or_default();
        let call = self.add_call.trim().to_owned();
        match ambient_cli::add_member_in(&self.dir, &id, &card) {
            Ok(()) => {
                if !call.is_empty() {
                    self.name_new_people(&id, &call, &before);
                }
                self.accept_offer(&card);
                self.add_draft.clear();
                self.add_call.clear();
                self.adding = false;
                self.say(
                    "Added. They show up once both windows sync. They do not press Start conversation.",
                );
                self.sync_watch();
                self.post(lane::Job::Inbox);
                self.mark_pending();
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    fn copy_card(&mut self) -> Task<Message> {
        match ambient_cli::contact_card(&self.dir) {
            Ok(card) => {
                self.my_card.clone_from(&card);
                self.say("Card copied. The other window wants the invite link, not this card.");
                clipboard::write(card)
            }
            Err(err) => {
                self.message = err.to_string();
                Task::none()
            }
        }
    }

    fn start_chat(&mut self) {
        let card = self.their_card.trim().to_owned();
        if card.is_empty() {
            self.say("Paste their link first. In their window open Invite and copy the link.");
            return;
        }
        match ambient_cli::start_conversation(&self.dir, &card) {
            Ok(id) => {
                let call = self.call_draft.trim().to_owned();
                if !call.is_empty() {
                    self.aliases.insert(id.clone(), call.clone());
                    self.name_new_people(&id, &call, &[]);
                    self.persist_names();
                }
                self.accept_offer(&card);
                self.call_draft.clear();
                self.chat_id = Some(id);
                self.screen = Screen::Chat;
                self.sheet = Sheet::None;
                self.their_card.clear();
                self.say("Conversation saved here. Both windows sync while the relay is on.");
                self.sync_watch();
                self.post(lane::Job::Inbox);
                self.mark_pending();
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    /// Put a reaction on a message of the open conversation, or take it back. It is sent as a hidden
    /// message, so it reaches the others as any message does.
    fn react(&mut self, message: &str, mark: &str, on: bool) {
        let Some(id) = self.chat_id.clone() else {
            return;
        };
        match ambient_cli::reaction_message(message, mark, on) {
            Ok(text) => {
                self.sync_watch();
                self.post(lane::Job::Send {
                    id,
                    text,
                    files: Vec::new(),
                    cite: None,
                });
            }
            Err(err) => self.say(&err.to_string()),
        }
    }

    fn send_chat(&mut self) {
        let text = self.draft_editor.text().trim().to_owned();
        let Some(id) = self.chat_id.clone() else {
            self.say("Invite someone before sending.");
            return;
        };
        let files = std::mem::take(&mut self.pending_files);
        if text.is_empty() && files.is_empty() {
            self.say("Write a message, or add a file.");
            return;
        }
        self.draft_editor = text_editor::Content::new();
        self.drafts.remove(&id);
        let _ = profile::store_drafts(&self.dir, &self.drafts);
        self.screen = Screen::Chat;
        self.detail = true;
        self.sync_watch();
        let cite = self.chat_cite.take().map(|(id, _)| id);
        self.cite_open = false;
        self.post(lane::Job::Send {
            id,
            text,
            files,
            cite,
        });
    }

    fn spawn_at(&mut self, path: &Path, ok_message: &str) {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(err) => {
                self.message = format!("could not open another window: {err}");
                return;
            }
        };
        match std::process::Command::new(exe).arg(path).spawn() {
            Ok(_) => ok_message.clone_into(&mut self.message),
            Err(err) => self.message = format!("could not open another window: {err}"),
        }
    }

    fn show_phrase(&mut self) {
        match ambient_cli::recovery_phrase(&self.dir) {
            Ok(phrase) => {
                self.recovery_phrase = phrase;
                if self.welcome.is_none() {
                    self.say("Recovery phrase shown. Copy it and store it offline.");
                }
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    fn copy_phrase(&mut self) -> Task<Message> {
        if self.recovery_phrase.is_empty() {
            self.say("Show the phrase first.");
            return Task::none();
        }
        self.say("Phrase copied.");
        clipboard::write(self.recovery_phrase.clone())
    }

    fn start_restore(&mut self) {
        let phrase = self.restore_phrase.trim();
        if phrase.is_empty() {
            self.say("Paste the recovery phrase first.");
            return;
        }
        let from = self.restore_from.trim();
        if from.is_empty() {
            self.say(
                "Choose the backup folder, or its recovery file. The words alone restore nothing.",
            );
            return;
        }
        let path = sibling(&self.dir, "-restored");
        if path.join("key").exists() {
            self.say("Restored folder already exists. Open it separately or delete it first.");
            return;
        }
        let source = profile::expand_home(from);
        match ambient_cli::restore_folder(&path, phrase, &source) {
            Ok(()) => {
                self.spawn_at(
                    &path,
                    "Restored, with a new device key for this computer. That window holds the root. Revoke the old devices you no longer have.",
                );
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    fn copy_link(&mut self) -> Task<Message> {
        self.refresh_link();
        if self.contact_link.is_empty() {
            self.say("No invite link yet.");
            return Task::none();
        }
        self.say("Invite link copied. It carries the name on your card.");
        clipboard::write(self.contact_link.clone())
    }

    fn toggle_qr(&mut self) {
        self.show_qr = !self.show_qr;
        if self.show_qr && self.qr_bytes.is_none() {
            match generate_qr(&self.contact_link) {
                Ok(bytes) => self.qr_bytes = Some(bytes),
                Err(err) => {
                    self.message = err;
                    self.show_qr = false;
                }
            }
        }
    }

    fn revoke(&mut self, id: &str) {
        let Some(book) = self.notebook.as_ref() else {
            return;
        };
        match book.revoke_device(id) {
            Ok(()) => {
                self.devices = book.devices().unwrap_or_default();
                self.say("Revoked. New events are no longer sealed to that device. Notes it already wrote stay.");
                self.mark_pending();
            }
            Err(err) => self.message = err.to_string(),
        }
    }

    fn send_selection(&mut self) {
        let Some((from, to)) = self.body.selection_bounds() else {
            self.say("Select some words first.");
            return;
        };
        let text = self.body.text();
        let Some(words) = text.get(from..to) else {
            return;
        };
        let line_of = |at: usize| {
            text.get(..at)
                .map_or(0, |head| head.matches('\n').count())
                .saturating_add(1)
        };
        let part = (words.to_owned(), line_of(from), line_of(to));
        self.send_note_to_chat();
        if self.send_open {
            self.send_part = Some(part);
        }
    }

    fn send_note_to_chat(&mut self) {
        self.send_part = None;
        if self.title_text.trim().is_empty() && self.body.text().trim().is_empty() {
            self.say("Write a note first.");
            return;
        }
        if self.chats.is_empty() {
            self.say("Start a conversation before sending a note.");
            return;
        }
        if self
            .send_choice
            .as_ref()
            .is_none_or(|id| !self.chats.iter().any(|chat| &chat.id == id))
        {
            self.send_choice = self
                .chat_id
                .clone()
                .filter(|id| self.chats.iter().any(|chat| &chat.id == id))
                .or_else(|| self.chats.first().map(|chat| chat.id.clone()));
        }
        self.send_open = true;
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.detail = true;
    }

    fn confirm_send(&mut self) {
        let Some(id) = self.send_choice.clone() else {
            self.say("Choose a chat.");
            return;
        };
        if self.title_text.trim().is_empty() && self.body.text().trim().is_empty() {
            self.say("Write a note first.");
            return;
        }
        let mut text = String::new();
        if let Some((words, first, last)) = self.send_part.take() {
            let home = if self.selected.is_some() {
                self.note_writer.as_str()
            } else {
                ""
            };
            text = selection_message(&self.title_text, (first, last), home, &words);
        } else {
            if !self.title_text.is_empty() {
                text.push_str(&self.title_text);
                text.push_str("\n\n");
            }
            text.push_str(&self.body.text());
        }
        let label = self
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .map_or_else(|| "that chat".to_owned(), |chat| self.chat_name(chat));
        self.send_open = false;
        self.chat_id = Some(id.clone());
        self.say(&format!(
            "Sent to {label}. The words sync while a relay is on."
        ));
        self.mark_pending();
        self.post(lane::Job::Send {
            id,
            text,
            files: Vec::new(),
            cite: self.selected.clone(),
        });
    }

    fn add_loose_task(&mut self) -> Task<Message> {
        let typed = self.task_draft.trim().replace(['\n', '\r'], " ");
        if typed.is_empty() {
            self.say("Write the task first.");
            return Task::none();
        }
        // A day, a time, a repeat, and a priority in the words are read out of them, unless
        // that was turned off. A day picked in the calendar wins over one typed.
        let read = self.quick_reading(&typed);
        let (words, priority, typed_due) = if let Some(read) = read {
            (read.words, read.priority, read.due)
        } else {
            let (words, priority) = taskmeta::split_priority(&typed);
            (words, priority, None)
        };
        let picked = self.new_due.due().or(typed_due);
        // The date goes last among the words, ahead of a cite, which is where a due day is read.
        let mut label =
            due::Due::write(&taskmeta::with_priority(&words, priority), picked.as_ref());
        if let Some((id, title)) = self.task_cite.clone() {
            let title = title.replace(['|', '[', ']'], "");
            label = format!("{label} [[{id}|{title}]]");
        }
        if self.notebook.is_none() {
            self.say("Folder is not open.");
            return Task::none();
        }
        let line = format!("- [ ] {label}");
        let existing = self
            .catalog
            .iter()
            .find(|note| note.title == "Tasks" && !note.conflict)
            .map(|note| note.id.clone());
        let Some(id) = existing else {
            self.task_draft.clear();
            self.quick_literal = false;
            self.new_due.clear();
            self.task_cite = None;
            self.task_cite_open = false;
            self.say("Added to Tasks.");
            return self.apply_note(None, "Tasks".to_owned(), format!("{line}\n"));
        };
        let Some((body, conflict, title)) = self.task_source(&id) else {
            self.say("That note is not here.");
            return Task::none();
        };
        if conflict {
            self.show_note(&id);
            self.say("Two versions. Write the one you want to keep, then save.");
            return Task::none();
        }
        let mut next = body;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&line);
        next.push('\n');
        // The last task left "Added to Tasks." in the message. Clear it, so that a message after
        // the write means the write said something is wrong, and not that it said it last time.
        self.message.clear();
        let follow = self.write_note(&id, &title, &next);
        if self.message.is_empty() {
            self.task_draft.clear();
            self.quick_literal = false;
            self.new_due.clear();
            self.task_cite = None;
            self.task_cite_open = false;
            self.say("Added to Tasks.");
        }
        follow
    }

    fn delete_open_note(&mut self) -> Task<Message> {
        self.confirm_delete = false;
        if self.saving {
            self.say("Still saving. Try delete again in a moment.");
            return Task::none();
        }
        let Some(id) = self.selected.clone() else {
            self.discard_draft();
            self.say("Discarded.");
            return Task::none();
        };
        if self.notebook.is_none() {
            self.say("Folder is not open.");
            return Task::none();
        }
        self.saving = true;
        self.save_token = self.save_token.wrapping_add(1);
        self.unsaved
            .retain(|(key, _, _)| key.as_deref() != Some(id.as_str()));
        self.selected = None;
        self.title_text.clear();
        self.tags.clear();
        self.link.clear();
        self.refs.clear();
        self.synopsis.clear();
        self.is_list = false;
        self.status.clear();
        self.link_draft.clear();
        self.tag_draft.clear();
        self.body.load("");
        self.disk_title.clear();
        self.disk_body.clear();
        self.conflicts.clear();
        self.note_writer.clear();
        self.disarm_pause();
        self.histories.remove(&id);
        self.history_order.retain(|key| key != &id);
        if self.history_key == id {
            self.history.clear();
        }
        self.swap_history("");
        self.catalog.retain(|note| note.id != id);
        self.refresh_shown();
        self.post_side();
        self.say("Deleted. It has left the list.");
        let dir = self.dir.clone();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = write_snapshot(&dir, Some(&id), "", ambient_cli::DELETED_BODY)
                        .map(|(_id, notes)| notes);
                    let _ = sender.send(result);
                });
                receiver
                    .await
                    .unwrap_or_else(|_| Err("Delete stopped before it finished.".to_owned()))
            },
            Message::Deleted,
        )
    }

    fn finish_delete(&mut self, result: Result<Vec<NoteSummary>, String>) -> Task<Message> {
        self.saving = false;
        match result {
            Ok(notes) => {
                self.writes = self.writes.saturating_add(1);
                self.pending = true;
                if !self.install_latest() {
                    self.take_notes(notes);
                }
            }
            Err(err) => self.message = err,
        }
        if self.save_again && self.editor_dirty() {
            self.save_again = false;
            return self.start_save(true);
        }
        self.save_again = false;
        Task::none()
    }

    fn discard_draft(&mut self) {
        self.unsaved.retain(|(key, _, _)| key.is_some());
        self.title_text.clear();
        self.tags.clear();
        self.link.clear();
        self.refs.clear();
        self.synopsis.clear();
        self.is_list = false;
        self.status.clear();
        self.link_draft.clear();
        self.tag_draft.clear();
        self.body.load("");
        self.disk_title.clear();
        self.disk_body.clear();
        self.disarm_pause();
        self.confirm_delete = false;
        self.save_token = self.save_token.wrapping_add(1);
        self.histories.remove("");
        self.history_order.retain(|key| !key.is_empty());
        if self.history_key.is_empty() {
            self.clear_history();
        }
    }

    fn write_note(&mut self, id: &str, title: &str, body: &str) -> Task<Message> {
        if self.selected.as_deref() == Some(id) {
            return self.put_note_text(id, title, body);
        }
        if let Some(slot) = self
            .unsaved
            .iter_mut()
            .find(|(key, _, _)| key.as_deref() == Some(id))
        {
            title.clone_into(&mut slot.1);
            body.clone_into(&mut slot.2);
        }
        self.apply_note(Some(id.to_owned()), title.to_owned(), body.to_owned())
    }

    fn breeze_on(&self) -> bool {
        !self.loaded || self.boot_at.elapsed() < Duration::from_secs(3)
    }

    fn breeze_screen(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let phase = self.boot_at.elapsed().as_secs_f32();
        canvas(Breeze {
            phase,
            bg: ink.bg,
            ink: ink.muted,
            second: ink.accent,
            word: ink.text,
        })
        .width(Fill)
        .height(Fill)
        .into()
    }

    fn submit_unlock(&mut self) -> Task<Message> {
        let passphrase = self.unlock_input.trim().to_owned();
        if self.open_error == "this folder is locked" {
            match ambient_cli::unlock_folder(&self.dir, &passphrase) {
                Ok(()) => {
                    self.unlock_input.clear();
                    self.open_error.clear();
                    match Notebook::open(&self.dir) {
                        Ok(book) => {
                            self.notebook = Some(book);
                            self.reload();
                            self.post(lane::Job::Hello(self.dir.clone()));
                            self.post(lane::Job::Inbox);
                            self.sync_watch();
                            if let Ok(card) = ambient_cli::contact_card(&self.dir) {
                                self.my_card = card;
                            }
                            self.refresh_link();
                            self.say("Unlocked for this run. The key file on disk stays wrapped.");
                            self.pending = false;
                            self.start_relay();
                            return self.begin_sync();
                        }
                        Err(err) => self.open_error = err.to_string(),
                    }
                }
                Err(err) => self.message = err.to_string(),
            }
            return Task::none();
        }
        match ambient_cli::set_folder_unlock(&self.dir, &passphrase) {
            Ok(()) => {
                self.unlock_input.clear();
                self.say(
                    "Key file wrapped. The passphrase is not the root and not the recovery phrase.",
                );
            }
            Err(err) => self.message = err.to_string(),
        }
        Task::none()
    }

    fn finish_open(&mut self, result: Result<(), String>) -> Task<Message> {
        match result {
            Ok(()) => {
                let Some(book) = take_notebook() else {
                    "could not open this folder".clone_into(&mut self.open_error);
                    self.loaded = true;
                    return Task::none();
                };
                self.adopt_open_book(book);
                self.loaded = true;
                if self.open_error != "this folder is locked"
                    && self.net_mode == ambient_cli::NetMode::ThisComputer
                {
                    self.start_relay();
                }
                self.begin_sync()
            }
            Err(err) => {
                self.open_error = err;
                self.loaded = true;
                Task::none()
            }
        }
    }

    fn adopt_open_book(&mut self, book: Notebook) {
        let paired = !book.holds_root();
        self.notebook = Some(book);
        self.reload();
        if self.selected.is_none()
            && let Some((id, line)) = profile::load_place(&self.dir)
            && self.catalog.iter().any(|note| note.id == id)
        {
            self.show_note(&id);
            self.body.place_line(line);
        }
        if let Some(side) = lane::take_side() {
            self.apply_side(side);
        }
        if let Some(rows) = lane::take_inbox() {
            self.apply_inbox(&rows);
        }
        self.post(lane::Job::Hello(self.dir.clone()));
        self.sync_watch();
        if let Ok(card) = ambient_cli::contact_card(&self.dir) {
            self.my_card = card;
        }
        self.refresh_link();
        self.devices = self
            .notebook
            .as_ref()
            .and_then(|book| book.devices_held().ok())
            .unwrap_or_default();
        if self.device_draft.is_empty()
            && let Some(label) = self
                .devices
                .iter()
                .find(|device| device.current)
                .map(|device| device.label.clone())
        {
            self.device_draft = label;
            self.persist_profile();
        }
        if let Ok(setting) = ambient_cli::net_setting(&self.dir) {
            self.net_mode = setting.mode;
            self.pin_draft = setting.pin;
            self.backup_draft = setting.backup;
        }
        self.pending = ambient_cli::has_unsent(&self.dir).unwrap_or(false);
        if paired && self.notes.is_empty() && self.seen {
            self.say(
                "Paired device. It does not hold the root. It syncs on its own while the relay is on.",
            );
        }
        if !self.seen {
            self.welcome = Some(WelcomeStep::Phrase);
            self.show_phrase();
        }
    }

    fn finish_save(
        &mut self,
        token: u64,
        result: Result<(String, Vec<NoteSummary>), String>,
        title: String,
        body: String,
    ) -> Task<Message> {
        self.saving = false;
        let current = token == self.save_token;
        match result {
            Ok((id, notes)) => {
                if current && self.selected.is_none() {
                    if self.history_key.is_empty() {
                        self.history_key.clone_from(&id);
                    }
                    self.selected = Some(id);
                }
                if current && self.title_text == title && self.stored_body() == body {
                    self.disk_title = title;
                    self.disk_body = body;
                    self.disarm_pause();
                }
                self.writes = self.writes.saturating_add(1);
                self.pending = true;
                if self.install_latest() {
                    self.post_side();
                    if self.screen == Screen::Tasks {
                        self.rebuild_tasks();
                    }
                } else {
                    self.take_notes(notes);
                }
                if current
                    && self.editor_dirty()
                    && (self.save_again
                        || self
                            .edited_at
                            .is_some_and(|at| at.elapsed() >= Duration::from_millis(700)))
                {
                    self.save_again = false;
                    return self.start_save(true);
                }
                self.save_again = false;
            }
            Err(err) => {
                self.message = err;
                if current && self.save_again && self.editor_dirty() {
                    self.save_again = false;
                    return self.start_save(true);
                }
                self.save_again = false;
            }
        }
        self.take_pending_chapter()
    }

    fn finish_applied(&mut self, result: Result<Vec<NoteSummary>, String>) -> Task<Message> {
        match result {
            Ok(notes) => {
                self.writes = self.writes.saturating_add(1);
                self.pending = true;
                if self.install_latest() {
                    self.post_side();
                    // The tasks come from the notebook that was just installed. Without this the
                    // tab kept showing the old list until it was left and opened again.
                    if self.screen == Screen::Tasks {
                        self.rebuild_tasks();
                    }
                } else {
                    self.take_notes(notes);
                }
            }
            Err(err) => self.message = err,
        }
        Task::none()
    }

    fn take_notes(&mut self, notes: Vec<NoteSummary>) {
        if self
            .tag
            .as_ref()
            .is_some_and(|tag| !notes.iter().any(|note| in_group(&note.tags, tag)))
        {
            self.tag = None;
        }
        self.catalog = notes;
        self.refresh_entries();
        self.refresh_shown();
        self.post_side();
        if self.screen == Screen::Tasks {
            self.rebuild_tasks();
        }
    }

    /// A group as it is written in the tags, with the capitals the person gave it, from its key.
    fn group_display(&self, key: &str) -> String {
        let count = tag_path(key).len();
        for note in &self.catalog {
            for tag in &note.tags {
                let parts = tag_path(tag);
                if parts.len() >= count && group_key(parts.get(..count).unwrap_or(&[])) == key {
                    return parts.get(..count).unwrap_or(&[]).join("/");
                }
            }
        }
        key.to_owned()
    }

    /// The tags of a note with the group `from` (a key) put at `to` instead. A tag in the group
    /// keeps what follows the group's name. A tag that lands on one the note already has is kept
    /// once. `None` when nothing changed.
    fn moved_tags(tags: &[String], from: &str, to: &str) -> Option<Vec<String>> {
        let count = tag_path(from).len();
        let mut changed = false;
        let mut out: Vec<String> = Vec::new();
        for tag in tags {
            let parts = tag_path(tag);
            let head = parts.get(..count).unwrap_or(&[]);
            let next = if parts.len() >= count && group_key(head) == from {
                changed = true;
                let mut joined = vec![to];
                joined.extend(parts.get(count..).unwrap_or(&[]).iter().copied());
                joined.join("/")
            } else {
                tag.clone()
            };
            if !out.iter().any(|have| have.eq_ignore_ascii_case(&next)) {
                out.push(next);
            }
        }
        changed.then_some(out)
    }

    /// How many notes have a tag in the group `key`.
    fn group_size(&self, key: &str) -> usize {
        self.catalog
            .iter()
            .filter(|note| in_group(&note.tags, key))
            .count()
    }

    fn rename_save(&mut self) -> Task<Message> {
        let Some((from, typed)) = self.rename.clone() else {
            return Task::none();
        };
        let Some(to) = clean_tag(&typed) else {
            self.say("Write the new name of the group.");
            return Task::none();
        };
        if group_key(&tag_path(&to)) == from && to == self.group_display(&from) {
            self.rename = None;
            return Task::none();
        }
        let mut writes: Vec<(String, String, String)> = Vec::new();
        let mut skipped = 0_usize;
        let ids: Vec<String> = self
            .catalog
            .iter()
            .filter(|note| in_group(&note.tags, &from))
            .map(|note| note.id.clone())
            .collect();
        for id in ids {
            if self.selected.as_deref() == Some(id.as_str()) {
                // The note in the editor changes in the editor, and saves as any edit does.
                if let Some(tags) = Self::moved_tags(&self.tags, &from, &to) {
                    self.tags = tags;
                    self.arm_pause();
                }
                continue;
            }
            let Some((body, conflict, title)) = self.task_source(&id) else {
                continue;
            };
            if conflict {
                skipped += 1;
                continue;
            }
            let (prose, mut meta) = ambient_cli::split_note_meta(&body);
            if let Some(tags) = Self::moved_tags(&meta.tags, &from, &to) {
                meta.tags = tags;
                let sealed = ambient_cli::join_meta(&prose, &meta);
                writes.push((id, title, sealed));
            }
        }
        self.rename_group_notes(&from, &to, &mut writes);
        self.move_local_group(&from, &to);
        self.rename = None;
        self.say(&if skipped == 0 {
            format!("Renamed to {to}.")
        } else {
            format!("Renamed to {to}. {skipped} note(s) with two versions were left as they are.")
        });
        if writes.is_empty() {
            return Task::none();
        }
        for (id, title, body) in &writes {
            if let Some(slot) = self
                .unsaved
                .iter_mut()
                .find(|(key, _, _)| key.as_deref() == Some(id.as_str()))
            {
                title.clone_into(&mut slot.1);
                body.clone_into(&mut slot.2);
            }
        }
        self.apply_notes(writes)
    }

    /// The notes of the group renamed, and of the groups inside it, are named by their group, so
    /// they take its new name. A note of a group that already has one is left beside it.
    fn rename_group_notes(
        &mut self,
        from: &str,
        to: &str,
        writes: &mut Vec<(String, String, String)>,
    ) {
        let target = group_key(&tag_path(to));
        let held: Vec<(String, String)> = self
            .catalog
            .iter()
            .filter(|note| is_group_note(note))
            .filter_map(|note| {
                let key = group_note_key(&note.title)?;
                let rest = if key == from {
                    ""
                } else {
                    key.strip_prefix(from)?.strip_prefix('/')?
                };
                let new = if rest.is_empty() {
                    target.clone()
                } else {
                    format!("{target}/{rest}")
                };
                Some((note.id.clone(), group_note_title(&new)))
            })
            .collect();
        for (id, title) in held {
            if self.catalog.iter().any(|note| note.title == title) {
                continue;
            }
            let Some((body, conflict, _)) = self.task_source(&id) else {
                continue;
            };
            if !conflict {
                writes.push((id, title, body));
            }
        }
    }

    /// The things this computer keeps about a group by its key follow it to the new name: the
    /// order set by hand, which groups are folded, and the group in view.
    fn move_local_group(&mut self, from: &str, to: &str) {
        let target = group_key(&tag_path(to));
        let rekey = |key: &str| -> Option<String> {
            if key == from {
                Some(target.clone())
            } else {
                key.strip_prefix(from)
                    .filter(|rest| rest.starts_with('/'))
                    .map(|rest| format!("{target}{rest}"))
            }
        };
        let mut orders: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (key, ids) in std::mem::take(&mut self.orders) {
            let key = rekey(&key).unwrap_or(key);
            let slot = orders.entry(key).or_default();
            for id in ids {
                if !slot.contains(&id) {
                    slot.push(id);
                }
            }
        }
        self.orders = orders;
        self.folded = std::mem::take(&mut self.folded)
            .into_iter()
            .map(|key| rekey(&key).unwrap_or(key))
            .collect();
        if let Some(tag) = self.tag.clone()
            && let Some(key) = rekey(&group_key(&tag_path(&tag)))
        {
            self.tag = Some(key);
        }
        if let Err(err) = profile::store_order(&self.dir, &self.orders) {
            self.say(&err);
        }
        if let Err(err) = profile::store_folds(&self.dir, &self.folded) {
            self.say(&err);
        }
    }

    fn rename_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let (from, typed) = self.rename.clone().unwrap_or_default();
        let target = clean_tag(&typed).map(|name| group_key(&tag_path(&name)));
        let size = self.group_size(&from);
        let note = match target {
            Some(key) if key != from && self.group_size(&key) > 0 => {
                "A group with that name is here. The notes are joined into it.".to_owned()
            }
            _ => format!(
                "{size} {} change. Groups inside it keep their names under the new one.",
                if size == 1 { "note" } else { "notes" }
            ),
        };
        container(
            column![
                text("Rename or merge a group").font(serif()).size(18),
                text(note).size(12).color(ink.muted),
                text_input("New name", &typed)
                    .id(iced::widget::Id::new("rename-input"))
                    .on_input(Message::RenameText)
                    .on_submit(Message::RenameSave)
                    .padding(10)
                    .width(Fill)
                    .style(field_style),
                row![
                    ghost_label("Cancel", Message::CloseOverlays),
                    space().width(Fill),
                    action_label("Rename", Message::RenameSave),
                ]
                .align_y(iced::Alignment::Center),
            ]
            .spacing(10),
        )
        .width(Fill)
        .max_width(420)
        .padding(18)
        .style(card_style)
        .into()
    }

    /// Write several notes in one go, in the background.
    fn apply_notes(&self, writes: Vec<(String, String, String)>) -> Task<Message> {
        #[cfg(test)]
        for (id, title, body) in &writes {
            tests_support::record_write(Some(id), title, body);
        }
        let dir = self.dir.clone();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let mut last = Err("Nothing to write.".to_owned());
                    for (id, title, body) in &writes {
                        last = write_snapshot(&dir, Some(id), title, body).map(|(_, notes)| notes);
                        if last.is_err() {
                            break;
                        }
                    }
                    let _ = sender.send(last);
                });
                receiver
                    .await
                    .unwrap_or_else(|_| Err("Save stopped before it finished.".to_owned()))
            },
            Message::Applied,
        )
    }

    fn apply_note(&self, id: Option<String>, title: String, body: String) -> Task<Message> {
        #[cfg(test)]
        tests_support::record_write(id.as_deref(), &title, &body);
        let dir = self.dir.clone();
        Task::perform(
            async move {
                let (sender, receiver) = iced::futures::channel::oneshot::channel();
                std::thread::spawn(move || {
                    let result = write_snapshot(&dir, id.as_deref(), &title, &body)
                        .map(|(_id, notes)| notes);
                    let _ = sender.send(result);
                });
                receiver
                    .await
                    .unwrap_or_else(|_| Err("Save stopped before it finished.".to_owned()))
            },
            Message::Applied,
        )
    }

    fn persist_profile(&mut self) {
        let profile = profile::Profile {
            device: self.device_draft.clone(),
            name: self.your_name.clone(),
            line: self.card_line.clone(),
            appearance: self.appearance,
            seen: self.seen,
            backup_to: self.backup_to.clone(),
            backup_at: self.backup_at,
            backup_plan: self.backup_plan,
            backup_problem: self.backup_problem.clone(),
            hour12: self.hour12,
            week_monday: self.week_monday,
            home_zone: self.home_zone.clone(),
            writing: self.writing,
            motion: self.motion,
            accent: self.accent,
        };
        if let Err(err) = profile::store_profile(&self.dir, &profile) {
            self.message = err;
        }
    }

    fn persist_names(&mut self) {
        let mut names: Vec<(String, String)> = self
            .aliases
            .iter()
            .map(|(id, name)| (id.clone(), name.clone()))
            .collect();
        for (key, name) in &self.people {
            names.push((format!("key:{key}"), name.clone()));
        }
        for (key, line) in &self.card_lines {
            names.push((format!("line:{key}"), line.clone()));
        }
        if let Err(err) = profile::store_names(&self.dir, &names) {
            self.message = err;
        }
    }

    fn refresh_link(&mut self) {
        if self.notebook.is_none() {
            return;
        }
        if let Ok(link) = ambient_cli::contact_link(&self.dir)
            && link != self.contact_link
        {
            self.show_qr = false;
            self.qr_bytes = None;
            self.contact_link = link;
        }
        if let Ok(key) = ambient_cli::contact_key(&self.dir) {
            self.contact_key = key;
        }
    }

    fn accept_offer(&mut self, link: &str) {
        let Some(face) = ambient_cli::offered_card(link) else {
            return;
        };
        let mut wrote = false;
        if self
            .people
            .get(&face.key)
            .is_none_or(|name| name.trim().is_empty())
        {
            self.people.insert(face.key.clone(), face.name);
            wrote = true;
        }
        if !face.line.is_empty() && !self.card_lines.contains_key(&face.key) {
            self.card_lines.insert(face.key, face.line);
            wrote = true;
        }
        if wrote {
            self.persist_names();
        }
    }

    fn remember_alias(&mut self, id: &str, text: String) {
        let one = self
            .chats
            .iter()
            .find(|chat| chat.id == id && chat.members <= 2)
            .and_then(|chat| chat.others.first().cloned());
        if text.trim().is_empty() {
            self.aliases.remove(id);
            if let Some(key) = one {
                self.people.remove(&key);
            }
        } else {
            if let Some(key) = one {
                self.people.insert(key, text.clone());
            }
            self.aliases.insert(id.to_owned(), text);
        }
        self.persist_names();
    }

    fn remember_person(&mut self, key: &str, text: String) {
        if text.trim().is_empty() {
            self.people.remove(key);
        } else {
            self.people.insert(key.to_owned(), text);
        }
        self.persist_names();
    }

    /// Name each member of `id` who was not already in `before`. This computer only.
    fn name_new_people(&mut self, id: &str, name: &str, before: &[String]) {
        if name.trim().is_empty() {
            return;
        }
        let Ok(chats) = ambient_cli::list_conversations(&self.dir) else {
            return;
        };
        let Some(chat) = chats.into_iter().find(|chat| chat.id == id) else {
            return;
        };
        let mut wrote = false;
        for key in chat.others {
            if before.iter().any(|old| old == &key) {
                continue;
            }
            self.people.insert(key, name.to_owned());
            wrote = true;
        }
        if wrote {
            self.persist_names();
        }
    }

    fn finish_onboarding(&mut self) -> Task<Message> {
        let device = self.device_draft.trim().to_owned();
        if device.is_empty() {
            self.say("Name this computer.");
            return Task::none();
        }
        if device.len() > 32 {
            self.say("Use a shorter name for this computer. 32 bytes is the limit.");
            return Task::none();
        }
        let name = self.name_draft.trim().to_owned();
        if name.is_empty() {
            self.say("Say what the card should call you.");
            return Task::none();
        }
        let line = self.line_draft.trim().to_owned();
        if self.dir.join("key").exists() {
            self.say("This folder already has a notebook.");
            return Task::none();
        }
        match Notebook::create_with_label(&self.dir, &device) {
            Ok(book) => {
                self.device_draft = device;
                self.your_name = name;
                self.name_draft.clone_from(&self.your_name);
                self.card_line = line;
                self.line_draft.clone_from(&self.card_line);
                self.seen = false;
                self.persist_profile();
                self.open_error.clear();
                self.adopt_open_book(book);
                self.loaded = true;
                if self.net_mode == ambient_cli::NetMode::ThisComputer {
                    self.start_relay();
                }
                self.begin_sync()
            }
            Err(err) => {
                self.message = err.to_string();
                Task::none()
            }
        }
    }

    fn export_notes(&mut self) -> Task<Message> {
        let Some(book) = self.notebook.as_ref() else {
            self.say("Nothing to export yet.");
            return Task::none();
        };
        let mut notes = Vec::new();
        if let Err(err) = book.visit_held(|id, title, body, _conflict| {
            notes.push((id.to_owned(), title.to_owned(), body.to_owned()));
        }) {
            self.message = err.to_string();
            return Task::none();
        }
        if self.editor_dirty() {
            if let Some(id) = &self.selected {
                if let Some(slot) = notes.iter_mut().find(|(note_id, _, _)| note_id == id) {
                    slot.1.clone_from(&self.title_text);
                    slot.2 = self.stored_body();
                }
            } else if !self.title_text.is_empty() || !self.stored_body().is_empty() {
                notes.push((
                    "unsaved".to_owned(),
                    self.title_text.clone(),
                    self.stored_body(),
                ));
            }
        }
        match profile::export_notes(&self.dir, &notes) {
            Ok(path) => self.say(&format!("Exported to {}.", path.display())),
            Err(err) => self.message = err,
        }
        Task::none()
    }

    fn wipe_notebook(&mut self) -> Task<Message> {
        if self.wipe_draft.trim() != "delete" {
            self.say("Type delete to erase this notebook.");
            return Task::none();
        }
        if self.saving {
            self.say("Still saving. Try again in a moment.");
            return Task::none();
        }
        self.notebook = None;
        let wiped = {
            let _notes = notes_lock();
            let _chat = chat_lock();
            profile::wipe_folder(&self.dir)
        };
        if let Err(err) = wiped {
            self.message = err;
            return Task::none();
        }
        self.reset_after_wipe();
        Task::none()
    }

    /// What this computer kept beside the notes, which belonged to the notebook that was erased.
    fn forget_local_choices(&mut self) {
        self.my_words.clear();
        self.orders.clear();
        self.folded.clear();
        self.pinned.clear();
        self.hidden_props.clear();
        self.backup_plan = backups::Plan::BY_HAND;
        self.backup_problem.clear();
        self.habit_log.clear();
        self.habits.clear();
        self.habit_open = None;
        self.graph_group = None;
        self.drafts.clear();
        self.done_on.clear();
    }

    fn reset_after_wipe(&mut self) {
        // The words in the personal dictionary are from the notes that were just erased. They
        // must not be written back into the next notebook's file.
        self.forget_local_choices();
        self.spotlight = false;
        self.held_repeat = None;
        self.task_pick = None;
        self.list_drag = None;
        self.share_words();
        self.focus = false;
        self.slide_bar.jump(true);
        self.slide_panels.jump(true);
        self.catalog.clear();
        self.notes.clear();
        self.tasks.clear();
        self.query.clear();
        self.tag = None;
        self.selected = None;
        self.title_text.clear();
        self.tags.clear();
        self.link.clear();
        self.refs.clear();
        self.drop_entries();
        self.status.clear();
        self.link_draft.clear();
        self.tag_draft.clear();
        self.body.load("");
        self.disk_title.clear();
        self.disk_body.clear();
        self.conflicts.clear();
        self.note_writer.clear();
        self.chats.clear();
        self.chat.clear();
        self.chat_id = None;
        self.devices.clear();
        self.draft_editor = text_editor::Content::new();
        self.my_card.clear();
        self.their_card.clear();
        self.unsaved.clear();
        self.recovery_phrase.clear();
        self.restore_phrase.clear();
        self.restore_from.clear();
        self.contact_link.clear();
        self.show_qr = false;
        self.qr_bytes = None;
        self.pending_files.clear();
        self.task_draft.clear();
        self.task_query.clear();
        self.task_rename = None;
        self.task_rename_text.clear();
        self.chat_last.clear();
        self.chat_cited.clear();
        self.chat_texts.clear();
        self.chat_count.clear();
        self.seen_count.clear();
        self.chat_query.clear();
        self.hide_done = false;
        self.confirm_clear = false;
        self.edit_due.clear();
        self.find_open = false;
        self.find_query.clear();
        self.find_at = usize::MAX;
        self.command_down = false;
        self.shift_down = false;
        self.pointer_down = false;
        self.drag_from = None;
        self.last_press = None;
        self.note_search = false;
        self.task_search = false;
        self.chat_search = false;
        self.invite_pick = None;
        self.call_draft.clear();
        self.wipe_draft.clear();
        self.aliases.clear();
        self.people.clear();
        self.your_name.clear();
        self.name_draft.clear();
        self.card_line.clear();
        self.line_draft.clear();
        self.card_lines.clear();
        self.device_draft.clear();
        self.appearance = profile::Appearance::Dark;
        self.seen = true;
        self.welcome = None;
        self.clear_history();
        self.histories.clear();
        self.history_order.clear();
        self.history_key.clear();
        self.open_error.clear();
        self.message.clear();
        self.disarm_pause();
        self.saving = false;
        self.save_again = false;
        self.pending = false;
        self.screen = Screen::Notes;
        self.sheet = Sheet::None;
        self.detail = false;
        self.confirm_delete = false;
        self.send_open = false;
        self.save_token = self.save_token.wrapping_add(1);
        self.loaded = true;
        self.boot_at = Instant::now();
        self.breeze_frame = 0;
    }

    fn onboarding_screen(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let width = (self.size.width - 64.0).clamp(280.0, 440.0);
        container(
            column![
                text("Welcome").font(serif()).size(40),
                text("Name this computer, then the card an invite will offer.")
                    .size(16)
                    .color(ink.muted),
                column![
                    text("This computer").size(13).color(ink.muted),
                    text_input("A short name, like laptop", &self.device_draft)
                        .on_input(Message::DeviceDraft)
                        .padding(12)
                        .style(field_style),
                    text("Saved with this computer. It is not the name on the card.")
                        .size(13)
                        .color(ink.muted),
                ]
                .spacing(8),
                column![
                    text("Your name").size(13).color(ink.muted),
                    text_input("What should people see?", &self.name_draft)
                        .on_input(Message::NameDraft)
                        .padding(12)
                        .style(field_style),
                    text("This goes on the link you send. It is signed by your key.")
                        .size(13)
                        .color(ink.muted),
                ]
                .spacing(8),
                column![
                    text("One line").size(13).color(ink.muted),
                    text_input("Optional. A sentence.", &self.line_draft)
                        .on_input(Message::LineDraft)
                        .padding(12)
                        .style(field_style),
                    text("You can leave this blank.").size(13).color(ink.muted),
                ]
                .spacing(8),
                column![
                    text("Look").size(13).color(ink.muted),
                    self.appearance_row(),
                ]
                .spacing(8),
                action_label("Continue", Message::FinishOnboarding),
                text(self.message.as_str()).size(13).color(ink.muted),
            ]
            .spacing(22)
            .width(width),
        )
        .center(Fill)
        .padding(32)
        .into()
    }

    fn welcome_screen(&self) -> Element<'_, Message> {
        let page = match self.welcome {
            Some(WelcomeStep::Guide) => self.guide_screen(),
            Some(WelcomeStep::Backup) => self.backup_screen(),
            _ => self.phrase_screen(),
        };
        container(vscroll(page).width(Fill).height(Fill))
            .padding(32)
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn phrase_screen(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let width = (self.size.width - 64.0).clamp(280.0, 520.0);
        let mut body = column![
            text("Recovery phrase").font(serif()).size(40),
            text("These 24 words are your identity. With a backup they bring your notes back on a new computer, and on their own they restore nothing. They are not a passphrase. A passphrase is optional. It only locks the key file on this computer, and you can set it later in Settings.")
                .size(16)
                .color(ink.muted),
        ]
        .spacing(16)
        .width(width);
        if self.recovery_phrase.is_empty() {
            body = body.push(text(self.message.as_str()).size(14).color(ink.muted));
            body = body.push(action_label("Show recovery phrase", Message::ShowPhrase));
        } else {
            body = body.push(
                container(text(&self.recovery_phrase).size(16))
                    .padding(14)
                    .width(Fill)
                    .style(field_well),
            );
            body = body.push(
                row![
                    ghost_label("Copy phrase", Message::CopyPhrase),
                    action_label("I've stored it", Message::WelcomeStored),
                ]
                .spacing(8),
            );
            body = body.push(
                text("Store it offline. Settings can show it again.")
                    .size(13)
                    .color(ink.muted),
            );
        }
        container(body)
            .width(Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .into()
    }

    fn guide_screen(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let width = (self.size.width - 64.0).clamp(280.0, 560.0);
        container(
            column![
                text("Before the notes").font(serif()).size(40),
                text("The card is ready. Settings holds the rest.")
                    .size(16)
                    .color(ink.muted),
                self.guide_card(),
                guide_line(
                    "Passphrase",
                    "Optional. Settings, then Devices. It locks the key file on this computer. It is not the recovery phrase, and this welcome does not ask for one.",
                ),
                guide_line(
                    "Devices",
                    "This computer already has a name. Another computer can pair later. Revoke stops new notes from a computer you no longer use. Notes it already wrote stay.",
                ),
                guide_line(
                    "Recovery",
                    "The phrase is in Settings if you need to copy it again. Restoring on a new computer needs the phrase and a backup, and makes a new device key.",
                ),
                guide_line(
                    "Your notes",
                    "Export a copy into this folder, or erase this computer's notebook. Erasing does not reach another computer.",
                ),
                guide_line(
                    "People",
                    "What you call someone stays on this computer. Their link can offer their name. If you already typed one, yours stays.",
                ),
                guide_line(
                    "Chat",
                    "Either you paste their link and start, or you send yours and wait. The words can sync. A file stays on this computer.",
                ),
                action_label("Open the notebook", Message::WelcomeDone),
            ]
            .spacing(18)
            .width(width),
        )
        .width(Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .into()
    }

    fn settings_sheet(&self) -> Element<'_, Message> {
        let width = (self.size.width - self.gutter_x() * 2.0 - 24.0).clamp(280.0, 640.0);
        container(
            vscroll(
                container(
                    column![
                        Self::sheet_title("Settings"),
                        self.settings_jumps(),
                        Self::section("settings-card", self.card_section()),
                        Self::section("settings-appearance", self.appearance_section()),
                        Self::section("settings-writing", self.writing_section()),
                        Self::section("settings-spelling", self.spelling_section()),
                        Self::section("settings-time", self.time_section()),
                        Self::section("settings-devices", self.devices_sheet()),
                        Self::section("settings-recovery", self.recovery_sheet()),
                        Self::section("settings-people", self.people_section()),
                        Self::section("settings-backup", self.backup_section()),
                        Self::section("settings-notes", self.data_section()),
                        Self::section("settings-keys", Self::keys_section()),
                    ]
                    .spacing(16)
                    .width(width)
                    .padding(iced::Padding {
                        top: 4.0,
                        right: 0.0,
                        bottom: 36.0,
                        left: 0.0,
                    }),
                )
                .width(Fill)
                .align_x(iced::alignment::Horizontal::Center),
            )
            .id(iced::widget::Id::new("settings-scroll"))
            .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .into()
    }

    /// A section of Settings with a name the jump links can find it by.
    fn section<'a>(name: &'static str, body: Element<'a, Message>) -> Element<'a, Message> {
        container(body)
            .id(iced::widget::Id::new(name))
            .width(Fill)
            .into()
    }

    /// The links to the sections, for a window with no panel on the left to hold them.
    fn settings_jumps(&self) -> Element<'_, Message> {
        if !self.compact() {
            return space().height(0).into();
        }
        let mut links = row![].spacing(4);
        for (name, label) in SETTINGS_SECTIONS {
            links = links.push(ghost_label(label, Message::SettingsJump(name)));
        }
        links.wrap().vertical_spacing(4).into()
    }

    /// The left panel while Settings is open: a link to each section, which scrolls to it.
    fn settings_index(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut list = column![text("SETTINGS").size(11).color(ink.muted)]
            .spacing(2)
            .width(Fill);
        for (name, label) in SETTINGS_SECTIONS {
            list = list.push(
                button(text(label).size(14).width(Fill))
                    .width(Fill)
                    .padding([7, 10])
                    .on_press(Message::SettingsJump(name))
                    .style(list_row(false)),
            );
        }
        vscroll(list).height(Fill).width(Fill).into()
    }

    /// The keys, since most of them have no button to find them by.
    fn keys_section() -> Element<'static, Message> {
        const KEYS: [(&str, &str); 22] = [
            ("Ctrl or Cmd + P", "Find a note or run any action"),
            ("Ctrl or Cmd + J", "Quick capture a note or a task"),
            ("Up or Down", "Pick the task before or after, on Tasks"),
            ("Enter", "Check or uncheck the picked task"),
            (
                "Alt + Up or Down",
                "The note or conversation before or after. On Tasks it moves the picked task",
            ),
            ("Ctrl or Cmd + S", "Save the note now"),
            ("Ctrl or Cmd + N", "A new note"),
            ("Ctrl or Cmd + F", "Find in the note"),
            ("Ctrl or Cmd + .", "Write without distractions, or leave it"),
            ("Ctrl or Cmd + Z", "Undo"),
            ("Ctrl or Cmd + Shift + Z", "Redo"),
            ("Ctrl or Cmd + B", "Bold"),
            ("Ctrl or Cmd + I", "Italic"),
            ("Ctrl or Cmd + K", "Link"),
            ("Ctrl or Cmd + E", "Code"),
            ("Ctrl or Cmd + Shift + X", "Strike"),
            ("Ctrl or Cmd + Shift + H", "Highlight"),
            ("Tab", "Nest a list item, or every one you have selected"),
            ("Shift + Tab", "Bring a list item out one level"),
            (
                "Enter on an empty item",
                "End the list, or step a nested item out",
            ),
            (
                "Ctrl or Cmd + Shift + D",
                "Add the underlined word to your dictionary",
            ),
            ("Enter in the title", "Start writing"),
        ];
        let mut rows = column![].spacing(8);
        for (keys, does) in KEYS {
            rows = rows.push(
                row![
                    text(keys).size(14).width(210),
                    text(does).size(14).width(Fill),
                ]
                .spacing(12),
            );
        }
        settings_card("Keys", rows.into())
    }

    fn card_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        column![
            wallet_pass(&self.your_name, &self.card_line, &self.contact_key),
            container(
                column![
                    text("This name goes with the link you send. It is signed by your key. Changing it does not make a new key.")
                        .size(14)
                        .color(ink.muted),
                    text_input("Your name", &self.name_draft)
                        .on_input(Message::NameDraft)
                        .padding(12)
                        .style(field_style),
                    text_input("One line, optional", &self.line_draft)
                        .on_input(Message::LineDraft)
                        .padding(12)
                        .style(field_style),
                ]
                .spacing(10),
            )
            .padding(20)
            .width(Fill)
            .style(section_card),
        ]
        .spacing(14)
        .into()
    }

    fn guide_card(&self) -> Element<'_, Message> {
        let ink = self.ink();
        if self.contact_key.is_empty() {
            return space().height(0).into();
        }
        column![
            wallet_pass(&self.your_name, &self.card_line, &self.contact_key),
            text("This is what their computer can store when you send the link.")
                .size(14)
                .color(ink.muted),
        ]
        .spacing(10)
        .into()
    }

    fn appearance_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        settings_card(
            "Appearance",
            column![
                text("Light, dark, or the same as this computer.")
                    .size(14)
                    .color(ink.muted),
                self.appearance_row(),
                text("Movement: panels sliding, a page fading in when the tab changes.")
                    .size(14)
                    .color(ink.muted),
                self.motion_row(),
                text("Accent color: buttons, links, and what is chosen.")
                    .size(14)
                    .color(ink.muted),
                self.accent_row(),
            ]
            .spacing(12)
            .into(),
        )
    }

    /// A round swatch for each accent, in the color it has on the theme in use.
    fn accent_row(&self) -> Element<'_, Message> {
        let dark = self.is_dark();
        let mut swatches = row![].spacing(10).align_y(iced::Alignment::Center);
        for each in accent::ALL {
            let chosen = self.accent == each;
            let color = each.color(dark);
            let ring = self.ink().text;
            swatches = swatches.push(hover_label(
                button(
                    container(space())
                        .width(24)
                        .height(24)
                        .style(move |_theme: &Theme| container::Style {
                            background: Some(iced::Background::Color(color)),
                            border: iced::Border {
                                radius: 12.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                )
                .padding(3)
                .on_press(Message::PickAccent(each))
                .style(move |_theme: &Theme, _status| button::Style {
                    background: None,
                    border: iced::Border {
                        radius: 16.0.into(),
                        width: if chosen { 2.0 } else { 0.0 },
                        color: ring,
                    },
                    ..Default::default()
                }),
                each.name(),
            ));
        }
        swatches.wrap().vertical_spacing(6).into()
    }

    fn motion_row(&self) -> Element<'_, Message> {
        let system = if self.system_still {
            "System (less motion)"
        } else {
            "System"
        };
        row![
            choice_button(
                system,
                self.motion == profile::Motion::System,
                Message::PickMotion(profile::Motion::System),
            ),
            choice_button(
                "On",
                self.motion == profile::Motion::On,
                Message::PickMotion(profile::Motion::On),
            ),
            choice_button(
                "Off",
                self.motion == profile::Motion::Off,
                Message::PickMotion(profile::Motion::Off),
            ),
        ]
        .spacing(8)
        .width(Fill)
        .into()
    }

    /// How the writing page looks: the typeface, how big, how wide, and how close the lines are.
    fn writing_section(&self) -> Element<'_, Message> {
        use profile::{Density, WriteFont, WriteSize, WriteWidth};
        let ink = self.ink();
        let w = self.writing;
        let pick = |label: &'static str, on: bool, pick: WritingPick| {
            choice_button(label, on, Message::PickWriting(pick))
        };
        let label = |words: &'static str| text(words).size(13).color(ink.muted);
        let sample = text("The quick brown fox jumps over the lazy dog.")
            .font(if w.font == WriteFont::Serif {
                serif()
            } else {
                sans()
            })
            .size(w.size.px());
        settings_card(
            "Writing",
            column![
                text("How a note looks as you write it. It does not change the notes.")
                    .size(14)
                    .color(ink.muted),
                label("Typeface"),
                row![
                    pick(
                        "Sans",
                        w.font == WriteFont::Sans,
                        WritingPick::Font(WriteFont::Sans)
                    ),
                    pick(
                        "Serif",
                        w.font == WriteFont::Serif,
                        WritingPick::Font(WriteFont::Serif)
                    ),
                ]
                .spacing(8),
                label("Text size"),
                row![
                    pick(
                        "Small",
                        w.size == WriteSize::Small,
                        WritingPick::Size(WriteSize::Small)
                    ),
                    pick(
                        "Medium",
                        w.size == WriteSize::Medium,
                        WritingPick::Size(WriteSize::Medium)
                    ),
                    pick(
                        "Large",
                        w.size == WriteSize::Large,
                        WritingPick::Size(WriteSize::Large)
                    ),
                    pick(
                        "Largest",
                        w.size == WriteSize::Largest,
                        WritingPick::Size(WriteSize::Largest)
                    ),
                ]
                .spacing(8),
                label("Line width"),
                row![
                    pick(
                        "Narrow",
                        w.width == WriteWidth::Narrow,
                        WritingPick::Width(WriteWidth::Narrow)
                    ),
                    pick(
                        "Medium",
                        w.width == WriteWidth::Medium,
                        WritingPick::Width(WriteWidth::Medium)
                    ),
                    pick(
                        "Wide",
                        w.width == WriteWidth::Wide,
                        WritingPick::Width(WriteWidth::Wide)
                    ),
                ]
                .spacing(8),
                label("Line spacing"),
                row![
                    pick(
                        "Comfortable",
                        w.density == Density::Comfortable,
                        WritingPick::Density(Density::Comfortable)
                    ),
                    pick(
                        "Compact",
                        w.density == Density::Compact,
                        WritingPick::Density(Density::Compact)
                    ),
                ]
                .spacing(8),
                sample,
            ]
            .spacing(10)
            .into(),
        )
    }

    /// The words added to the spellchecker: find one, add one, take one out.
    fn spelling_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let find = self.words_find.trim().to_lowercase();
        let shown: Vec<&String> = self
            .my_words
            .iter()
            .filter(|word| find.is_empty() || word.contains(&find))
            .collect();
        let mut list = column![].spacing(2);
        for word in shown.iter().take(WORDS_SHOWN) {
            list = list.push(
                row![
                    text((*word).clone()).size(14).width(Fill),
                    ghost_label_owned("Remove".to_owned(), Message::WordRemove((*word).clone())),
                ]
                .align_y(iced::Alignment::Center),
            );
        }
        let summary = if self.my_words.is_empty() {
            "No words yet. Put the cursor in an underlined word and press Ctrl or Cmd + Shift + D, or type one above."
                .to_owned()
        } else if shown.is_empty() {
            "No word matches.".to_owned()
        } else if shown.len() > WORDS_SHOWN {
            format!(
                "{} words match. The first {WORDS_SHOWN} are shown; search to narrow them.",
                shown.len()
            )
        } else {
            format!(
                "{} {}.",
                self.my_words.len(),
                if self.my_words.len() == 1 {
                    "word"
                } else {
                    "words"
                }
            )
        };
        settings_card(
            "Spelling",
            column![
                text("Words you added, so they are not underlined. They stay on this computer, in a file in the notebook folder, and are not sent anywhere. A word with an accent is never checked, so it needs no entry.")
                    .size(14)
                    .color(ink.muted),
                row![
                    text_input("Add a word", &self.words_new)
                        .on_input(Message::WordsNew)
                        .on_submit(Message::WordsAdd)
                        .padding(8)
                        .size(14),
                    ghost_label("Add", Message::WordsAdd),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                text_input("Search your words", &self.words_find)
                    .on_input(Message::WordsFind)
                    .padding(8)
                    .size(14),
                text(summary).size(13).color(ink.muted),
                list,
            ]
            .spacing(10)
            .into(),
        )
    }

    /// How times are shown, which day the week starts on, and where this computer says it is.
    fn time_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut body = column![
            text("How times are shown, and which day a week begins on.")
                .size(14)
                .color(ink.muted),
            row![
                text("Clock").size(14).width(110),
                choice_button("12 hour (3:42 PM)", self.hour12, Message::PickHour12(true),),
                choice_button("24 hour (15:42)", !self.hour12, Message::PickHour12(false),),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
            row![
                text("Week begins").size(14).width(110),
                choice_button("Sunday", !self.week_monday, Message::PickWeekMonday(false),),
                choice_button("Monday", self.week_monday, Message::PickWeekMonday(true)),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        ]
        .spacing(12);
        body = body.push(hairline());
        body = body.push(self.zone_lines());
        settings_card("Time", body.into())
    }

    /// Where this computer says it is, where home is, and whether those differ.
    fn zone_lines(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let here = if self.zone_name.is_none() && self.clock.offset == 0 && self.zone.is_utc() {
            "This computer did not say what time zone it is in, so times are shown in UTC."
                .to_owned()
        } else {
            format!(
                "This computer is in {} ({}).",
                self.zone_name.as_deref().unwrap_or(&self.clock.zone),
                self.clock.offset_label()
            )
        };
        let mut lines = column![text(here).size(14)].spacing(8);
        if !self.home_zone.is_empty() {
            lines = lines.push(
                text(format!("Home is {}.", self.home_zone))
                    .size(14)
                    .color(ink.muted),
            );
        }
        if let Some(trip) = &self.trip {
            lines = lines.push(text(self.trip_words(trip)).size(14).color(ink.muted));
            lines = lines.push(row![action_label("Make this home", Message::SetHomeHere),]);
        }
        lines = lines.push(
            text("A time on a task is the clock on the wall where you are. It does not move to follow a trip.")
                .size(12)
                .color(ink.muted),
        );
        lines.into()
    }

    /// What it is at home, and how far that is, in a sentence.
    fn trip_words(&self, trip: &clock::Trip) -> String {
        match &trip.home {
            Some(home) => format!(
                "Home is {}, where it is {} now, {} here.",
                trip.home_name,
                clock::clock_text(home.minutes / 60, home.minutes % 60),
                clock::gap_words(home.offset, self.clock.offset)
            ),
            None => format!("Home is {}.", trip.home_name),
        }
    }

    /// The notice on the Tasks tab that this computer is away from home. It says what the clocks
    /// are and that nothing on a task has changed, and asks nothing before it goes.
    fn trip_banner(&self) -> Option<Element<'_, Message>> {
        let trip = self.trip.as_ref()?;
        if self.trip_dismissed.as_deref() == Some(self.zone_key().as_str()) {
            return None;
        }
        let ink = self.ink();
        let here = self.zone_name.as_deref().unwrap_or(&self.clock.zone);
        Some(
            container(
                column![
                    text(format!(
                        "You are in {here} ({}), away from home.",
                        self.clock.offset_label()
                    ))
                    .size(14),
                    text(format!(
                        "{} Task times are the clock where you are now, so a task due at 9:00 AM is due at 9:00 AM here. Nothing on a task was changed.",
                        self.trip_words(trip)
                    ))
                    .size(13)
                    .color(ink.muted),
                    row![
                        ghost_label("Hide this", Message::DismissTrip),
                        ghost_label("Make this home", Message::SetHomeHere),
                    ]
                    .spacing(4),
                ]
                .spacing(6),
            )
            .padding(14)
            .width(Fill)
            .style(card_style)
            .into(),
        )
    }

    fn appearance_row(&self) -> Element<'_, Message> {
        row![
            choice_button(
                "Light",
                self.appearance == profile::Appearance::Light,
                Message::PickAppearance(profile::Appearance::Light),
            ),
            choice_button(
                "Dark",
                self.appearance == profile::Appearance::Dark,
                Message::PickAppearance(profile::Appearance::Dark),
            ),
            choice_button(
                "System",
                self.appearance == profile::Appearance::System,
                Message::PickAppearance(profile::Appearance::System),
            ),
        ]
        .spacing(8)
        .width(Fill)
        .into()
    }

    fn people_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let mut people = column![].spacing(16);
        if self.chats.is_empty() {
            people = people.push(
                text("No one yet. Invite someone from Chat.")
                    .size(14)
                    .color(ink.muted),
            );
        }
        for chat in &self.chats {
            let tail = if chat.other.is_empty() {
                "Key unknown".to_owned()
            } else {
                format!("Key {}", chat.other)
            };
            let draft = self.aliases.get(&chat.id).cloned().unwrap_or_default();
            let id = chat.id.clone();
            people = people.push(
                column![
                    text(tail).size(12).color(ink.muted),
                    text_input("What do you call them?", &draft)
                        .on_input(move |text| Message::AliasDraft(id.clone(), text))
                        .padding(12)
                        .style(field_style),
                ]
                .spacing(6),
            );
        }
        settings_card(
            "People",
            column![
                text("Names you type here stay on this computer. A link can offer their name. If you already typed one, yours stays.")
                    .size(14)
                    .color(ink.muted),
                people,
            ]
            .spacing(14)
            .into(),
        )
    }

    /// Where the notes go if this computer's disk does not survive.
    /// The choices about backups, the same in Settings and in the welcome: by whom, how often,
    /// where, and how many to keep.
    fn backup_controls(&self) -> iced::widget::Column<'_, Message> {
        use backups::Every;
        let ink = self.ink();
        let plan = self.backup_plan;
        let label = |words: &'static str| text(words).size(13).color(ink.muted);
        let mut controls = column![
            label("Who makes them"),
            row![
                choice_button("Automatic", plan.auto, Message::PickBackupAuto(true)),
                choice_button("Manual", !plan.auto, Message::PickBackupAuto(false)),
            ]
            .spacing(8),
        ]
        .spacing(10);
        if plan.auto {
            controls = controls
                .push(label("How often, while this program is open"))
                .push(
                    row![
                        choice_button(
                            "Off",
                            plan.every == Every::Off,
                            Message::PickBackupEvery(Every::Off)
                        ),
                        choice_button(
                            "Daily",
                            plan.every == Every::Daily,
                            Message::PickBackupEvery(Every::Daily)
                        ),
                        choice_button(
                            "Weekly",
                            plan.every == Every::Weekly,
                            Message::PickBackupEvery(Every::Weekly)
                        ),
                        choice_button(
                            "Monthly",
                            plan.every == Every::Monthly,
                            Message::PickBackupEvery(Every::Monthly)
                        ),
                    ]
                    .spacing(8),
                );
        }
        controls = controls.push(label("What a copy holds")).push(
            row![
                choice_button("Full copy", !plan.sealed, Message::PickBackupSealed(false)),
                choice_button("Sealed copy", plan.sealed, Message::PickBackupSealed(true)),
            ]
            .spacing(8),
        );
        let default = profile::default_backup_dir().display().to_string();
        controls = controls
            .push(label("Where the copies go"))
            .push(
                row![
                    text_input(&default, &self.backup_to)
                        .on_input(Message::BackupTo)
                        .padding(12)
                        .width(Fill)
                        .style(field_style),
                    ghost_label("Choose a folder", Message::ChooseBackupFolder),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            )
            .push(label("How many copies to keep, the newest"));
        let mut keeps = row![
            choice_button(
                "Last 1",
                !self.keep_custom && plan.keep == 1,
                Message::PickBackupKeep(1)
            ),
            choice_button(
                "Last 5",
                !self.keep_custom && plan.keep == 5,
                Message::PickBackupKeep(5)
            ),
            choice_button(
                "Last 10",
                !self.keep_custom && plan.keep == 10,
                Message::PickBackupKeep(10)
            ),
            choice_button("Custom", self.keep_custom, Message::BackupKeepCustom),
        ]
        .spacing(8);
        if self.keep_custom {
            keeps = keeps.push(
                text_input("1 to 99", &self.keep_draft)
                    .id(iced::widget::Id::new("keep-input"))
                    .on_input(Message::BackupKeepText)
                    .padding(12)
                    .width(110)
                    .style(field_style),
            );
        }
        controls.push(keeps)
    }

    /// What to know before copies are made: whether the key file is locked, and anything risky
    /// about the place. In words, and in the color for care when it matters.
    fn backup_advice(&self) -> iced::widget::Column<'_, Message> {
        let ink = self.ink();
        let warn = Color::from_rgb8(184, 78, 62);
        let mut advice = column![].spacing(6);
        advice = advice.push(if self.backup_plan.sealed {
            text("A sealed copy is locked with your recovery phrase and nothing else is in it, so it is safe to keep in a folder that syncs to the cloud. It cannot be opened without the 24 words, and it has no pictures, files, or chats.")
                .size(13)
                .color(ink.muted)
        } else if ambient_cli::folder_key_is_wrapped(&self.dir) {
            text("The key file is locked with your passphrase, so the copies are locked too.")
                .size(13)
                .color(ink.muted)
        } else {
            text("A full copy holds the key file, and the key file is not locked with a passphrase. Anyone who gets a copy can read your notes. Lock the key file in Settings, under Devices, or choose a sealed copy.")
                .size(13)
                .color(warn)
        });
        let place = if self.backup_to.trim().is_empty() {
            profile::default_backup_dir().display().to_string()
        } else {
            profile::expand_home(self.backup_to.trim())
                .display()
                .to_string()
        };
        for line in backups::place_advice(&place) {
            advice = advice.push(text(line).size(13).color(ink.muted));
        }
        advice
            .push(
                text("Keep your recovery phrase somewhere that is not with the copies.")
                    .size(13)
                    .color(ink.muted),
            )
            .push(
                text("A copy is only as new as the last time it was made. Anything written since is not in it.")
                    .size(13)
                    .color(ink.muted),
            )
    }

    fn backup_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let warn = Color::from_rgb8(184, 78, 62);
        let last = if self.backup_at == 0 {
            text("No backup yet.").size(14).color(warn)
        } else {
            let when = clock::when(Some(self.backup_at), &clock::load_zone().0, clock::now_ms());
            text(format!("Last backup: {}, {}.", when.day, when.time))
                .size(14)
                .color(ink.muted)
        };
        let mut body = column![
            text("Your notes are only on this computer until you copy them somewhere else. A full copy has everything: the sealed notes, your chats, the key file, and a recovery file that the 24 words can open. It leaves out the readable Markdown in the export folder, which has no lock. A sealed copy has only the recovery file.")
                .size(14)
                .color(ink.muted),
            self.backup_controls(),
            self.backup_advice(),
            action_label(
                if self.backup_busy { "Backing up" } else { "Back up now" },
                Message::BackUp,
            ),
            last,
        ]
        .spacing(12);
        if !self.backup_problem.is_empty() {
            body = body.push(
                text("An automatic backup could not be made. Choose what to do in the box at the corner of the window.")
                    .size(13)
                    .color(warn),
            );
        }
        body = body.push(
            text(format!("To restore, close the app, put a copy where this notebook is, {}, and open it again.", self.dir.display()))
                .size(13)
                .color(ink.muted),
        );
        settings_card("Back up", body.into())
    }

    /// The welcome step that asks how the notebook should be backed up, with the choices already
    /// at what is recommended.
    fn backup_screen(&self) -> Element<'_, Message> {
        let ink = self.ink();
        let width = (self.size.width - 64.0).clamp(280.0, 560.0);
        container(
            column![
                text("Back up your notes").font(serif()).size(40),
                text("This notebook is on this computer only. A copy somewhere else is what saves it if this computer is lost. The program can make the copies for you while it is open. You can change any of this later, in Settings.")
                    .size(16)
                    .color(ink.muted),
                self.backup_controls(),
                self.backup_advice(),
                row![
                    action_label("Continue", Message::WelcomeBackupDone),
                    ghost_label("Do it by hand instead", Message::BackupUseManualWelcome),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            ]
            .spacing(16)
            .width(width),
        )
        .width(Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .into()
    }

    /// The box at the corner of the window when an automatic backup could not be made. It stays,
    /// and it asks for a decision, but it is small and the window works around it.
    fn backup_notice(&self) -> Option<Element<'_, Message>> {
        if self.backup_problem.is_empty() || !self.has_screen() {
            return None;
        }
        let ink = self.ink();
        let warn = Color::from_rgb8(184, 78, 62);
        Some(
            container(
                column![
                    text("A backup could not be made").size(14).color(warn),
                    text(self.backup_problem.clone()).size(13).color(ink.text),
                    text("No more are tried until you choose.")
                        .size(12)
                        .color(ink.muted),
                    row![
                        action_label("Try again", Message::BackupTryAgain),
                        ghost_label("Choose another place", Message::ChooseBackupFolder),
                    ]
                    .spacing(6)
                    .wrap()
                    .vertical_spacing(4),
                    ghost_label("Do backups by hand", Message::BackupUseManual),
                ]
                .spacing(8),
            )
            .max_width(340)
            .padding(14)
            .style(card_style)
            .into(),
        )
    }

    fn data_section(&self) -> Element<'_, Message> {
        let ink = self.ink();
        settings_card(
            "Your notes",
            column![
                text("Save a copy of your notes into this folder, or erase this computer's copy. Erasing does not reach another computer.")
                    .size(14)
                    .color(ink.muted),
                action_label("Export notes", Message::ExportNotes),
                text("Type delete, then erase. This cannot be undone.")
                    .size(13)
                    .color(ink.muted),
                text_input("delete", &self.wipe_draft)
                    .on_input(Message::WipeDraft)
                    .padding(12)
                    .style(field_style),
                danger_label("Erase this notebook", Message::ConfirmWipe),
            ]
            .spacing(12)
            .into(),
        )
    }

    fn chat_name(&self, chat: &ambient_cli::ConversationSummary) -> String {
        self.aliases
            .get(&chat.id)
            .filter(|name| !name.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| chat.label.clone())
    }
}

#[derive(Clone, Copy)]
struct Ink {
    bg: Color,
    text: Color,
    muted: Color,
    accent: Color,
    on_accent: Color,
    surface: Color,
    hairline: Color,
    field: Color,
}

impl Ink {
    fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                bg: Color::from_rgb8(0x1C, 0x19, 0x17),
                text: Color::from_rgb8(0xED, 0xEA, 0xDE),
                muted: Color::from_rgb8(0xA8, 0xA2, 0x9E),
                accent: accent::color(true),
                on_accent: Color::from_rgb8(0x1C, 0x19, 0x17),
                surface: Color::from_rgb8(0x26, 0x22, 0x20),
                hairline: Color::from_rgb8(0x3A, 0x34, 0x2E),
                field: Color::from_rgb8(0x14, 0x12, 0x10),
            }
        } else {
            Self {
                bg: Color::from_rgb8(0xED, 0xEA, 0xDE),
                text: Color::from_rgb8(0x1C, 0x19, 0x17),
                muted: Color::from_rgb8(0x6B, 0x65, 0x60),
                accent: accent::color(false),
                on_accent: Color::from_rgb8(0xED, 0xEA, 0xDE),
                surface: Color::from_rgb8(0xE4, 0xE0, 0xD2),
                hairline: Color::from_rgb8(0xD0, 0xCB, 0xBC),
                field: Color::from_rgb8(0xF7, 0xF5, 0xEE),
            }
        }
    }
}

fn content_arrived(detail: &str) -> bool {
    if detail == "Nothing new." {
        return false;
    }
    let mut saw = false;
    let mut arrived = false;
    for part in detail.split(',') {
        let part = part.trim();
        if let Some(count) = part.strip_suffix(" notes in") {
            saw = true;
            if count.trim() != "0" {
                arrived = true;
            }
        } else if let Some(count) = part.strip_suffix(" messages in") {
            saw = true;
            if count.trim() != "0" {
                arrived = true;
            }
        }
    }
    !saw || arrived
}

fn ink_of(theme: &Theme) -> Ink {
    Ink::from_dark(theme.palette().background.r < 0.5)
}

fn mix(from: Color, to: Color, t: f32) -> Color {
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

#[derive(Clone, Debug)]
struct SyncOutcome {
    detail: String,
    pending: bool,
    failed: bool,
    transport: bool,
}

/// Notes, the search index, and snapshots. Never take the chat lock first.
fn notes_lock() -> std::sync::MutexGuard<'static, ()> {
    static NOTES: Mutex<()> = Mutex::new(());
    NOTES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Conversation logs. Never take this and then the notes lock.
fn chat_lock() -> std::sync::MutexGuard<'static, ()> {
    static CHATS: Mutex<()> = Mutex::new(());
    CHATS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn bubbles(lines: Vec<ambient_cli::ChatMessage>) -> Vec<ChatBubble> {
    let tz = clock::load_zone().0;
    let now = clock::now_ms();
    lines
        .into_iter()
        .map(|line| {
            let when = clock::when(line.unix_ms, &tz, now);
            ChatBubble {
                text: line.text,
                time: when.time,
                day: when.day,
                unix: line.unix_ms,
                mine: line.mine,
                sender: line.sender,
                cite: line.cite,
                id: line.id,
                reactions: line.reactions,
            }
        })
        .collect()
}

fn lane_messages() -> impl iced::futures::Stream<Item = Message> + Send {
    use iced::futures::StreamExt;
    lane::listen().map(Message::Lane)
}

fn wake_stream(wake: &Wake) -> iced::futures::stream::BoxStream<'static, Message> {
    use iced::futures::stream::StreamExt;
    let delay = match *wake {
        Wake::Pause(_) => Duration::from_millis(700),
        Wake::Search(_) => Duration::from_millis(200),
        Wake::Scroll(_) => SCROLL_SHOWN + Duration::from_millis(200),
        Wake::Window(_) => Duration::from_millis(800),
    };
    let fired = *wake;
    iced::futures::stream::once(async move {
        tokio::time::sleep(delay).await;
        Message::Woke(fired)
    })
    .boxed()
}

fn sync_outcome(dir: &Path) -> SyncOutcome {
    let skip = lane::watched();
    match ambient_cli::sync_notebook_except(dir, skip.as_deref()) {
        Ok(detail) => SyncOutcome {
            pending: ambient_cli::has_unsent(dir).unwrap_or(true),
            detail,
            failed: false,
            transport: false,
        },
        Err(err) => {
            let detail = err.to_string();
            let transport = matches!(
                detail.as_str(),
                "no relay answered"
                    | "relay unreachable"
                    | "relay write failed"
                    | "relay read failed"
                    | "relay reply missing"
                    | "relay reply rejected"
                    | "unavailable"
                    | "too_large"
                    | "bad_request"
            );
            SyncOutcome {
                detail,
                pending: true,
                failed: true,
                transport,
            }
        }
    }
}

fn action_style(theme: &Theme, status: button::Status) -> button::Style {
    let ink = ink_of(theme);
    let background = match status {
        button::Status::Hovered => mix(ink.accent, Color::WHITE, 0.12),
        button::Status::Pressed => mix(ink.accent, Color::BLACK, 0.16),
        button::Status::Disabled => mix(ink.accent, ink.bg, 0.45),
        button::Status::Active => ink.accent,
    };
    button::Style {
        background: Some(iced::Background::Color(background)),
        text_color: ink.on_accent,
        border: iced::Border {
            radius: 8.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn quiet_style(theme: &Theme, status: button::Status) -> button::Style {
    let ink = ink_of(theme);
    let background = match status {
        button::Status::Hovered => Some(iced::Background::Color(ink.surface)),
        button::Status::Pressed => Some(iced::Background::Color(mix(ink.accent, ink.bg, 0.85))),
        _ => None,
    };
    button::Style {
        background,
        text_color: ink.text,
        border: iced::Border {
            radius: 8.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn ghost_style(theme: &Theme, status: button::Status) -> button::Style {
    let ink = ink_of(theme);
    let background = match status {
        button::Status::Hovered => Some(iced::Background::Color(ink.surface)),
        button::Status::Pressed => Some(iced::Background::Color(mix(ink.accent, ink.bg, 0.85))),
        _ => None,
    };
    button::Style {
        background,
        text_color: ink.text,
        border: iced::Border {
            radius: 8.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        ..Default::default()
    }
}

/// Width of the panel on the right, inside its edge.
const CONTEXT_WIDTH: f32 = 264.0;

/// A larger icon button for the panel header, with a soft background while its panel is the one
/// showing.
fn panel_icon(
    handle: iced_image::Handle,
    hint_text: &'static str,
    message: Message,
    active: bool,
) -> Element<'static, Message> {
    let face = button(iced_image::Image::new(handle).width(22).height(22))
        .padding(8)
        .on_press(message)
        .style(move |theme: &Theme, status| {
            let ink = ink_of(theme);
            let mut style = icon_style(theme, status);
            if active && style.background.is_none() {
                style.background = Some(iced::Background::Color(mix(ink.bg, ink.accent, 0.18)));
            }
            style
        });
    hover_label(face, hint_text)
}

fn icon_style(theme: &Theme, status: button::Status) -> button::Style {
    let ink = ink_of(theme);
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => {
            Some(iced::Background::Color(ink.surface))
        }
        _ => None,
    };
    button::Style {
        background,
        text_color: ink.text,
        border: iced::Border {
            radius: 8.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn list_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let ink = ink_of(theme);
        let background = if selected {
            Some(iced::Background::Color(mix(ink.bg, ink.accent, 0.18)))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(iced::Background::Color(mix(ink.surface, ink.bg, 0.35)))
        } else {
            None
        };
        button::Style {
            background,
            text_color: ink.text,
            border: iced::Border {
                radius: 8.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        }
    }
}

fn segment_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        if active {
            action_style(theme, status)
        } else {
            let ink = ink_of(theme);
            let background = match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(iced::Background::Color(mix(ink.bg, ink.surface, 0.6)))
                }
                _ => None,
            };
            button::Style {
                background,
                text_color: ink.muted,
                border: iced::Border {
                    radius: 8.0.into(),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..Default::default()
            }
        }
    }
}

fn field_style(theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let ink = ink_of(theme);
    text_input::Style {
        background: iced::Background::Color(ink.field),
        border: iced::Border {
            radius: 8.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        icon: ink.muted,
        placeholder: ink.muted,
        value: ink.text,
        selection: mix(ink.accent, ink.bg, 0.35),
    }
}

fn title_style(theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let ink = ink_of(theme);
    text_input::Style {
        background: iced::Background::Color(Color::TRANSPARENT),
        border: iced::Border {
            radius: 0.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        icon: ink.muted,
        placeholder: ink.muted,
        value: ink.text,
        selection: mix(ink.accent, ink.bg, 0.35),
    }
}

fn editor_style(theme: &Theme, _status: text_editor::Status) -> text_editor::Style {
    let ink = ink_of(theme);
    text_editor::Style {
        background: iced::Background::Color(Color::TRANSPARENT),
        border: iced::Border {
            radius: 0.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        placeholder: ink.muted,
        value: ink.text,
        selection: mix(ink.accent, ink.bg, 0.35),
    }
}

fn surface_pane(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.surface)),
        text_color: Some(ink.text),
        ..Default::default()
    }
}

/// A selection as a chat line: the words quoted, then where they came from. The note itself goes
/// along as the line's cite, so the message links back to it.
fn selection_message(title: &str, lines: (usize, usize), home: &str, words: &str) -> String {
    let mut out = String::new();
    for line in words.trim_end().lines() {
        out.push_str("> ");
        out.push_str(line);
        out.push('\n');
    }
    let name = if title.trim().is_empty() {
        "Untitled"
    } else {
        title.trim()
    };
    let place = if lines.0 == lines.1 {
        format!("line {}", lines.0)
    } else {
        format!("lines {}–{}", lines.0, lines.1)
    };
    out.push_str("\n— ");
    out.push_str(name);
    out.push_str(", ");
    out.push_str(&place);
    if !home.is_empty() {
        out.push_str(", written on ");
        out.push_str(home);
    }
    out
}

/// The parts of a tag read as a path: `Novel / Part 1` is `Part 1` inside `Novel`.
fn tag_path(tag: &str) -> Vec<&str> {
    tag.split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// The path as one lowercase key, so `Novel` and `novel` are the same group.
fn group_key(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether a note is in the group at `path`: it has that tag, or a tag inside it.
fn in_group(tags: &[String], path: &str) -> bool {
    let want = group_key(&tag_path(path));
    tags.iter().any(|tag| {
        let have = group_key(&tag_path(tag));
        have == want
            || have
                .strip_prefix(want.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// A note being dragged: the group it is in, the note, and what the pointer is over now, which
/// is another note's id or `top_of(group)` for the group's name.
#[derive(Debug)]
struct ListDrag {
    group: String,
    id: String,
    over: Option<String>,
}

/// What the pointer reports over a group's name, which is a drop at the top of that group.
fn top_of(group: &str) -> String {
    format!("top:{group}")
}

/// Whether one of the tags is exactly this group, not a group inside it.
fn has_exact_tag(tags: &[String], group: &str) -> bool {
    tags.iter().any(|tag| group_key(&tag_path(tag)) == group)
}

/// Titles compared the way a person counts: `Chapter 2` before `Chapter 10`, and capitals
/// ignored.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut left, mut right) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(&c) = chars.peek() {
                        if !c.is_ascii_digit() {
                            break;
                        }
                        digits.push(c);
                        chars.next();
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (one, two) = (number(&mut left), number(&mut right));
                let order = one.len().cmp(&two.len()).then_with(|| one.cmp(&two));
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
                left.next();
                right.next();
            }
        }
    }
}

/// Put notes, as id and title, in the order they are shown in a group: the ones placed by hand
/// first, in that order, then the rest alphabetically.
fn order_ids(items: &mut [(String, String)], by_hand: &[String]) {
    items.sort_by(|a, b| {
        let place = |id: &str| by_hand.iter().position(|have| have == id);
        match (place(&a.0), place(&b.0)) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => natural_cmp(&a.1, &b.1).then_with(|| a.0.cmp(&b.0)),
        }
    });
}

/// `ids` with `moved` taken out and put before `before`, or first when `before` is none. A note
/// moved down goes after the one it was dropped on, so it lands where the pointer is.
fn move_in_order(ids: &[String], moved: &str, before: Option<&str>) -> Vec<String> {
    let Some(from) = ids.iter().position(|id| id == moved) else {
        return ids.to_vec();
    };
    let mut out: Vec<String> = ids.to_vec();
    out.remove(from);
    let at = match before {
        None => 0,
        Some(target) => {
            let (Some(to), Some(now)) = (
                ids.iter().position(|id| id == target),
                out.iter().position(|id| id == target),
            ) else {
                return ids.to_vec();
            };
            if to > from { now + 1 } else { now }
        }
    };
    out.insert(at.min(out.len()), moved.to_owned());
    out
}

/// One line of the note list.
#[derive(Debug, Eq, PartialEq)]
enum ListLine {
    /// A group. `path` is its key, `count` the notes in it and in the groups inside it.
    Group {
        path: String,
        name: String,
        depth: usize,
        count: usize,
        open: bool,
    },
    Note {
        index: usize,
        depth: usize,
        /// The key of the group it is listed in, empty for a note with none.
        group: String,
    },
}

#[derive(Default)]
struct GroupNode {
    name: String,
    children: BTreeMap<String, GroupNode>,
    notes: Vec<usize>,
}

impl GroupNode {
    fn everyone(&self, into: &mut BTreeSet<usize>) {
        into.extend(self.notes.iter().copied());
        for child in self.children.values() {
            child.everyone(into);
        }
    }
}

/// File note `index` under the group at the end of `parts`, making the groups on the way.
fn place(level: &mut BTreeMap<String, GroupNode>, parts: &[&str], at: usize, index: usize) -> bool {
    let Some(part) = parts.get(at) else {
        return false;
    };
    let key = group_key(parts.get(..=at).unwrap_or(&[]));
    let node = level.entry(key).or_insert_with(|| GroupNode {
        name: (*part).to_owned(),
        ..GroupNode::default()
    });
    if at + 1 == parts.len() {
        if !node.notes.contains(&index) {
            node.notes.push(index);
        }
        true
    } else {
        place(&mut node.children, parts, at + 1, index)
    }
}

/// The note list as groups inside groups, from the notes' tags. A group is a tag, and a tag
/// with slashes is a group inside a group. A note with two tags is in both. A note with no tag
/// is listed after the groups. A folded group hides what is inside it.
fn group_outline(
    notes: &[NoteSummary],
    folded: &BTreeSet<String>,
    orders: &BTreeMap<String, Vec<String>>,
) -> Vec<ListLine> {
    fn walk(
        key: &str,
        node: &GroupNode,
        depth: usize,
        shown: (
            &[NoteSummary],
            &BTreeSet<String>,
            &BTreeMap<String, Vec<String>>,
        ),
        out: &mut Vec<ListLine>,
    ) {
        let (notes, folded, orders) = shown;
        let mut all = BTreeSet::new();
        node.everyone(&mut all);
        let open = !folded.contains(key);
        out.push(ListLine::Group {
            path: key.to_owned(),
            name: node.name.clone(),
            depth,
            count: all.len(),
            open,
        });
        if !open {
            return;
        }
        for (child_key, child) in &node.children {
            walk(child_key, child, depth + 1, shown, out);
        }
        // Placed by hand first, then alphabetical, whatever order they were filed in.
        let mut items: Vec<(String, String)> = node
            .notes
            .iter()
            .filter_map(|index| notes.get(*index))
            .map(|note| (note.id.clone(), note.title.clone()))
            .collect();
        order_ids(&mut items, orders.get(key).map_or(&[][..], Vec::as_slice));
        for (id, _) in items {
            if let Some(index) = notes.iter().position(|note| note.id == id) {
                out.push(ListLine::Note {
                    index,
                    depth: depth + 1,
                    group: key.to_owned(),
                });
            }
        }
    }
    let mut roots: BTreeMap<String, GroupNode> = BTreeMap::new();
    let mut loose = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        let mut placed = false;
        for tag in &note.tags {
            let parts = tag_path(tag);
            if parts.is_empty() {
                continue;
            }
            placed |= place(&mut roots, &parts, 0, index);
        }
        if !placed {
            loose.push(index);
        }
    }
    let mut out = Vec::new();
    for (key, node) in &roots {
        walk(key, node, 0, (notes, folded, orders), &mut out);
    }
    let mut loose_items: Vec<(String, String)> = loose
        .iter()
        .filter_map(|index| notes.get(*index))
        .map(|note| (note.id.clone(), note.title.clone()))
        .collect();
    order_ids(&mut loose_items, &[]);
    for (id, _) in loose_items {
        if let Some(index) = notes.iter().position(|note| note.id == id) {
            out.push(ListLine::Note {
                index,
                depth: 0,
                group: String::new(),
            });
        }
    }
    out
}

/// A dot in the graph. `x` and `y` are in world units, which are pixels at scale one.
#[derive(Debug)]
struct GraphNode {
    id: String,
    title: String,
    group: usize,
    x: f32,
    y: f32,
}

/// A group of dots and the circle drawn behind them. `shade` picks its color, and is none for the
/// notes that have no group.
#[derive(Debug)]
struct GraphGroup {
    name: String,
    /// The lowercase path, as a group is named everywhere else: `legendarium/stories`.
    key: String,
    /// 0 for a group of its own, 1 for a circle inside one, made by the second part of a tag, 2 for
    /// one inside that, and so on.
    depth: usize,
    shade: Option<usize>,
    x: f32,
    y: f32,
    r: f32,
}

/// The notes as dots, the groups as circles around them, and the links as lines.
#[derive(Debug)]
struct GraphData {
    nodes: Vec<GraphNode>,
    groups: Vec<GraphGroup>,
    edges: Vec<(usize, usize)>,
    /// A note linked to a group: the dot and the circle, as indexes into `nodes` and `groups`.
    group_edges: Vec<(usize, usize)>,
    /// A group linked to a note: the circle and the dot.
    from_groups: Vec<(usize, usize)>,
    /// A group linked to a group: two circles.
    group_pairs: Vec<(usize, usize)>,
    /// The box that holds every circle: left, top, right, bottom.
    bounds: (f32, f32, f32, f32),
    /// The width over the height of the canvas the groups were packed for.
    aspect: f32,
}

/// The room one dot takes in its group, and the space kept round a group's dots.
const DOT_ROOM: f32 = 34.0;
const GROUP_PAD: f32 = 30.0;
const GROUP_GAP: f32 = 60.0;

/// Groups notes by the top of their first tag. `Novel/Part 1` is in `Novel`. A note with no tag is
/// in a last group of its own. Each group is laid out on its own, then the groups are moved
/// apart, with the ones that link to each other kept nearest. All of it is fixed, so the same
/// notes give the same picture.
#[cfg(test)]
fn build_graph(catalog: &[NoteSummary], links: &[(String, String)], aspect: f32) -> GraphData {
    build_graph_linked(catalog, links, &GroupLinks::default(), aspect)
}

/// The links that have a group at one end, by the note's id and the group's key. From a note to a
/// group, from a group to a note, and from a group to a group.
#[derive(Default)]
struct GroupLinks<'a> {
    to_group: &'a [(String, String)],
    from_group: &'a [(String, String)],
    between: &'a [(String, String)],
}

/// The same, with the links from notes to groups: a note's id and a group's key. A link to a group
/// that is not in the picture is not drawn, and a link keeps the two groups it joins near.
fn build_graph_linked(
    catalog: &[NoteSummary],
    links: &[(String, String)],
    group_links: &GroupLinks<'_>,
    aspect: f32,
) -> GraphData {
    let notes: Vec<&NoteSummary> = catalog
        .iter()
        .filter(|note| !is_foundation_note(note))
        .collect();
    let tops: Vec<Option<(String, String)>> = notes.iter().map(|note| graph_top(note)).collect();
    let trails = note_trails(&notes);
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (key, shown) in tops.iter().flatten() {
        names.entry(key.clone()).or_insert_with(|| shown.clone());
    }
    let keys: Vec<String> = names.keys().cloned().collect();
    let loose = notes.iter().zip(&tops).any(|(_, top)| top.is_none());
    let group_of: Vec<usize> = tops
        .iter()
        .map(|top| match top {
            Some((key, _)) => keys.iter().position(|have| have == key).unwrap_or(0),
            None => keys.len(),
        })
        .collect();
    let count = keys.len() + usize::from(loose);
    let edges: Vec<(usize, usize)> = links
        .iter()
        .filter_map(|(from, to)| {
            let from = notes.iter().position(|note| note.id == *from)?;
            let to = notes.iter().position(|note| note.id == *to)?;
            Some((from, to))
        })
        .collect();

    // Each group on its own: dots in a sunflower, then a few rounds to bring linked dots close.
    let (local, radius, inner) = settle_all(&group_of, count, &keys, &trails, &edges);

    // The groups apart from each other, nearest where they link most.
    let mut between = links_between(&edges, &group_of, count);
    join_linked_groups(&mut between, &notes, &group_of, &keys, group_links);
    let centers = place_groups(&radius, &between, GROUP_GAP, aspect);

    let mut groups: Vec<GraphGroup> = (0..count)
        .map(|group| {
            let (x, y) = centers.get(group).copied().unwrap_or((0.0, 0.0));
            GraphGroup {
                depth: 0,
                key: keys.get(group).cloned().unwrap_or_default(),
                name: keys
                    .get(group)
                    .and_then(|key| names.get(key))
                    .cloned()
                    .unwrap_or_else(|| "No group".to_owned()),
                shade: (group < keys.len()).then_some(group),
                x,
                y,
                r: radius.get(group).copied().unwrap_or(GROUP_PAD),
            }
        })
        .collect();
    for (group, circle) in inner {
        let (cx, cy) = centers.get(group).copied().unwrap_or((0.0, 0.0));
        groups.push(GraphGroup {
            name: circle.name,
            key: circle.key,
            depth: circle.depth,
            shade: (group < keys.len()).then_some(group),
            x: cx + circle.x,
            y: cy + circle.y,
            r: circle.r,
        });
    }
    let dots: Vec<GraphNode> = notes
        .iter()
        .enumerate()
        .map(|(index, note)| {
            let group = group_of.get(index).copied().unwrap_or(0);
            let (cx, cy) = centers.get(group).copied().unwrap_or((0.0, 0.0));
            let (lx, ly) = local.get(index).copied().unwrap_or((0.0, 0.0));
            GraphNode {
                id: note.id.clone(),
                title: if note.title.is_empty() {
                    "Untitled".to_owned()
                } else {
                    note.title.clone()
                },
                group,
                x: cx + lx,
                y: cy + ly,
            }
        })
        .collect();
    let bounds = graph_bounds(&groups);
    let (group_edges, from_groups, group_pairs) = graph_group_edges(&notes, &groups, group_links);
    GraphData {
        nodes: dots,
        groups,
        edges,
        group_edges,
        from_groups,
        group_pairs,
        bounds,
        aspect,
    }
}

/// A link with a group at one end keeps the two groups near, the way a link between notes does.
fn join_linked_groups(
    between: &mut [Vec<u32>],
    notes: &[&NoteSummary],
    group_of: &[usize],
    keys: &[String],
    group_links: &GroupLinks<'_>,
) {
    let of_note = |id: &str| {
        notes
            .iter()
            .position(|note| note.id == id)
            .and_then(|note| group_of.get(note).copied())
    };
    let of_key = |key: &str| {
        let top = key.split('/').next().unwrap_or("");
        keys.iter().position(|have| have == top)
    };
    let pairs = group_links
        .to_group
        .iter()
        .map(|(id, key)| (of_note(id), of_key(key)))
        .chain(
            group_links
                .from_group
                .iter()
                .map(|(key, id)| (of_key(key), of_note(id))),
        )
        .chain(
            group_links
                .between
                .iter()
                .map(|(from, to)| (of_key(from), of_key(to))),
        );
    for (from, to) in pairs {
        if let (Some(a), Some(b)) = (from, to)
            && a != b
        {
            if let Some(cell) = between.get_mut(a).and_then(|row| row.get_mut(b)) {
                *cell += 1;
            }
            if let Some(cell) = between.get_mut(b).and_then(|row| row.get_mut(a)) {
                *cell += 1;
            }
        }
    }
}

/// Indexes of the dots and circles that links with a group at one end join: dot and circle,
/// circle and dot, and circle and circle.
type GroupEdges = (
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
);

/// Each link with a group at one end that is in the picture, as dot and circle, circle and dot,
/// and circle and circle.
fn graph_group_edges(
    notes: &[&NoteSummary],
    groups: &[GraphGroup],
    group_links: &GroupLinks<'_>,
) -> GroupEdges {
    let dot = |id: &str| notes.iter().position(|note| note.id == id);
    let circle = |key: &str| groups.iter().position(|group| group.key == key);
    let to_group = group_links
        .to_group
        .iter()
        .filter_map(|(id, key)| Some((dot(id)?, circle(key)?)))
        .collect();
    let from_groups = group_links
        .from_group
        .iter()
        .filter_map(|(key, id)| Some((circle(key)?, dot(id)?)))
        .collect();
    let between = group_links
        .between
        .iter()
        .filter_map(|(from, to)| Some((circle(from)?, circle(to)?)))
        .collect();
    (to_group, from_groups, between)
}

/// The box that holds every circle: left, top, right, bottom.
fn graph_bounds(groups: &[GraphGroup]) -> (f32, f32, f32, f32) {
    if groups.is_empty() {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let mut bounds = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for group in groups {
        bounds.0 = bounds.0.min(group.x - group.r);
        bounds.1 = bounds.1.min(group.y - group.r);
        bounds.2 = bounds.2.max(group.x + group.r);
        bounds.3 = bounds.3.max(group.y + group.r);
    }
    bounds
}

/// How many links join each pair of groups.
fn links_between(edges: &[(usize, usize)], group_of: &[usize], count: usize) -> Vec<Vec<u32>> {
    let mut between = vec![vec![0_u32; count]; count];
    for &(from, to) in edges {
        let (Some(&a), Some(&b)) = (group_of.get(from), group_of.get(to)) else {
            continue;
        };
        if a != b {
            if let Some(cell) = between.get_mut(a).and_then(|row| row.get_mut(b)) {
                *cell += 1;
            }
            if let Some(cell) = between.get_mut(b).and_then(|row| row.get_mut(a)) {
                *cell += 1;
            }
        }
    }
    between
}

/// Spots, radii, and inner circles with the group each is in: see `settle_all`.
type Settled = (Vec<(f32, f32)>, Vec<f32>, Vec<(usize, SubCircle)>);

/// Every group laid out on its own: where each note sits in its group, how far each group's
/// circle reaches, and the circles inside the groups, with the group each is in.
fn settle_all(
    group_of: &[usize],
    count: usize,
    keys: &[String],
    trails: &[Trail],
    edges: &[(usize, usize)],
) -> Settled {
    let total = group_of.len();
    let mut local = vec![(0.0_f32, 0.0_f32); total];
    let mut radius = vec![0.0_f32; count];
    let mut inner: Vec<(usize, SubCircle)> = Vec::new();
    for group in 0..count {
        let members: Vec<usize> = (0..total)
            .filter(|&index| group_of.get(index) == Some(&group))
            .collect();
        let top = keys.get(group).map_or("", String::as_str);
        let nested = settle_nested(&members, trails, 0, top, edges, total);
        for (&index, &spot) in members.iter().zip(&nested.spots) {
            if let Some(held) = local.get_mut(index) {
                *held = spot;
            }
        }
        if let Some(r) = radius.get_mut(group) {
            *r = nested.radius;
        }
        inner.extend(nested.circles.into_iter().map(|circle| (group, circle)));
    }
    (local, radius, inner)
}

/// The top of a note's first tag: the group its dot is in.
fn graph_top(note: &NoteSummary) -> Option<(String, String)> {
    note.tags.iter().find_map(|tag| {
        let top = *tag_path(tag).first()?;
        Some((top.to_lowercase(), top.to_owned()))
    })
}

/// A circle inside a group's circle, in the group's own coordinates. `depth` is how many circles
/// it is inside, the group's own being none: the second part of a tag is 1, the third is 2.
struct SubCircle {
    name: String,
    key: String,
    depth: usize,
    x: f32,
    y: f32,
    r: f32,
}

/// Where a group's notes sit in it, how far its circle reaches, and the circles inside it.
struct Nested {
    spots: Vec<(f32, f32)>,
    radius: f32,
    circles: Vec<SubCircle>,
}

/// The parts of a note's first tag after its first, each as a lowercase key and the name as
/// written. `legendarium/stories/epic-1/book-1` has `stories`, `epic-1` and `book-1`.
type Trail = Vec<(String, String)>;

/// The rest of each note's first tag, each part a circle inside the one before it.
fn note_trails(notes: &[&NoteSummary]) -> Vec<Trail> {
    notes
        .iter()
        .map(|note| {
            note.tags
                .iter()
                .find_map(|tag| {
                    let parts = tag_path(tag);
                    parts.first()?;
                    Some(
                        parts
                            .iter()
                            .skip(1)
                            .map(|part| (part.to_lowercase(), (*part).to_owned()))
                            .collect::<Trail>(),
                    )
                })
                .unwrap_or_default()
        })
        .collect()
}

/// Notes with no circle of their own, laid out as a plain group with room round them.
fn settle_loose(notes: &[usize], edges: &[(usize, usize)], pad: f32) -> Nested {
    let spots = settle_group(notes, edges);
    let far = spots
        .iter()
        .fold(0.0_f32, |far, &(x, y)| far.max(x.hypot(y)));
    Nested {
        spots,
        radius: far + pad,
        circles: Vec::new(),
    }
}

/// A group's notes laid out. Notes with the same part of their tag at this level are a circle of
/// their own inside the group, and the same is done again inside each circle for the next part,
/// as deep as the tags go. The circles are set apart like groups are, and the notes with no part
/// at this level are loose among them. With no parts it is the plain group.
#[allow(clippy::cast_precision_loss)]
fn settle_nested(
    members: &[usize],
    trails: &[Trail],
    level: usize,
    prefix: &str,
    edges: &[(usize, usize)],
    total: usize,
) -> Nested {
    let mut named: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
    let mut loose: Vec<usize> = Vec::new();
    for &note in members {
        match trails.get(note).and_then(|trail| trail.get(level)) {
            Some((key, shown)) => named
                .entry(key.clone())
                .or_insert_with(|| (shown.clone(), Vec::new()))
                .1
                .push(note),
            None => loose.push(note),
        }
    }
    // A circle inside another sits closer to its edge than a group does to its dots.
    let pad = if level == 0 {
        GROUP_PAD
    } else {
        GROUP_PAD * 0.6
    };
    if named.is_empty() {
        return settle_loose(members, edges, pad);
    }
    let mut parts: Vec<(Option<String>, Vec<usize>)> = named
        .into_values()
        .map(|(shown, notes)| (Some(shown), notes))
        .collect();
    if !loose.is_empty() {
        parts.push((None, loose));
    }
    let mut part_of = vec![usize::MAX; total];
    let mut inside: Vec<Nested> = Vec::new();
    let mut radii: Vec<f32> = Vec::new();
    for (at, (shown, notes)) in parts.iter().enumerate() {
        for &note in notes {
            if let Some(slot) = part_of.get_mut(note) {
                *slot = at;
            }
        }
        let laid = if shown.is_some() {
            settle_nested(
                notes,
                trails,
                level + 1,
                &format!("{prefix}/{}", shown.as_deref().unwrap_or("").to_lowercase()),
                edges,
                total,
            )
        } else {
            settle_loose(notes, edges, DOT_ROOM * 0.4)
        };
        radii.push(laid.radius);
        inside.push(laid);
    }
    let between = links_between(edges, &part_of, parts.len());
    let mut centers = place_groups(&radii, &between, GROUP_GAP * 0.35, 1.0);
    // The middle of the circles is the middle of the group.
    let share = centers.len().max(1) as f32;
    let mean = centers
        .iter()
        .fold((0.0_f32, 0.0_f32), |sum, c| (sum.0 + c.0, sum.1 + c.1));
    for c in &mut centers {
        c.0 -= mean.0 / share;
        c.1 -= mean.1 / share;
    }
    let mut spots = vec![(0.0_f32, 0.0_f32); members.len()];
    let mut circles = Vec::new();
    let mut reach = 0.0_f32;
    for (at, ((shown, notes), laid)) in parts.iter().zip(inside).enumerate() {
        let (cx, cy) = centers.get(at).copied().unwrap_or((0.0, 0.0));
        let r = radii.get(at).copied().unwrap_or(0.0);
        reach = reach.max(cx.hypot(cy) + r);
        for (&note, &(x, y)) in notes.iter().zip(&laid.spots) {
            if let Some(slot) = members
                .iter()
                .position(|&member| member == note)
                .and_then(|place| spots.get_mut(place))
            {
                *slot = (cx + x, cy + y);
            }
        }
        if let Some(name) = shown {
            circles.push(SubCircle {
                name: name.clone(),
                key: format!("{prefix}/{}", name.to_lowercase()),
                depth: level + 1,
                x: cx,
                y: cy,
                r,
            });
            // The circles inside it, drawn after it, in the group's coordinates.
            circles.extend(laid.circles.into_iter().map(|inner| SubCircle {
                x: cx + inner.x,
                y: cy + inner.y,
                ..inner
            }));
        }
    }
    Nested {
        spots,
        radius: reach + pad,
        circles,
    }
}

/// Spots, round the group's middle, for these notes: a sunflower, then linked pairs pulled
/// together for a few rounds with the rest kept apart. Indexes are into the note list.
#[allow(clippy::cast_precision_loss)]
fn settle_group(members: &[usize], edges: &[(usize, usize)]) -> Vec<(f32, f32)> {
    let n = members.len();
    let mut at: Vec<(f32, f32)> = (0..n)
        .map(|k| {
            let turn = k as f32 * 2.399_963;
            let reach = DOT_ROOM * ((k as f32) + 0.5).sqrt() * 0.85;
            (reach * turn.cos(), reach * turn.sin())
        })
        .collect();
    if n < 3 {
        return at;
    }
    let slot = |note: usize| members.iter().position(|&member| member == note);
    let links: Vec<(usize, usize)> = edges
        .iter()
        .filter_map(|&(from, to)| Some((slot(from)?, slot(to)?)))
        .collect();
    for _ in 0..(4000 / n).clamp(10, 60) {
        let mut push = vec![(0.0_f32, 0.0_f32); n];
        for a in 0..n {
            for b in (a + 1)..n {
                let (Some(&(ax, ay)), Some(&(bx, by))) = (at.get(a), at.get(b)) else {
                    continue;
                };
                let (dx, dy) = (ax - bx, ay - by);
                let far = dx.hypot(dy).max(0.01);
                if far < DOT_ROOM {
                    let move_by = (DOT_ROOM - far) * 0.5;
                    let (fx, fy) = (dx / far * move_by, dy / far * move_by);
                    if let Some(p) = push.get_mut(a) {
                        p.0 += fx;
                        p.1 += fy;
                    }
                    if let Some(p) = push.get_mut(b) {
                        p.0 -= fx;
                        p.1 -= fy;
                    }
                }
            }
        }
        for &(a, b) in &links {
            let (Some(&(ax, ay)), Some(&(bx, by))) = (at.get(a), at.get(b)) else {
                continue;
            };
            let (dx, dy) = (bx - ax, by - ay);
            let far = dx.hypot(dy).max(0.01);
            if far > DOT_ROOM {
                let move_by = (far - DOT_ROOM) * 0.15;
                let (fx, fy) = (dx / far * move_by, dy / far * move_by);
                if let Some(p) = push.get_mut(a) {
                    p.0 += fx;
                    p.1 += fy;
                }
                if let Some(p) = push.get_mut(b) {
                    p.0 -= fx;
                    p.1 -= fy;
                }
            }
        }
        for (spot, force) in at.iter_mut().zip(&push) {
            // A pull toward the middle keeps the group round and the circle small.
            spot.0 = spot.0 * 0.97 + force.0;
            spot.1 = spot.1 * 0.97 + force.1;
        }
    }
    at
}

/// Centers for circles of these radii, none touching another, with the pairs that have the most
/// links between them kept nearest. `between[a][b]` is how many links join group `a` and `b`.
/// `aspect` is the width over the height of the room they will be drawn in: the circles are
/// squeezed toward the middle harder on the short side, so a wide window gets a wide spread and
/// the whole picture can be drawn larger.
#[allow(clippy::cast_precision_loss)]
fn place_groups(radius: &[f32], between: &[Vec<u32>], gap: f32, aspect: f32) -> Vec<(f32, f32)> {
    let n = radius.len();
    let mut at: Vec<(f32, f32)> = Vec::with_capacity(n);
    let mut reach = 0.0_f32;
    // The squeeze on each side: the short side is pulled in harder than the long one.
    let stretch = aspect.clamp(0.4, 2.5).sqrt();
    let (pull_x, pull_y) = (0.01 / stretch, 0.01 * stretch);
    for (k, r) in radius.iter().enumerate() {
        let turn = k as f32 * 2.399_963;
        reach += r + gap * 0.5;
        at.push((
            reach * 0.6 * turn.cos() * stretch,
            reach * 0.6 * turn.sin() / stretch,
        ));
    }
    for _ in 0..400 {
        let mut push = vec![(0.0_f32, 0.0_f32); n];
        for a in 0..n {
            for b in (a + 1)..n {
                let (Some(&(ax, ay)), Some(&(bx, by))) = (at.get(a), at.get(b)) else {
                    continue;
                };
                let (dx, dy) = (bx - ax, by - ay);
                let far = dx.hypot(dy).max(0.01);
                let (ra, rb) = (
                    radius.get(a).copied().unwrap_or(0.0),
                    radius.get(b).copied().unwrap_or(0.0),
                );
                let linked = between
                    .get(a)
                    .and_then(|row| row.get(b))
                    .copied()
                    .unwrap_or(0);
                // Groups that link may sit closer than groups that do not.
                let want = ra + rb + if linked > 0 { gap * 0.6 } else { gap };
                // Too close: apart. Linked and far: a little nearer, never inside `want`.
                let move_by = if far < want {
                    -(want - far) * 0.5
                } else if linked > 0 {
                    (far - want) * 0.04 * (linked.min(6) as f32)
                } else {
                    // Everyone drifts in a little, so unlinked groups do not wander off.
                    (far - want) * 0.005
                };
                let (fx, fy) = (dx / far * move_by, dy / far * move_by);
                if let Some(p) = push.get_mut(a) {
                    p.0 += fx;
                    p.1 += fy;
                }
                if let Some(p) = push.get_mut(b) {
                    p.0 -= fx;
                    p.1 -= fy;
                }
            }
        }
        for (spot, force) in at.iter_mut().zip(&push) {
            spot.0 += force.0 - spot.0 * pull_x;
            spot.1 += force.1 - spot.1 * pull_y;
        }
    }
    at
}

/// How the graph is looked at: a zoom about the middle of the canvas, and a slide on top of it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GraphCam {
    zoom: f32,
    pan: (f32, f32),
}

impl Default for GraphCam {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: (0.0, 0.0),
        }
    }
}

/// What the graph canvas draws and answers.
struct GraphView {
    cam: GraphCam,
    data: Arc<GraphData>,
    selected: Option<String>,
}

#[derive(Default)]
struct GraphHover {
    over: Option<usize>,
    /// Where a drag of the empty page began, and the pan it began from.
    drag: Option<(iced::Point, (f32, f32))>,
}

/// Room kept clear round the graph, in pixels, so nothing is drawn to the edge.
const GRAPH_MARGIN: f32 = 56.0;

impl GraphCam {
    /// The look after `lines` of wheel at `at`, with the dot under the pointer staying where it
    /// is. `None` when it would not change, at the ends of the zoom.
    fn zoomed(self, lines: f32, at: iced::Point, size: Size) -> Option<Self> {
        let zoom = (self.zoom * 1.12_f32.powf(lines)).clamp(0.4, 8.0);
        if (zoom - self.zoom).abs() < 1e-4 {
            return None;
        }
        let (mid_x, mid_y) = (size.width / 2.0, size.height / 2.0);
        let ratio = zoom / self.zoom;
        Some(Self {
            zoom,
            pan: (
                at.x - mid_x - (at.x - mid_x - self.pan.0) * ratio,
                at.y - mid_y - (at.y - mid_y - self.pan.1) * ratio,
            ),
        })
    }
}

impl GraphView {
    /// How the world fits the canvas: the scale, and where the world's left and top land. The
    /// scale is the same both ways, so a circle stays round. A lone group is drawn as large as the
    /// room allows, up to four times, so what is selected fills the page.
    fn fit(&self, bounds: iced::Rectangle) -> (f32, f32, f32) {
        let (left, top, right, bottom) = self.data.bounds;
        let (world_w, world_h) = ((right - left).max(1.0), (bottom - top).max(1.0));
        let room_w = (bounds.width - GRAPH_MARGIN * 2.0).max(40.0);
        let room_h = (bounds.height - GRAPH_MARGIN * 2.0).max(40.0);
        let scale = (room_w / world_w).min(room_h / world_h).min(4.0);
        let x = GRAPH_MARGIN + (room_w - world_w * scale) / 2.0 - left * scale;
        let y = GRAPH_MARGIN + (room_h - world_h * scale) / 2.0 - top * scale;
        // The look is a zoom about the middle, then a slide. It is the same line for every dot.
        let (zoom, (slide_x, slide_y)) = (self.cam.zoom, self.cam.pan);
        let (mid_x, mid_y) = (bounds.width / 2.0, bounds.height / 2.0);
        (
            scale * zoom,
            mid_x * (1.0 - zoom) + x * zoom + slide_x,
            mid_y * (1.0 - zoom) + y * zoom + slide_y,
        )
    }

    fn spot(&self, x: f32, y: f32, bounds: iced::Rectangle) -> iced::Point {
        let (scale, ox, oy) = self.fit(bounds);
        iced::Point::new(ox + x * scale, oy + y * scale)
    }

    /// A dashed line, so it is not mistaken for a link between notes.
    fn dashed(
        &self,
        frame: &mut canvas::Frame,
        area: iced::Rectangle,
        ink: &Ink,
        ends: ((f32, f32), (f32, f32)),
        touches: bool,
    ) {
        let line = canvas::Path::line(
            self.spot(ends.0.0, ends.0.1, area),
            self.spot(ends.1.0, ends.1.1, area),
        );
        frame.stroke(
            &line,
            canvas::Stroke {
                line_dash: canvas::LineDash {
                    segments: &[6.0, 4.0],
                    offset: 0,
                },
                ..canvas::Stroke::default()
                    .with_width(if touches { 2.0 } else { 1.2 })
                    .with_color(Color {
                        a: if touches { 0.95 } else { 0.5 },
                        ..ink.text
                    })
            },
        );
    }

    /// Where a line from a point toward a circle meets the circle, or nothing when the point is
    /// inside it.
    fn circle_edge(point: (f32, f32), circle: &GraphGroup) -> Option<(f32, f32)> {
        let (dx, dy) = (point.0 - circle.x, point.1 - circle.y);
        let far = dx.hypot(dy);
        (far > circle.r).then(|| {
            (
                circle.x + dx / far * circle.r,
                circle.y + dy / far * circle.r,
            )
        })
    }

    /// The links that have a group at one end: a note to a group, a group to a note, and a group
    /// to a group. A line meets a circle at its edge, and none is drawn to a circle that holds the
    /// other end.
    fn draw_group_links(
        &self,
        frame: &mut canvas::Frame,
        area: iced::Rectangle,
        ink: &Ink,
        mine: Option<usize>,
        over: Option<usize>,
    ) {
        let (nodes, groups) = (&self.data.nodes, &self.data.groups);
        for &(from, to) in &self.data.group_edges {
            let (Some(dot), Some(circle)) = (nodes.get(from), groups.get(to)) else {
                continue;
            };
            if let Some(edge) = Self::circle_edge((dot.x, dot.y), circle) {
                let touches = mine == Some(from) || over == Some(from);
                self.dashed(frame, area, ink, ((dot.x, dot.y), edge), touches);
            }
        }
        for &(from, to) in &self.data.from_groups {
            let (Some(circle), Some(dot)) = (groups.get(from), nodes.get(to)) else {
                continue;
            };
            if let Some(edge) = Self::circle_edge((dot.x, dot.y), circle) {
                let touches = mine == Some(to) || over == Some(to);
                self.dashed(frame, area, ink, (edge, (dot.x, dot.y)), touches);
            }
        }
        for &(from, to) in &self.data.group_pairs {
            let (Some(a), Some(b)) = (groups.get(from), groups.get(to)) else {
                continue;
            };
            // One inside the other is already a link by the picture.
            if (a.x - b.x).hypot(a.y - b.y) + a.r.min(b.r) <= a.r.max(b.r) {
                continue;
            }
            if let (Some(left), Some(right)) = (
                Self::circle_edge((b.x, b.y), a),
                Self::circle_edge((a.x, a.y), b),
            ) {
                self.dashed(frame, area, ink, (left, right), false);
            }
        }
    }

    /// The groups first: a wide soft circle, and the group's name at the top of it.
    fn draw_groups(
        &self,
        frame: &mut canvas::Frame,
        area: iced::Rectangle,
        scale: f32,
        ink: &Ink,
        shade_of: &dyn Fn(usize) -> Color,
    ) {
        for (index, group) in self.data.groups.iter().enumerate() {
            let color = shade_of(index);
            let middle = self.spot(group.x, group.y, area);
            let circle = canvas::Path::circle(middle, group.r * scale);
            // A circle inside a circle is a little paler, with a thinner line and smaller name.
            let grow = scale.sqrt().clamp(1.0, 1.8);
            let (wash, line, size) = if group.depth == 0 {
                (0.13, 0.4, 13.0 * grow)
            } else {
                (0.10, 0.5, 11.0 * grow)
            };
            frame.fill(&circle, Color { a: wash, ..color });
            frame.stroke(
                &circle,
                canvas::Stroke::default()
                    .with_width(if group.depth == 0 { 1.2 } else { 0.9 })
                    .with_color(Color { a: line, ..color }),
            );
            frame.fill_text(canvas::Text {
                content: group.name.clone(),
                position: iced::Point::new(middle.x, middle.y - group.r * scale + 8.0),
                max_width: (group.r * scale * 1.6).max(60.0),
                color: Color {
                    a: 0.85,
                    ..ink.text
                },
                size: iced::Pixels(size),
                font: sans(),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Top,
                ..canvas::Text::default()
            });
        }
    }

    fn nearest(&self, at: iced::Point, bounds: iced::Rectangle) -> Option<usize> {
        self.data
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let spot = self.spot(node.x, node.y, bounds);
                (index, (spot.x - at.x).hypot(spot.y - at.y))
            })
            .filter(|(_, far)| *far <= 12.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }
}

/// The color of a task that is late. The only status color the window has so far.
const OVERDUE: Color = Color {
    r: 0.86,
    g: 0.36,
    b: 0.31,
    a: 1.0,
};

const GRAPH_SHADES: [Color; 6] = [
    Color {
        r: 0.38,
        g: 0.65,
        b: 0.88,
        a: 1.0,
    },
    Color {
        r: 0.93,
        g: 0.62,
        b: 0.35,
        a: 1.0,
    },
    Color {
        r: 0.55,
        g: 0.78,
        b: 0.50,
        a: 1.0,
    },
    Color {
        r: 0.80,
        g: 0.50,
        b: 0.75,
        a: 1.0,
    },
    Color {
        r: 0.90,
        g: 0.80,
        b: 0.40,
        a: 1.0,
    },
    Color {
        r: 0.50,
        g: 0.75,
        b: 0.75,
        a: 1.0,
    },
];

impl canvas::Program<Message> for GraphView {
    type State = GraphHover;

    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let here = cursor.position_in(bounds);
        let over = here.and_then(|at| self.nearest(at, bounds));
        match event {
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
                if let Some(node) = over.and_then(|found| self.data.nodes.get(found)) {
                    return Some(
                        canvas::Action::publish(Message::GraphPick(node.id.clone())).and_capture(),
                    );
                }
                state.drag = here.map(|at| (at, self.cam.pan));
                state
                    .drag
                    .map(|_| canvas::Action::request_redraw().and_capture())
            }
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => {
                state.drag.take().map(|_| canvas::Action::request_redraw())
            }
            iced::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => {
                if let (Some((start, base)), Some(at)) = (state.drag, here) {
                    let cam = GraphCam {
                        zoom: self.cam.zoom,
                        pan: (base.0 + at.x - start.x, base.1 + at.y - start.y),
                    };
                    return Some(canvas::Action::publish(Message::GraphCamera(cam)).and_capture());
                }
                if over == state.over {
                    return None;
                }
                state.over = over;
                Some(canvas::Action::request_redraw())
            }
            iced::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                let at = here?;
                let lines = match delta {
                    iced::mouse::ScrollDelta::Lines { y, .. } => *y,
                    iced::mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                let cam = self.cam.zoomed(lines, at, bounds.size())?;
                Some(canvas::Action::publish(Message::GraphCamera(cam)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let ink = ink_of(theme);
        let area = iced::Rectangle::new(iced::Point::ORIGIN, bounds.size());
        let (scale, _, _) = self.fit(area);
        let shade_of = |group: usize| {
            self.data
                .groups
                .get(group)
                .and_then(|group| group.shade)
                .and_then(|shade| GRAPH_SHADES.get(shade % GRAPH_SHADES.len()).copied())
                .unwrap_or(ink.muted)
        };
        self.draw_groups(&mut frame, area, scale, &ink, &shade_of);
        let mine = self
            .selected
            .as_ref()
            .and_then(|id| self.data.nodes.iter().position(|node| node.id == *id));
        // Lines over the circles. A link from one group to another is the one to see.
        for &(from, to) in &self.data.edges {
            let (Some(a), Some(b)) = (self.data.nodes.get(from), self.data.nodes.get(to)) else {
                continue;
            };
            let across = a.group != b.group;
            let touches = mine == Some(from)
                || mine == Some(to)
                || state.over == Some(from)
                || state.over == Some(to);
            let line = canvas::Path::line(self.spot(a.x, a.y, area), self.spot(b.x, b.y, area));
            let (width, alpha) = match (across, touches) {
                (_, true) => (2.2, 0.95),
                (true, false) => (1.6, 0.6),
                (false, false) => (1.0, 0.3),
            };
            frame.stroke(
                &line,
                canvas::Stroke::default()
                    .with_width(width)
                    .with_color(Color {
                        a: alpha,
                        ..ink.text
                    }),
            );
        }
        self.draw_group_links(&mut frame, area, &ink, mine, state.over);
        // When the picture is drawn large, the dots and the words grow a little with it.
        let grow = scale.sqrt().clamp(1.0, 1.8);
        // Dots far enough apart to name each one are named, however many there are.
        let few = self.data.nodes.len() <= 30 || scale * DOT_ROOM >= 70.0;
        for (index, node) in self.data.nodes.iter().enumerate() {
            let spot = self.spot(node.x, node.y, area);
            let color = shade_of(node.group);
            let chosen = mine == Some(index);
            let radius = grow
                * if chosen {
                    7.0
                } else if state.over == Some(index) {
                    6.0
                } else {
                    5.0
                };
            frame.fill(&canvas::Path::circle(spot, radius), color);
            frame.stroke(
                &canvas::Path::circle(spot, radius),
                canvas::Stroke::default()
                    .with_width(1.0)
                    .with_color(Color { a: 0.7, ..ink.text }),
            );
            if chosen {
                frame.stroke(
                    &canvas::Path::circle(spot, radius + 3.0),
                    canvas::Stroke::default()
                        .with_width(1.5)
                        .with_color(ink.text),
                );
            }
            if chosen || state.over == Some(index) || few {
                // A long title breaks onto lines at this width instead of running on.
                frame.fill_text(canvas::Text {
                    content: node.title.clone(),
                    position: iced::Point::new(spot.x + radius + 5.0, spot.y),
                    max_width: 110.0 * grow,
                    color: ink.text,
                    size: iced::Pixels(12.0 * grow),
                    font: sans(),
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        _bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> iced::mouse::Interaction {
        if state.over.is_some() {
            iced::mouse::Interaction::Pointer
        } else {
            iced::mouse::Interaction::default()
        }
    }
}

/// The handle on a note in a group. Pressing it starts moving the note in that group.
fn grip(handle: iced_image::Handle, group: &str, id: &str) -> Element<'static, Message> {
    let face =
        mouse_area(container(iced_image::Image::new(handle).width(20).height(20)).padding(5))
            .on_press(Message::DragStart {
                group: group.to_owned(),
                id: id.to_owned(),
            })
            .interaction(iced::mouse::Interaction::Grab);
    hover_label(face, "Drag to move it in this group")
}

/// A line in the accent color, drawn where a note being moved would land.
fn drop_bar() -> Element<'static, Message> {
    container(column![])
        .height(3)
        .width(Fill)
        .style(|theme| {
            let ink = ink_of(theme);
            container::Style {
                background: Some(iced::Background::Color(ink.accent)),
                border: iced::Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into()
}

fn is_tasks_note(note: &NoteSummary) -> bool {
    note.title == "Tasks" && !note.conflict
}

fn is_habits_note(note: &NoteSummary) -> bool {
    note.title == HABITS_NOTE && !note.conflict
}

/// A group's own note starts its title with this and has the group's key after it. It holds what
/// links from the group, and whatever else is written about it. It is not in the list, the
/// groups, the graph, or the palette, and is opened from the group.
const GROUP_NOTE_PREFIX: &str = "#:";

fn group_note_title(key: &str) -> String {
    format!("{GROUP_NOTE_PREFIX}{key}")
}

/// The group a note is the note of, by its key.
fn group_note_key(title: &str) -> Option<&str> {
    title
        .strip_prefix(GROUP_NOTE_PREFIX)
        .filter(|key| !key.is_empty())
}

fn is_group_note(note: &NoteSummary) -> bool {
    group_note_key(&note.title).is_some() && !note.conflict
}

/// Close a card, then do something.
fn chain_edit(first: Message, then: Message) -> Message {
    Message::Chain(vec![first, then])
}

/// A note the app keeps for a tab or a group: the Tasks note, the Habits note, and each group's own note. They are not in the list
/// of notes, the groups, the graph, or the palette. Each is opened from its own tab.
fn is_foundation_note(note: &NoteSummary) -> bool {
    is_tasks_note(note) || is_habits_note(note) || is_group_note(note)
}

fn card_style(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.surface)),
        text_color: Some(ink.text),
        border: iced::Border {
            radius: 12.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.18),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

fn section_card(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.surface)),
        text_color: Some(ink.text),
        border: iced::Border {
            radius: 14.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        ..Default::default()
    }
}

/// The one box that holds the message and the buttons beside it.
fn composer_box(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.field)),
        text_color: Some(ink.text),
        border: iced::Border {
            radius: 14.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        ..Default::default()
    }
}

fn field_well(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.field)),
        text_color: Some(ink.text),
        border: iced::Border {
            radius: 10.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        ..Default::default()
    }
}

fn settings_card<'a>(title: &'static str, body: Element<'a, Message>) -> Element<'a, Message> {
    container(
        column![text(title).font(serif()).size(22), body]
            .spacing(14)
            .width(Fill),
    )
    .padding(20)
    .width(Fill)
    .style(section_card)
    .into()
}

fn hover_label(
    face: impl Into<Element<'static, Message>>,
    label: &'static str,
) -> Element<'static, Message> {
    tooltip(
        face,
        container(text(label).size(12))
            .padding([4, 8])
            .style(card_style),
        tooltip::Position::Top,
    )
    .gap(6)
    .into()
}

/// One layer over the window, dimmed, with `content` on it: a card in the middle, or a sheet at
/// an edge. A press on the dim part sends `close`. A press on the content is the content's, and
/// is not taken as a press outside it. It is one layer and not two, so that nothing above the
/// dim part can take the press away from it.
fn dim_layer(
    content: Element<'_, Message>,
    close: Message,
    align: iced::alignment::Horizontal,
    pad: f32,
) -> Element<'_, Message> {
    mouse_area(
        container(mouse_area(content).on_press(Message::FieldDone))
            .width(Fill)
            .height(Fill)
            .align_x(align)
            .align_y(iced::alignment::Vertical::Center)
            .padding(pad)
            .style(|_theme: &Theme| container::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    0.0, 0.0, 0.0, 0.38,
                ))),
                ..Default::default()
            }),
    )
    .on_press(close)
    .into()
}

fn bubble_style(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.surface)),
        text_color: Some(ink.text),
        border: iced::Border {
            radius: 10.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn mine_style(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.accent)),
        text_color: Some(ink.on_accent),
        border: iced::Border {
            radius: 14.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn theirs_style(theme: &Theme) -> container::Style {
    let mut style = bubble_style(theme);
    style.border.radius = 14.0.into();
    style
}

struct ChatBubble {
    text: String,
    time: String,
    day: String,
    unix: Option<u64>,
    mine: bool,
    sender: String,
    cite: Option<String>,
    /// The id of the message, which a reaction names.
    id: String,
    reactions: Vec<ambient_cli::Reaction>,
}

fn file_chip(
    name: &str,
    path: Option<PathBuf>,
    video: bool,
    mine: bool,
) -> Element<'static, Message> {
    let label = if video {
        format!("Video · {name}")
    } else {
        name.to_owned()
    };
    if let Some(path) = path {
        button(text(format!("Open {label}")).size(14))
            .padding([8.0, 14.0])
            .on_press(Message::OpenPath(path))
            .style(move |theme, status| file_chip_style(theme, status, mine))
            .into()
    } else {
        text(format!("{label} · not on this computer"))
            .size(13)
            .style(move |theme: &Theme| {
                let ink = ink_of(theme);
                iced::widget::text::Style {
                    color: Some(if mine { ink.on_accent } else { ink.text }),
                }
            })
            .into()
    }
}

fn file_chip_style(theme: &Theme, status: button::Status, mine: bool) -> button::Style {
    let ink = ink_of(theme);
    if !mine {
        return ghost_style(theme, status);
    }
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Some(iced::Background::Color(Color {
            a: 0.16,
            ..ink.on_accent
        })),
        _ => Some(iced::Background::Color(Color {
            a: 0.08,
            ..ink.on_accent
        })),
    };
    button::Style {
        background,
        text_color: ink.on_accent,
        border: iced::Border {
            radius: 8.0.into(),
            width: 1.0,
            color: Color {
                a: 0.45,
                ..ink.on_accent
            },
        },
        ..Default::default()
    }
}

fn format_button(
    label: &'static str,
    hint_text: &'static str,
    kind: FormatKind,
) -> Element<'static, Message> {
    let face = button(text(label).size(13))
        .padding([6.0, 10.0])
        .on_press(Message::Format(kind))
        .style(ghost_style);
    hover_label(face, hint_text)
}

fn pill_button(
    label: &'static str,
    hint_text: &'static str,
    message: Message,
) -> Element<'static, Message> {
    let face = button(text(label).size(13))
        .padding([4.0, 8.0])
        .on_press(message)
        .style(ghost_style);
    tooltip(
        face,
        container(text(hint_text).size(12))
            .padding([4, 8])
            .style(card_style),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}

fn pill_style(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        text_color: Some(ink.text),
        background: Some(iced::Background::Color(ink.surface)),
        border: iced::Border {
            radius: 16.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        ..Default::default()
    }
}

fn clean_tag(raw: &str) -> Option<String> {
    let tag = raw.trim().trim_start_matches('#').trim();
    if tag.is_empty() || tag.len() > 60 || tag.contains(['%', ',', '\n', '|']) {
        return None;
    }
    // `Novel / Part 1` and `Novel/Part 1` are the same group path.
    let parts = tag_path(tag);
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

fn format_caption(label: &'static str) -> Element<'static, Message> {
    text(label).size(11).into()
}

fn chat_words(words: String) -> Element<'static, Message> {
    text(words)
        .size(15)
        .wrapping(iced::advanced::text::Wrapping::WordOrGlyph)
        .into()
}

fn push_tasks(rows: &mut Vec<TaskRow>, id: &str, title: &str, body: &str) {
    let found = markdown::task_lines(body);
    let kids = |line: usize| {
        let mine = found.iter().filter(|task| task.parent == Some(line));
        (mine.clone().filter(|task| task.done).count(), mine.count())
    };
    for task in &found {
        rows.push(TaskRow {
            note_id: id.to_owned(),
            note_title: title.to_owned(),
            line: task.line,
            done: task.done,
            due: due::Due::of(&markdown::without_cites(&task.text)),
            priority: markdown::task_priority(&task.text),
            depth: task.depth,
            parent: task.parent,
            kids: kids(task.line),
            text: task.text.clone(),
        });
    }
}

fn slim_bar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(4.0)
        .scroller_width(3.0)
        .margin(2.0)
}

/// Pixels a wheel notch moves a page of this height. Iced moves a fixed 60, which is slow in a
/// tall window. This is the step GTK takes, the page height to the power of two thirds, kept
/// between 60 and 150 so a small window is not left slower than before and a large one is not
/// jumpy. A touchpad sends pixels, already scaled by the system, and is left alone.
fn wheel_step(page: f32) -> f32 {
    page.max(1.0).powf(2.0 / 3.0).clamp(60.0, 150.0)
}

/// Stands over the whole window and scales a wheel notch before any scroll area sees it.
struct Wheel<'a> {
    child: Element<'a, Message>,
}

impl iced::advanced::widget::Widget<Message, Theme, iced::Renderer> for Wheel<'_> {
    fn size(&self) -> Size<iced::Length> {
        self.child.as_widget().size()
    }

    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(&[self.child.as_widget()]);
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let Some(child) = tree.children.first_mut() else {
            return iced::advanced::layout::Node::new(Size::ZERO);
        };
        self.child.as_widget_mut().layout(child, renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &iced::Rectangle,
    ) {
        let Some(child) = tree.children.first_mut() else {
            return;
        };
        let scaled = match event {
            iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Lines { x, y },
            }) => {
                // Iced multiplies a line by 60, so this is the factor that makes it the step.
                let by = wheel_step(layout.bounds().height) / 60.0;
                Some(iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                    delta: iced::mouse::ScrollDelta::Lines {
                        x: x * by,
                        y: y * by,
                    },
                }))
            }
            _ => None,
        };
        self.child.as_widget_mut().update(
            child,
            scaled.as_ref().unwrap_or(event),
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        let Some(child) = tree.children.first() else {
            return;
        };
        self.child
            .as_widget()
            .draw(child, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::advanced::mouse::Interaction {
        let Some(child) = tree.children.first() else {
            return iced::advanced::mouse::Interaction::None;
        };
        self.child
            .as_widget()
            .mouse_interaction(child, layout, cursor, viewport, renderer)
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        let Some(child) = tree.children.first_mut() else {
            return;
        };
        self.child
            .as_widget_mut()
            .operate(child, layout, renderer, operation);
    }

    /// What floats over the window belongs to something inside it, and has to be passed up. It
    /// was not, and so no menu under a button and no hover label was ever drawn.
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let child = tree.children.first_mut()?;
        self.child
            .as_widget_mut()
            .overlay(child, layout, renderer, viewport, translation)
    }
}

impl<'a> From<Wheel<'a>> for Element<'a, Message> {
    fn from(wheel: Wheel<'a>) -> Self {
        Element::new(wheel)
    }
}

/// Room between content and the bar. The bar is drawn over the content, so without this it sits
/// on the edge of a button or a line of text.
const BAR_ROOM: f32 = 10.0;

fn window_event(
    event: iced::Event,
    status: iced::event::Status,
    _id: iced::window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Window(
            iced::window::Event::Resized(size) | iced::window::Event::Opened { size, .. },
        ) => Some(Message::Resized(size)),
        iced::Event::Window(iced::window::Event::Moved(at)) => Some(Message::Moved(at)),
        iced::Event::Window(iced::window::Event::FileDropped(path)) => {
            Some(Message::FileDropped(path))
        }
        iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) => {
            Some(Message::Mods {
                command: mods.control() || mods.command(),
                shift: mods.shift(),
            })
        }
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::ClockTick),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            // Where a menu opens. Two numbers, and no message, so moving never goes to `update`.
            context::note_pointer(position);
            None
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == iced::event::Status::Ignored
                && (matches!(
                    key.as_ref(),
                    Key::Named(iced::keyboard::key::Named::ContextMenu)
                ) || (modifiers.shift()
                    && matches!(key.as_ref(), Key::Named(iced::keyboard::key::Named::F10)))) =>
        {
            Some(Message::ContextKey)
        }
        iced::Event::Mouse(iced::mouse::Event::WheelScrolled { .. }) => scroll_seen(),
        iced::Event::Mouse(
            iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)
            | iced::mouse::Event::CursorLeft,
        )
        | iced::Event::Window(iced::window::Event::Unfocused)
        | iced::Event::Touch(
            iced::touch::Event::FingerLifted { .. } | iced::touch::Event::FingerLost { .. },
        ) => Some(Message::SelectStop),
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == iced::event::Status::Ignored && task_key(&key, modifiers).is_some() =>
        {
            task_key(&key, modifiers)
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == iced::event::Status::Ignored
                && (modifiers.control() || modifiers.command())
                && !modifiers.shift()
                && overlay_hotkey(&key).is_some() =>
        {
            overlay_hotkey(&key)
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == iced::event::Status::Ignored
                && (modifiers.control() || modifiers.command())
                && matches!(key.as_ref(), Key::Character(text) if text.eq_ignore_ascii_case("f")) =>
        {
            Some(Message::FindOpen)
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
            if status == iced::event::Status::Ignored
                && (modifiers.control() || modifiers.command())
                && matches!(key.as_ref(), Key::Character(".")) =>
        {
            Some(Message::ToggleFocus)
        }
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key,
            modifiers,
            text,
            ..
        }) if status == iced::event::Status::Ignored => {
            ignored_key(&key, text.as_deref(), modifiers).map(Message::TypedIgnored)
        }
        _ => None,
    }
}

/// The keys that open the palette (`P`, and `K` where the editor is not using it for a link) and
/// the quick capture box (`J`), from anywhere in the window.
/// The facts about a note the settings panel can show, by the key that is kept when one is
/// hidden, and in the order they are shown.
/// The places a note can be in the writing. A status is kept as the words, so a note that has
/// another keeps it, but these are the ones to choose from.
const STATUSES: &[&str] = &["To do", "First draft", "Revised", "Final", "Done"];

const NOTE_FACTS: &[(&str, &str)] = &[
    ("home", "Home device"),
    ("tags", "Tags"),
    ("link", "Link"),
    ("changed", "Changed"),
    ("words", "Words"),
    ("id", "Note ID"),
];

/// A task line's label taken apart, so one part can change and the line be written back in its
/// one order: the words, the priority token, the due moment, then any note citations.
struct LabelParts {
    words: String,
    /// The groups, written after the words as `#group` and not shown in the title.
    tags: Vec<String>,
    priority: Option<taskmeta::Priority>,
    due: Option<due::Due>,
    marks: Vec<String>,
}

impl LabelParts {
    fn of(label: &str) -> Self {
        Self {
            words: markdown::task_words(label),
            tags: markdown::task_tags(label),
            priority: markdown::task_priority(label),
            due: due::Due::of(&markdown::without_cites(label)),
            marks: markdown::cite_marks(label),
        }
    }

    fn label(&self) -> String {
        // A tag typed into the words is moved to the groups, so the words are the title only.
        let mut tags = self.tags.clone();
        for tag in taskmeta::inline_tags(&self.words) {
            if !tags.iter().any(|have| have.eq_ignore_ascii_case(&tag)) {
                tags.push(tag);
            }
        }
        let mut words = taskmeta::strip_tags(&self.words);
        for tag in &tags {
            if !words.is_empty() {
                words.push(' ');
            }
            words.push('#');
            words.push_str(tag);
        }
        let mut label = due::Due::write(
            &taskmeta::with_priority(&words, self.priority),
            self.due.as_ref(),
        );
        for mark in &self.marks {
            label.push(' ');
            label.push_str(mark);
        }
        label
    }
}

/// How far a task is put off.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SnoozeTo {
    /// A few hours on, today if there is a day left for it.
    Later,
    Tomorrow,
    /// The Monday after today.
    NextWeek,
}

/// Where the panel puts a task's day: a button for each.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DueTo {
    Today,
    Tomorrow,
    NextWeek,
    Clear,
}

/// The due moment a task has once it is put off. A time and a repeat it had are kept. Putting
/// off a task with no date gives it one.
fn snoozed(current: Option<due::Due>, to: SnoozeTo, today: dates::Date, minutes: u32) -> due::Due {
    let keep = current.map_or((None, None), |due| (due.time, due.repeat));
    let (date, time) = match to {
        SnoozeTo::Later => {
            // Three hours on, to the next half hour. Too late in the day, it is nine tomorrow.
            let at = (minutes + 180).div_ceil(30) * 30;
            if at >= 24 * 60 {
                (today.plus_days(1), due::Time::new(9, 0))
            } else {
                (Some(today), due::Time::new(at / 60, at % 60))
            }
        }
        SnoozeTo::Tomorrow => (today.plus_days(1), keep.0),
        SnoozeTo::NextWeek => {
            let ahead = (8 - today.weekday()) % 7;
            (
                today.plus_days(i64::from(if ahead == 0 { 7 } else { ahead })),
                keep.0,
            )
        }
    };
    due::Due {
        date: date.unwrap_or(today),
        time,
        repeat: keep.1,
    }
}

/// The most personal words listed at once in Settings.
const WORDS_SHOWN: usize = 100;

/// The note the habits are written in.
const HABITS_NOTE: &str = "Habits";

/// The sections of Settings, by the name each is found by, and what the link to it says.
const SETTINGS_SECTIONS: [(&str, &str); 11] = [
    ("settings-card", "Your card"),
    ("settings-appearance", "Appearance"),
    ("settings-writing", "Writing"),
    ("settings-spelling", "Spelling"),
    ("settings-time", "Time and dates"),
    ("settings-devices", "Devices"),
    ("settings-recovery", "Recovery"),
    ("settings-people", "People"),
    ("settings-backup", "Back up"),
    ("settings-notes", "Your notes"),
    ("settings-keys", "Keys"),
];

/// Finds where a section of Settings starts, counted from the top of what scrolls, so the page
/// can be moved to it. Layout is read, not changed.
struct SectionTop {
    scroller: iced::widget::Id,
    target: iced::widget::Id,
    content_top: Option<f32>,
    target_top: Option<f32>,
}

impl SectionTop {
    fn see_container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        if id == Some(&self.target) {
            self.target_top = Some(bounds.y);
        }
    }

    fn see_scroller(&mut self, id: Option<&iced::widget::Id>, content_bounds: iced::Rectangle) {
        if id == Some(&self.scroller) {
            self.content_top = Some(content_bounds.y);
        }
    }

    fn found(&self) -> Option<f32> {
        Some(self.target_top? - self.content_top?)
    }
}

impl iced::advanced::widget::Operation<f32> for SectionTop {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<f32>),
    ) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        self.see_container(id, bounds);
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::widget::Id>,
        _bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        self.see_scroller(id, content_bounds);
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<f32> {
        self.found()
            .map_or(iced::advanced::widget::operation::Outcome::None, |top| {
                iced::advanced::widget::operation::Outcome::Some(top)
            })
    }
}

/// The same, for a test that walks the layout with the plain operation.
#[cfg(test)]
impl iced::advanced::widget::Operation for SectionTop {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        self.see_container(id, bounds);
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::widget::Id>,
        _bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        self.see_scroller(id, content_bounds);
    }
}

/// One choice made in the writing settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WritingPick {
    Font(profile::WriteFont),
    Size(profile::WriteSize),
    Width(profile::WriteWidth),
    Density(profile::Density),
}

/// What the palette offers while the caret is in a table.
const TABLE_ACTIONS: [(&str, &str, table::Op); 5] = [
    ("Table: line up the columns", "Tidy", table::Op::Tidy),
    (
        "Table: add a column",
        "After this one",
        table::Op::AddColumn,
    ),
    ("Table: delete this column", "", table::Op::DeleteColumn),
    ("Table: add a row", "Below this one", table::Op::AddRow),
    ("Table: delete this row", "", table::Op::DeleteRow),
];

/// The tag that makes a note a template.
const TEMPLATES: &str = "Templates";

/// One line of the command palette.
struct PaletteRow {
    label: String,
    hint: String,
    run: Message,
}

/// Every word typed is somewhere in the label, capitals ignored. Nothing typed matches all.
fn palette_matches(query: &str, label: &str) -> bool {
    let label = label.to_lowercase();
    query
        .split_whitespace()
        .all(|word| label.contains(&word.to_lowercase()))
}

/// `2026-11-25 Wednesday`: the title of a day's note. It sorts by date and names the day.
fn daily_title(day: dates::Date) -> String {
    format!("{day} {}", day.weekday_full())
}

/// `example.org` out of `https://example.org/path?x`, for the chip.
fn link_host(link: &str) -> String {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let rest = rest.strip_prefix("mailto:").unwrap_or(rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    clip_chars(host.to_owned(), 28)
}

fn overlay_hotkey(key: &Key) -> Option<Message> {
    match key.as_ref() {
        Key::Character(text)
            if text.eq_ignore_ascii_case("p") || text.eq_ignore_ascii_case("k") =>
        {
            Some(Message::PaletteOpen)
        }
        Key::Character(text) if text.eq_ignore_ascii_case("j") => Some(Message::CaptureOpen),
        _ => None,
    }
}

/// While a card is up: Escape closes it, and the arrows move through the palette.
fn overlay_key(
    event: iced::Event,
    _status: iced::event::Status,
    _id: iced::window::Id,
) -> Option<Message> {
    let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) = event else {
        return None;
    };
    match key.as_ref() {
        Key::Named(iced::keyboard::key::Named::Escape) => Some(Message::CloseOverlays),
        Key::Named(iced::keyboard::key::Named::ArrowDown) => Some(Message::PaletteMove(1)),
        Key::Named(iced::keyboard::key::Named::ArrowUp) => Some(Message::PaletteMove(-1)),
        Key::Named(iced::keyboard::key::Named::Enter) => Some(Message::ContextEnter),
        _ => None,
    }
}

/// The room a subtask is moved in, by how many tasks it is inside.
fn depth_room(depth: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let steps = depth.min(4) as f32;
    steps * 24.0
}

fn priority_color(priority: taskmeta::Priority) -> Color {
    match priority {
        taskmeta::Priority::One => OVERDUE,
        taskmeta::Priority::Two => GRAPH_SHADES[1],
        taskmeta::Priority::Three => GRAPH_SHADES[0],
    }
}

/// What the tools of a task are on, so they can be read over the words under them.
fn tool_tray(theme: &Theme) -> container::Style {
    let ink = ink_of(theme);
    container::Style {
        background: Some(iced::Background::Color(ink.surface)),
        border: iced::Border {
            radius: 8.0.into(),
            width: 1.0,
            color: ink.hairline,
        },
        ..Default::default()
    }
}

/// A task's room: padding, and a soft wash while the pointer is on it or it is the picked one.
fn task_frame(inside: Element<'_, Message>, wash: bool) -> Element<'_, Message> {
    container(inside)
        .width(Fill)
        .padding([10.0, 6.0])
        .style(move |theme: &Theme| {
            let ink = ink_of(theme);
            container::Style {
                background: wash.then_some(iced::Background::Color(ink.surface)),
                border: iced::Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into()
}

/// The id after (or before) the current one in a list, or the first when none is current. `None`
/// for an empty list or when the end is reached.
fn step_from(ids: &[String], current: Option<&String>, down: bool) -> Option<String> {
    let at = current.and_then(|id| ids.iter().position(|have| have == id));
    let next = match at {
        Some(at) if down => at.checked_add(1).filter(|next| *next < ids.len())?,
        Some(at) => at.checked_sub(1)?,
        None => 0,
    };
    ids.get(next).cloned()
}

fn task_key(key: &Key, modifiers: iced::keyboard::Modifiers) -> Option<Message> {
    if modifiers.control() || modifiers.command() || modifiers.logo() {
        return None;
    }
    match key.as_ref() {
        Key::Named(iced::keyboard::key::Named::Enter) if !modifiers.alt() && !modifiers.shift() => {
            Some(Message::TogglePicked)
        }
        Key::Named(iced::keyboard::key::Named::ArrowDown) if modifiers.alt() => {
            Some(Message::NudgeTask { up: false })
        }
        Key::Named(iced::keyboard::key::Named::ArrowUp) if modifiers.alt() => {
            Some(Message::NudgeTask { up: true })
        }
        Key::Named(iced::keyboard::key::Named::ArrowDown) => Some(Message::PickTask { down: true }),
        Key::Named(iced::keyboard::key::Named::ArrowUp) => Some(Message::PickTask { down: false }),
        _ => None,
    }
}

/// The log is anchored at the end, so an offset of 0 is the latest line. A value near 1 is
/// not: that reading is for a list anchored at the top, and using it made the bottom shake.
fn chat_is_at_end(content: f32, view: f32, offset: f32) -> bool {
    let room = content - view;
    room <= 1.0 || !offset.is_finite() || offset <= 24.0
}

fn chat_at_end(view: iced::widget::scrollable::Viewport) -> Message {
    Message::ChatAtEnd(chat_is_at_end(
        view.content_bounds().height,
        view.bounds().height,
        view.absolute_offset().y,
    ))
}

fn snap_chat_latest<T>() -> Task<T> {
    iced::widget::operation::snap_to(
        iced::widget::Id::new("chat-log"),
        iced::widget::operation::RelativeOffset::START,
    )
}

fn done_key(task: &TaskRow) -> String {
    format!("{}\t{}", task.note_id, markdown::task_words(&task.text))
}

fn vscroll<'a>(content: impl Into<Element<'a, Message>>) -> scrollable::Scrollable<'a, Message> {
    vscroll_flush(container(content).width(Fill).padding(iced::Padding {
        top: 0.0,
        right: BAR_ROOM,
        bottom: 0.0,
        left: 0.0,
    }))
}

/// A vertical scroll with no room kept for the bar, for a page that has made its own.
fn vscroll_flush<'a>(
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(slim_bar()))
        .style(scroll_style)
}

fn hscroll<'a>(content: impl Into<Element<'a, Message>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(container(content).padding(iced::Padding {
        top: 0.0,
        right: 0.0,
        bottom: BAR_ROOM,
        left: 0.0,
    }))
    .direction(scrollable::Direction::Horizontal(slim_bar()))
    .style(scroll_style)
}

/// How long a scrollbar stays visible after the last scroll.
const SCROLL_SHOWN: Duration = Duration::from_millis(700);

/// Milliseconds since the start of the process at the last scroll, or `u64::MAX` for never.
static LAST_SCROLL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

fn since_start() -> Duration {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

/// Whether a wake to hide the scrollbar is already waiting. A burst of wheel ticks asks for one.
static SCROLL_WAKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A wheel tick. It costs one atomic store, so scrolling never goes through `update` or rebuilds
/// the view. Only the first tick of a burst sends a message, to start the wake that hides the bar.
fn scroll_seen() -> Option<Message> {
    note_scroll();
    if SCROLL_WAKE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        None
    } else {
        Some(Message::Scrolled)
    }
}

fn note_scroll() {
    let at = u64::try_from(since_start().as_millis()).unwrap_or(u64::MAX - 1);
    LAST_SCROLL.store(at, std::sync::atomic::Ordering::Relaxed);
}

fn scrolled_recently() -> bool {
    let last = LAST_SCROLL.load(std::sync::atomic::Ordering::Relaxed);
    let now = u64::try_from(since_start().as_millis()).unwrap_or(u64::MAX - 1);
    last != u64::MAX
        && now.saturating_sub(last) < u64::try_from(SCROLL_SHOWN.as_millis()).unwrap_or(0)
}

/// A scrollbar is not drawn. It shows faintly for a moment after the pane under the pointer is
/// scrolled, and clearly while the pointer is on the bar itself, so it can still be dragged.
fn scroll_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let ink = ink_of(theme);
    let thumb = Color {
        a: thumb_alpha(status, scrolled_recently()),
        ..ink.muted
    };
    let rail = scrollable::Rail {
        background: None,
        border: iced::Border {
            radius: 2.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        scroller: scrollable::Scroller {
            background: iced::Background::Color(thumb),
            border: iced::Border {
                radius: 2.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
        },
    };
    style.vertical_rail = rail;
    style.horizontal_rail = rail;
    style.gap = None;
    style
}

/// Opacity of the thumb. `recent` is whether the last scroll was a moment ago.
fn thumb_alpha(status: scrollable::Status, recent: bool) -> f32 {
    if scroll_hot(status) {
        0.62
    } else if recent
        && matches!(
            status,
            scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. }
        )
    {
        0.32
    } else {
        0.0
    }
}

fn scroll_hot(status: scrollable::Status) -> bool {
    matches!(
        status,
        scrollable::Status::Hovered {
            is_horizontal_scrollbar_hovered: true,
            ..
        } | scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        } | scrollable::Status::Dragged {
            is_horizontal_scrollbar_dragged: true,
            ..
        } | scrollable::Status::Dragged {
            is_vertical_scrollbar_dragged: true,
            ..
        }
    )
}

fn hairline() -> Element<'static, Message> {
    container(column![])
        .height(1)
        .width(Fill)
        .style(|theme| {
            let ink = ink_of(theme);
            container::Style {
                background: Some(iced::Background::Color(ink.hairline)),
                ..Default::default()
            }
        })
        .into()
}

fn hairline_v() -> Element<'static, Message> {
    container(column![])
        .width(1)
        .height(Fill)
        .style(|theme| {
            let ink = ink_of(theme);
            container::Style {
                background: Some(iced::Background::Color(ink.hairline)),
                ..Default::default()
            }
        })
        .into()
}

fn action_label(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(14))
        .padding([10.0, 16.0])
        .on_press(message)
        .style(action_style)
        .into()
}

fn danger_label(label: &'static str, message: Message) -> Element<'static, Message> {
    button(text(label).size(14))
        .padding([10.0, 16.0])
        .on_press(message)
        .style(danger_style)
        .into()
}

fn danger_style(theme: &Theme, status: button::Status) -> button::Style {
    let ink = ink_of(theme);
    let danger = Color::from_rgb8(184, 78, 62);
    let background = match status {
        button::Status::Hovered => mix(danger, Color::WHITE, 0.08),
        button::Status::Pressed => mix(danger, Color::BLACK, 0.16),
        button::Status::Disabled => mix(danger, ink.bg, 0.45),
        button::Status::Active => danger,
    };
    button::Style {
        background: Some(iced::Background::Color(background)),
        text_color: Color::from_rgb8(0xED, 0xEA, 0xDE),
        border: iced::Border {
            radius: 8.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn action_fill(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(14).width(Fill))
        .width(Fill)
        .padding([8.0, 14.0])
        .on_press(message)
        .style(action_style)
        .into()
}

fn ghost_label(label: &str, message: Message) -> Element<'_, Message> {
    button(text(label).size(14))
        .padding([8.0, 14.0])
        .on_press(message)
        .style(ghost_style)
        .into()
}

fn ghost_label_owned(label: String, message: Message) -> Element<'static, Message> {
    button(text(label).size(14))
        .padding([8.0, 14.0])
        .on_press(message)
        .style(ghost_style)
        .into()
}

fn segment(label: &str, active: bool, message: Message) -> Element<'static, Message> {
    button(text(label.to_owned()).size(14).width(Fill))
        .width(Fill)
        .padding([8.0, 10.0])
        .on_press(message)
        .style(segment_style(active))
        .into()
}

fn chat_row(
    label: &str,
    who: &str,
    preview: &str,
    time: &str,
    id: &str,
    selected: bool,
    fresh: bool,
) -> Element<'static, Message> {
    let label = label.to_owned();
    let who = who.to_owned();
    let preview = preview.to_owned();
    let time = time.to_owned();
    let id = id.to_owned();
    let mut head = row![text(label).size(15).width(Fill)].align_y(iced::Alignment::Center);
    if fresh {
        head = head.push(text("New").size(12).style(fresh_style));
    }
    if !time.is_empty() {
        head = head.push(text(time).size(12).style(muted_style));
    }
    let mut lines = column![head].spacing(2).width(Fill);
    if !who.is_empty() {
        lines = lines.push(text(who).size(12).style(muted_style));
    }
    if !preview.is_empty() {
        lines = lines.push(text(preview).size(12).style(muted_style));
    }
    mouse_area(
        button(lines)
            .width(Fill)
            .padding([8.0, 10.0])
            .on_press(Message::SelectChat(id.clone()))
            .style(list_row(selected)),
    )
    .on_right_press(Message::OpenContext(context::Target::Chat(id)))
    .into()
}

fn clip_chars(text: String, max: usize) -> String {
    if text.chars().count() <= max {
        text
    } else {
        text.chars().take(max).collect()
    }
}

const PASS_FACE: Color = Color::from_rgb8(0x14, 0x1C, 0x2C);
const PASS_PAPER: Color = Color::from_rgb8(0xF6, 0xF1, 0xE6);
const PASS_SOFT: Color = Color::from_rgb8(0xC5, 0xCD, 0xD6);
const PASS_FAINT: Color = Color::from_rgb8(0x8E, 0x98, 0xA6);

/// The card as an object. The same face in either theme, so it reads as something you hold.
fn wallet_pass(name: &str, line: &str, key: &str) -> Element<'static, Message> {
    let named = !name.trim().is_empty();
    let shown = if named {
        name.trim().to_owned()
    } else {
        "Your name".to_owned()
    };
    let name_color = if named { PASS_PAPER } else { PASS_FAINT };
    let mut body = column![pass_top(name, key)]
        .spacing(18)
        .width(Fill)
        .height(Fill);
    body = body.push(text(shown).font(serif()).size(36).color(name_color));
    if !line.trim().is_empty() {
        body = body.push(text(line.trim().to_owned()).size(16).color(PASS_SOFT));
    }
    body = body.push(space().height(Fill));
    body = body.push(pass_rule());
    body = body.push(pass_foot(key));
    let face = container(body).padding([22, 24]).width(Fill).height(Fill);
    container(face)
        .height(280)
        .width(Fill)
        .clip(true)
        .style(pass_face)
        .into()
}

fn pass_top(name: &str, key: &str) -> Element<'static, Message> {
    row![
        text("AERODASH").size(12).color(PASS_SOFT),
        space().width(Fill),
        pass_seal(name, key),
    ]
    .align_y(iced::Alignment::Center)
    .width(Fill)
    .into()
}

fn pass_seal(name: &str, key: &str) -> Element<'static, Message> {
    let letter = name
        .chars()
        .find(|glyph| glyph.is_alphanumeric())
        .map_or_else(|| "·".to_owned(), |glyph| glyph.to_uppercase().to_string());
    let color = if key.is_empty() {
        PASS_FAINT
    } else {
        face_color(key)
    };
    container(text(letter).size(16).color(Color::WHITE))
        .width(42)
        .height(42)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                radius: 21.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        })
        .into()
}

fn pass_rule() -> Element<'static, Message> {
    container(column![])
        .height(1)
        .width(Fill)
        .style(|_theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
                0.96, 0.94, 0.90, 0.18,
            ))),
            ..Default::default()
        })
        .into()
}

fn pass_foot(key: &str) -> Element<'static, Message> {
    row![
        column![
            text("KEY").size(11).color(PASS_FAINT),
            text(pass_number(key)).size(16).color(PASS_PAPER),
        ]
        .spacing(2),
        space().width(Fill),
        button(text("Copy link").size(13).color(PASS_PAPER))
            .padding([8, 14])
            .on_press(Message::CopyLink)
            .style(pass_copy),
    ]
    .align_y(iced::Alignment::Center)
    .width(Fill)
    .into()
}

fn pass_number(key: &str) -> String {
    let short: String = key
        .chars()
        .take(8)
        .map(|glyph| glyph.to_ascii_uppercase())
        .collect();
    if short.is_empty() {
        return "···· ····".to_owned();
    }
    let mut out = String::new();
    for (index, glyph) in short.chars().enumerate() {
        if index == 4 {
            out.push(' ');
        }
        out.push(glyph);
    }
    out
}

fn pass_face(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(iced::Background::Color(PASS_FACE)),
        text_color: Some(PASS_PAPER),
        border: iced::Border {
            radius: 22.0.into(),
            width: 1.0,
            color: Color::from_rgba(0.96, 0.94, 0.90, 0.14),
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.42),
            offset: iced::Vector::new(0.0, 16.0),
            blur_radius: 32.0,
        },
        ..Default::default()
    }
}

fn pass_copy(_theme: &Theme, status: button::Status) -> button::Style {
    let wash = match status {
        button::Status::Hovered => 0.16,
        button::Status::Pressed => 0.24,
        _ => 0.08,
    };
    button::Style {
        background: Some(iced::Background::Color(Color::from_rgba(
            0.96, 0.94, 0.90, wash,
        ))),
        text_color: PASS_PAPER,
        border: iced::Border {
            radius: 20.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

/// An initial and a name for someone else in a group. The color comes from their key.
fn speaker(name: &str, key: &str) -> Element<'static, Message> {
    let letter = name
        .chars()
        .find(|glyph| glyph.is_alphanumeric())
        .map_or_else(|| "?".to_owned(), |glyph| glyph.to_uppercase().to_string());
    let color = face_color(key);
    let mark = container(text(letter).size(11).color(Color::WHITE))
        .width(22)
        .height(22)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_theme| container::Style {
            background: Some(iced::Background::Color(color)),
            text_color: Some(Color::WHITE),
            border: iced::Border {
                radius: 11.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        });
    row![mark, text(name.to_owned()).size(12).style(muted_style)]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .into()
}

fn face_color(key: &str) -> Color {
    const PALETTE: [[u8; 3]; 8] = [
        [184, 84, 72],
        [196, 132, 58],
        [58, 138, 96],
        [58, 116, 168],
        [124, 90, 176],
        [168, 72, 116],
        [62, 132, 146],
        [138, 106, 64],
    ];
    let n = key
        .bytes()
        .fold(0_usize, |acc, byte| acc.wrapping_add(usize::from(byte)));
    let [r, g, b] = PALETTE
        .get(n % PALETTE.len())
        .copied()
        .unwrap_or([184, 84, 72]);
    Color::from_rgb8(r, g, b)
}

fn guide_line(title: &'static str, body: &'static str) -> Element<'static, Message> {
    column![
        text(title).font(serif()).size(22),
        text(body).size(14).style(muted_style),
    ]
    .spacing(4)
    .into()
}

fn chat_preview(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    let mut out: String = line.chars().take(72).collect();
    if line.chars().count() > 72 {
        out.push_str("...");
    }
    out
}

fn edit_burst(action: &text_editor::Action) -> Option<Burst> {
    match action {
        text_editor::Action::Edit(text_editor::Edit::Insert(_)) => Some(Burst::Type),
        text_editor::Action::Edit(text_editor::Edit::Backspace | text_editor::Edit::Delete) => {
            Some(Burst::Erase)
        }
        text_editor::Action::Edit(
            text_editor::Edit::Paste(_)
            | text_editor::Edit::Enter
            | text_editor::Edit::Indent
            | text_editor::Edit::Unindent,
        ) => Some(Burst::Break),
        _ => None,
    }
}

fn fresh_style(theme: &Theme) -> iced::widget::text::Style {
    let ink = ink_of(theme);
    iced::widget::text::Style {
        color: Some(ink.accent),
    }
}

fn muted_style(theme: &Theme) -> iced::widget::text::Style {
    let ink = ink_of(theme);
    iced::widget::text::Style {
        color: Some(ink.muted),
    }
}

fn copy_style(theme: &Theme, status: button::Status, mine: bool) -> button::Style {
    let ink = ink_of(theme);
    let text_color = if mine {
        Color {
            a: 0.85,
            ..ink.on_accent
        }
    } else {
        ink.muted
    };
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Some(iced::Background::Color(Color {
            a: 0.12,
            ..if mine { ink.on_accent } else { ink.text }
        })),
        _ => None,
    };
    button::Style {
        background,
        text_color,
        border: iced::Border {
            radius: 6.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn icon_button(handle: iced_image::Handle, message: Message) -> Element<'static, Message> {
    button(iced_image::Image::new(handle).width(22).height(22))
        .padding(6)
        .on_press(message)
        .style(icon_style)
        .into()
}

/// The height of the formatting bar, for sliding it. Close enough that it does not jump.
const FORMAT_BAR: f32 = 32.0;

/// Room kept above the writing in focus, for the small title and the buttons beside it.
const FOCUS_TOP: f32 = 34.0;

/// How wide the page has to be for a bar to have everything on one line. Under it the bar has two.
const BAR_ONE_ROW: f32 = 700.0;

/// About how much of a note's bar the end takes: the two dropdown buttons, the count of links, and
/// the focus button. A title wider than what is left of the bar is cut off, and says so.
const NOTE_TAIL: f32 = 440.0;

/// How long a page takes to fade in when the tab changes.
const FADE: Duration = Duration::from_millis(140);

/// How long a panel takes to slide in or out.
const SLIDE: Duration = Duration::from_millis(220);

/// Something that slides between shown and hidden. It only moves for a moment after it is set,
/// and the window only redraws on a timer while it does.
struct Slide {
    open: bool,
    since: Instant,
}

impl Slide {
    /// Already in place, with nothing moving.
    fn settled(open: bool) -> Self {
        Self {
            open,
            since: Instant::now()
                .checked_sub(SLIDE.saturating_mul(2))
                .unwrap_or_else(Instant::now),
        }
    }

    fn set(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.since = Instant::now();
        }
    }

    /// Put it in place at once, with no slide.
    fn jump(&mut self, open: bool) {
        *self = Self::settled(open);
    }

    fn moving(&self) -> bool {
        self.since.elapsed() < SLIDE
    }

    /// 0 when hidden and 1 when shown, easing out.
    fn shown(&self) -> f32 {
        let t = (self.since.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        if self.open { eased } else { 1.0 - eased }
    }
}

/// A size a person can read: `812 bytes`, `340 KB`, `3.4 MB`, `1.2 GB`.
fn size_label(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    let tenths = |unit: u64| bytes.saturating_mul(10) / unit;
    if bytes < KB {
        format!("{bytes} bytes")
    } else if bytes < MB {
        format!("{} KB", bytes / KB)
    } else if bytes < GB {
        format!("{}.{} MB", tenths(MB) / 10, tenths(MB) % 10)
    } else {
        format!("{}.{} GB", tenths(GB) / 10, tenths(GB) % 10)
    }
}

/// A key the editor did not take. It is put into the page here, so it is not lost.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Typed {
    Text(String),
    Enter,
    Backspace,
    Delete,
}

/// What a key that no widget handled should type, if anything.
///
/// The live editor is a widget whose focus lives in its place in the tree. When it moves, as it
/// does after Enter or when a space wraps a word onto another row, the new one starts without
/// focus, and the app asks for focus again a moment later. A key pressed in that moment is
/// ignored by the editor and is gone. The window sees every key an editor ignored, so it can
/// type them. A key the editor did take is captured, and is not seen here, so nothing is typed
/// twice. A key with Ctrl, Cmd, Alt, or the Super key is a shortcut and is left alone.
fn ignored_key(
    key: &Key,
    text: Option<&str>,
    modifiers: iced::keyboard::Modifiers,
) -> Option<Typed> {
    use iced::keyboard::key::Named;
    if modifiers.control() || modifiers.command() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::Enter) => Some(Typed::Enter),
        Key::Named(Named::Backspace) => Some(Typed::Backspace),
        Key::Named(Named::Delete) => Some(Typed::Delete),
        Key::Named(Named::Space) => Some(Typed::Text(" ".to_owned())),
        _ => {
            let typed: String = text?.chars().filter(|ch| !ch.is_control()).collect();
            (!typed.is_empty()).then_some(Typed::Text(typed))
        }
    }
}

fn focus_named(name: &'static str) -> Task<Message> {
    iced::widget::operation::focus(iced::widget::Id::new(name))
}

#[derive(Clone, Copy)]
enum Mini {
    Search,
    Pencil,
    Trash,
    Up,
    Down,
    Focus,
    Gear,
    Graph,
    Grip,
    Plus,
    Quote,
    Send,
    Lamp,
    More,
    Board,
    Outline,
    Pages,
    Note,
    Check,
    Export,
}

fn mini_button(
    handle: iced_image::Handle,
    hint_text: &'static str,
    message: Message,
) -> Element<'static, Message> {
    let face = button(iced_image::Image::new(handle).width(20).height(20))
        .padding(5)
        .on_press(message)
        .style(icon_style);
    hover_label(face, hint_text)
}

fn mini_handle(kind: Mini, dark: bool) -> iced_image::Handle {
    use std::sync::OnceLock;
    static HANDLES: OnceLock<[iced_image::Handle; 40]> = OnceLock::new();
    let handles = HANDLES.get_or_init(|| {
        let ink = [0xED, 0xEA, 0xDE];
        let day = [0x1C, 0x19, 0x17];
        [
            iced_image::Handle::from_bytes(icon_png(ink, search_ink)),
            iced_image::Handle::from_bytes(icon_png(day, search_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, pencil_ink)),
            iced_image::Handle::from_bytes(icon_png(day, pencil_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, trash_ink)),
            iced_image::Handle::from_bytes(icon_png(day, trash_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, up_ink)),
            iced_image::Handle::from_bytes(icon_png(day, up_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, down_ink)),
            iced_image::Handle::from_bytes(icon_png(day, down_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, focus_ink)),
            iced_image::Handle::from_bytes(icon_png(day, focus_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, gear_ink)),
            iced_image::Handle::from_bytes(icon_png(day, gear_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, graph_ink)),
            iced_image::Handle::from_bytes(icon_png(day, graph_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, grip_ink)),
            iced_image::Handle::from_bytes(icon_png(day, grip_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, plus_ink)),
            iced_image::Handle::from_bytes(icon_png(day, plus_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, quote_ink)),
            iced_image::Handle::from_bytes(icon_png(day, quote_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, send_ink)),
            iced_image::Handle::from_bytes(icon_png(day, send_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, lamp_ink)),
            iced_image::Handle::from_bytes(icon_png(day, lamp_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, more_ink)),
            iced_image::Handle::from_bytes(icon_png(day, more_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, board_ink)),
            iced_image::Handle::from_bytes(icon_png(day, board_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, outline_ink)),
            iced_image::Handle::from_bytes(icon_png(day, outline_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, pages_ink)),
            iced_image::Handle::from_bytes(icon_png(day, pages_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, note_ink)),
            iced_image::Handle::from_bytes(icon_png(day, note_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, check_ink)),
            iced_image::Handle::from_bytes(icon_png(day, check_ink)),
            iced_image::Handle::from_bytes(icon_png(ink, export_ink)),
            iced_image::Handle::from_bytes(icon_png(day, export_ink)),
        ]
    });
    let index = match kind {
        Mini::Search => 0,
        Mini::Pencil => 2,
        Mini::Trash => 4,
        Mini::Up => 6,
        Mini::Down => 8,
        Mini::Focus => 10,
        Mini::Gear => 12,
        Mini::Graph => 14,
        Mini::Grip => 16,
        Mini::Plus => 18,
        Mini::Quote => 20,
        Mini::Send => 22,
        Mini::Lamp => 24,
        Mini::More => 26,
        Mini::Board => 28,
        Mini::Outline => 30,
        Mini::Pages => 32,
        Mini::Note => 34,
        Mini::Check => 36,
        Mini::Export => 38,
    } + usize::from(!dark);
    handles
        .get(index)
        .cloned()
        .unwrap_or_else(|| iced_image::Handle::from_bytes(Vec::new()))
}

fn icon_png(color: [u8; 3], ink: fn(f64, f64) -> bool) -> Vec<u8> {
    let size = 64_u32;
    let mut pixels = vec![0_u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = f64::from(x) - 31.5;
            let dy = f64::from(y) - 31.5;
            if !ink(dx, dy) {
                continue;
            }
            let index = ((y * size + x) * 4) as usize;
            if let Some(pixel) = pixels.get_mut(index..index.saturating_add(4)) {
                pixel.copy_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
    }
    encode_png(&pixels, size)
}

fn search_ink(dx: f64, dy: f64) -> bool {
    let ox = dx + 6.0;
    let oy = dy + 6.0;
    let radius = ox.hypot(oy);
    if (11.0..15.0).contains(&radius) {
        return true;
    }
    dx > 4.0 && dy > 4.0 && dx < 20.0 && dy < 20.0 && (dx - dy).abs() < 2.8 && radius > 14.0
}

fn pencil_ink(dx: f64, dy: f64) -> bool {
    let u = (dx + dy) * std::f64::consts::FRAC_1_SQRT_2;
    let v = (dy - dx) * std::f64::consts::FRAC_1_SQRT_2;
    if (-16.0..8.0).contains(&u) && v.abs() < 3.0 {
        return true;
    }
    (8.0..16.0).contains(&u) && v.abs() < (16.0 - u) * 0.55
}

fn trash_ink(dx: f64, dy: f64) -> bool {
    let x = dx.abs();
    let handle = (-21.0..-16.5).contains(&dy) && x < 5.0 && (dy > -18.2 || x > 3.2);
    let lid = (-16.5..-13.0).contains(&dy) && x < 16.0;
    let side = (-12.0..15.0).contains(&dy) && (x - 11.0).abs() < 1.7;
    let bottom = (13.0..16.5).contains(&dy) && x < 12.0;
    handle || lid || side || bottom
}

/// Four corner brackets around a dot: a viewfinder, for writing with nothing else in view.
fn focus_ink(dx: f64, dy: f64) -> bool {
    let x = dx.abs();
    let y = dy.abs();
    let upright = (16.0..20.5).contains(&x) && (8.0..=20.5).contains(&y);
    let across = (16.0..20.5).contains(&y) && (8.0..=20.5).contains(&x);
    upright || across || x.hypot(y) < 4.5
}

/// A bulb and a short base. Spotlight, in focus.
fn lamp_ink(dx: f64, dy: f64) -> bool {
    let bulb = dx.hypot(dy + 6.0);
    let ring = (9.0..13.5).contains(&bulb);
    let neck = (4.0..9.0).contains(&dy) && dx.abs() < 2.6;
    let base = (9.0..13.0).contains(&dy) && dx.abs() < 7.0 && !(10.2..=11.6).contains(&dy);
    ring || neck || base
}

/// Three dots in a row: more, which is the menu of what can be done with the thing.
fn more_ink(dx: f64, dy: f64) -> bool {
    [-14.0, 0.0, 14.0]
        .iter()
        .any(|at| (dx - at).hypot(dy) < 4.6)
}

/// Four index cards: the board.
fn board_ink(dx: f64, dy: f64) -> bool {
    (4.0..=17.0).contains(&dx.abs()) && (4.0..=17.0).contains(&dy.abs())
}

/// Three lines, each with a dot before it: the outline.
fn outline_ink(dx: f64, dy: f64) -> bool {
    [-13.0, 0.0, 13.0].iter().any(|at| {
        (dy - at).abs() < 2.6 && ((-3.0..=19.0).contains(&dx) || (dx + 16.0).hypot(dy - at) < 3.6)
    })
}

/// A page with a second behind it: a group written as one.
fn pages_ink(dx: f64, dy: f64) -> bool {
    let outline = |x0: f64, x1: f64, y0: f64, y1: f64| {
        let inside = (x0..=x1).contains(&dx) && (y0..=y1).contains(&dy);
        let within = (x0 + 3.2..=x1 - 3.2).contains(&dx) && (y0 + 3.2..=y1 - 3.2).contains(&dy);
        inside && !within
    };
    // The page in front hides the corner of the one behind it.
    let front = (-6.0..=18.0).contains(&dx) && (-8.0..=19.0).contains(&dy);
    outline(-6.0, 18.0, -8.0, 19.0) || (outline(-18.0, 10.0, -19.0, 11.0) && !front)
}

/// A page with a few lines on it: a note.
fn note_ink(dx: f64, dy: f64) -> bool {
    let (x, y) = (dx.abs(), dy);
    let edge = (12.0..15.5).contains(&x) && (-19.0..=19.0).contains(&y);
    let rim = x <= 15.5 && ((-19.0..-15.6).contains(&y) || (15.6..=19.0).contains(&y));
    let lines = x < 8.0 && [-5.0, 3.0, 11.0].iter().any(|at| (y - at).abs() < 1.7);
    edge || rim || lines
}

/// A box with a tick in it: a task.
fn check_ink(dx: f64, dy: f64) -> bool {
    let (x, y) = (dx.abs(), dy.abs());
    let on_edge = x.max(y) <= 18.0 && x.max(y) >= 14.6;
    let near = |a: (f64, f64), b: (f64, f64)| {
        let (vx, vy) = (b.0 - a.0, b.1 - a.1);
        let along = (((dx - a.0) * vx + (dy - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        (dx - (a.0 + vx * along)).hypot(dy - (a.1 + vy * along)) < 2.4
    };
    on_edge || near((-8.0, 1.0), (-2.0, 8.0)) || near((-2.0, 8.0), (9.0, -7.0))
}

/// An arrow leaving a tray: export.
fn export_ink(dx: f64, dy: f64) -> bool {
    let shaft = dx.abs() < 2.4 && (-9.0..=7.0).contains(&dy);
    let head = (-19.0..-5.0).contains(&dy) && dx.abs() < (dy + 19.0) * 0.75;
    let tray_floor = (13.0..16.6).contains(&dy) && dx.abs() <= 17.0;
    let tray_side = dx.abs() > 13.6 && dx.abs() <= 17.0 && (5.0..=16.6).contains(&dy);
    shaft || head || tray_floor || tray_side
}

/// A cross: add.
fn plus_ink(dx: f64, dy: f64) -> bool {
    (dx.abs() < 3.2 && dy.abs() < 18.0) || (dy.abs() < 3.2 && dx.abs() < 18.0)
}

/// A pair of square brackets round a dot: a reference to another note.
fn quote_ink(dx: f64, dy: f64) -> bool {
    let x = dx.abs();
    let y = dy.abs();
    let stem = (12.0..16.5).contains(&x) && y < 19.0;
    let serif = (12.0..21.0).contains(&x) && (15.0..19.0).contains(&y);
    stem || serif || dx.hypot(dy) < 3.8
}

/// A paper plane pointing right: send.
fn send_ink(dx: f64, dy: f64) -> bool {
    // A dart: tip at the right, a notch in the middle of the back. Even-odd test on four points.
    let points = [(-19.0, -16.0), (21.0, 0.0), (-19.0, 16.0), (-9.0, 0.0)];
    let mut inside = false;
    // Each edge runs from the point before it, round to the first.
    for (edge, (px, py)) in points.iter().enumerate() {
        let (qx, qy) = points
            .get(edge.checked_sub(1).unwrap_or(points.len() - 1))
            .copied()
            .unwrap_or((*px, *py));
        if (*py > dy) != (qy > dy) && dx < (qx - px) * (dy - py) / (qy - py) + px {
            inside = !inside;
        }
    }
    inside
}

/// Two columns of three dots: something to take hold of.
fn grip_ink(dx: f64, dy: f64) -> bool {
    [-8.0, 8.0].iter().any(|x: &f64| {
        [-14.0, 0.0, 14.0]
            .iter()
            .any(|y: &f64| (dx - x).hypot(dy - y) < 4.6)
    })
}

/// Three dots joined by lines: notes and links.
fn graph_ink(dx: f64, dy: f64) -> bool {
    let dots = [(-14.0, 12.0), (14.0, 12.0), (0.0, -14.0)];
    if dots
        .iter()
        .any(|(x, y): &(f64, f64)| (dx - x).hypot(dy - y) < 6.5)
    {
        return true;
    }
    // A line between each pair: close to the segment.
    let near = |a: (f64, f64), b: (f64, f64)| {
        let (vx, vy) = (b.0 - a.0, b.1 - a.1);
        let along = (((dx - a.0) * vx + (dy - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        (dx - (a.0 + vx * along)).hypot(dy - (a.1 + vy * along)) < 2.2
    };
    near(dots[0], dots[1]) || near(dots[1], dots[2]) || near(dots[0], dots[2])
}

/// A ring with eight teeth and a hole: settings.
fn gear_ink(dx: f64, dy: f64) -> bool {
    let radius = dx.hypot(dy);
    if !(6.5..=19.5).contains(&radius) {
        return false;
    }
    let tooth = (dy.atan2(dx) * 8.0).cos() > -0.1;
    radius <= 14.5 || (tooth && radius <= 19.5)
}

fn up_ink(dx: f64, dy: f64) -> bool {
    chevron_ink(true, dx, dy)
}

fn down_ink(dx: f64, dy: f64) -> bool {
    chevron_ink(false, dx, dy)
}

fn chevron_ink(up: bool, dx: f64, dy: f64) -> bool {
    let y = if up { dy + 2.0 } else { -dy + 2.0 };
    let x = dx.abs();
    let target = (y + 12.0) * (14.0 / 18.0);
    (-12.0..8.0).contains(&y) && (x - target).abs() < 2.4 && x < 16.0
}

/// One handle for each accent and theme, made the first time it is asked for. The icons are drawn
/// in the accent, so a change of accent asks for new ones.
fn accent_icon(
    cache: &'static [std::sync::OnceLock<iced_image::Handle>; 16],
    dark: bool,
    make: impl FnOnce([u8; 3]) -> Vec<u8>,
) -> iced_image::Handle {
    let at = usize::from(accent::current() as u8) * 2 + usize::from(!dark);
    cache.get(at).map_or_else(
        || iced_image::Handle::from_bytes(Vec::new()),
        |slot| {
            slot.get_or_init(|| iced_image::Handle::from_bytes(make(accent::rgb(dark))))
                .clone()
        },
    )
}

fn gear_handle(dark: bool) -> iced_image::Handle {
    static HANDLES: [std::sync::OnceLock<iced_image::Handle>; 16] =
        [const { std::sync::OnceLock::new() }; 16];
    accent_icon(&HANDLES, dark, gear_png)
}

fn gear_png(color: [u8; 3]) -> Vec<u8> {
    let Ok(icon) = image::load_from_memory(include_bytes!("../icons/settings.png")) else {
        return Vec::new();
    };
    let icon = icon.to_rgba8();
    let (width, height) = icon.dimensions();
    let mut pixels = icon.into_raw();
    for chunk in pixels.chunks_exact_mut(4) {
        let Ok(pixel) = <&mut [u8; 4]>::try_from(chunk) else {
            continue;
        };
        if pixel[3] == 0 {
            continue;
        }
        pixel[0] = color[0];
        pixel[1] = color[1];
        pixel[2] = color[2];
    }
    let mut buf = Vec::new();
    let encoder = ::image::codecs::png::PngEncoder::new(Cursor::new(&mut buf));
    let _ = encoder.write_image(&pixels, width, height, ::image::ExtendedColorType::Rgba8);
    buf
}

fn mode_handle(dark: bool) -> iced_image::Handle {
    static HANDLES: [std::sync::OnceLock<iced_image::Handle>; 16] =
        [const { std::sync::OnceLock::new() }; 16];
    accent_icon(&HANDLES, dark, |color| mode_png(dark, color))
}

fn mode_png(sun: bool, color: [u8; 3]) -> Vec<u8> {
    let size = 64_u32;
    let mut pixels = vec![0_u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = f64::from(x) - 31.5;
            let dy = f64::from(y) - 31.5;
            if !mode_ink(sun, dx, dy) {
                continue;
            }
            let index = ((y * size + x) * 4) as usize;
            if let Some(pixel) = pixels.get_mut(index..index.saturating_add(4)) {
                pixel.copy_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
    }
    encode_png(&pixels, size)
}

fn mode_ink(sun: bool, dx: f64, dy: f64) -> bool {
    let radius = dx.hypot(dy);
    if sun {
        if radius < 9.5 {
            return true;
        }
        if !(13.5..22.0).contains(&radius) {
            return false;
        }
        let angle = dy.atan2(dx);
        let step = std::f64::consts::FRAC_PI_4;
        let nearest = (angle / step).round() * step;
        (angle - nearest).abs() < 0.18
    } else {
        let bite = (dx - 9.0).hypot(dy - 1.0);
        radius < 16.0 && bite > 13.5
    }
}

fn encode_png(pixels: &[u8], size: u32) -> Vec<u8> {
    let mut buf = Vec::new();
    let encoder = ::image::codecs::png::PngEncoder::new(Cursor::new(&mut buf));
    let _ = encoder.write_image(pixels, size, size, ::image::ExtendedColorType::Rgba8);
    buf
}

fn globe_handle(color: [u8; 3]) -> iced_image::Handle {
    use std::sync::OnceLock;
    static HANDLES: OnceLock<[iced_image::Handle; 3]> = OnceLock::new();
    let handles = HANDLES.get_or_init(|| {
        [
            iced_image::Handle::from_bytes(globe_png([140, 133, 122])),
            iced_image::Handle::from_bytes(globe_png([184, 78, 62])),
            iced_image::Handle::from_bytes(globe_png([46, 140, 96])),
        ]
    });
    if color == [184, 78, 62] {
        handles[1].clone()
    } else if color == [46, 140, 96] {
        handles[2].clone()
    } else {
        handles[0].clone()
    }
}

fn globe_png(color: [u8; 3]) -> Vec<u8> {
    let size = 64_u32;
    let mut pixels = vec![0_u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let dx = f64::from(x) - 31.5;
            let dy = f64::from(y) - 31.5;
            let radius = dx.hypot(dy);
            if radius > 28.0 {
                continue;
            }
            let ring = radius > 25.5;
            let equator = dy.abs() < 1.3;
            let meridian = dx.abs() < 1.3;
            let ellipse = ((dx / 16.0).powi(2) + (dy / 28.0).powi(2) - 1.0).abs() < 0.12;
            let ink = ring || equator || meridian || ellipse;
            let alpha = if ink { 255 } else { 48 };
            let index = ((y * size + x) * 4) as usize;
            if let Some(pixel) = pixels.get_mut(index..index.saturating_add(4)) {
                pixel.copy_from_slice(&[color[0], color[1], color[2], alpha]);
            }
        }
    }
    let mut buf = Vec::new();
    let encoder = ::image::codecs::png::PngEncoder::new(Cursor::new(&mut buf));
    let _ = encoder.write_image(&pixels, size, size, ::image::ExtendedColorType::Rgba8);
    buf
}

fn sibling(dir: &Path, suffix: &str) -> PathBuf {
    let name = dir
        .file_name()
        .and_then(|os| os.to_str())
        .unwrap_or("notebook");
    match dir.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(format!("{name}{suffix}")),
        _ => PathBuf::from(format!("{name}{suffix}")),
    }
}

fn open_task(dir: PathBuf) -> Task<Message> {
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let result = (|| {
                    let _notes = notes_lock();
                    let _chat = chat_lock();
                    let book = Notebook::open(&dir).map_err(|err| err.to_string())?;
                    let files = lane::files_of(&book);
                    lane::park_side(lane::compute(&files, &lane::OpenSnap::default()));
                    lane::park_inbox(lane::inbox_of(&dir));
                    park_notebook(book);
                    Ok(())
                })();
                let _ = sender.send(result);
            });
            receiver
                .await
                .unwrap_or_else(|_| Err("could not open this folder".to_owned()))
        },
        Message::Opened,
    )
}

fn parked_notebook() -> &'static Mutex<Option<Notebook>> {
    static PARK: Mutex<Option<Notebook>> = Mutex::new(None);
    &PARK
}

fn park_notebook(book: Notebook) {
    *parked_notebook()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(book);
}

fn take_notebook() -> Option<Notebook> {
    parked_notebook()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

fn save_task(
    dir: PathBuf,
    id: Option<String>,
    title: String,
    body: String,
    token: u64,
) -> Task<Message> {
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let result = write_snapshot(&dir, id.as_deref(), &title, &body);
                let _ = sender.send((result, title, body));
            });
            let (result, title, body) = receiver.await.unwrap_or_else(|_| {
                (
                    Err("Save stopped before it finished.".to_owned()),
                    String::new(),
                    String::new(),
                )
            });
            (token, result, title, body)
        },
        |(token, result, title, body)| Message::Saved(token, result, title, body),
    )
}

/// Make one backup and then let go of the oldest, so that `keep` remain. The folder is not
/// touched while a note or a chat is being written. Old copies go only after a new one is whole.
fn make_backup(
    dir: &Path,
    dest: &Path,
    name: &str,
    keep: u32,
    sealed: bool,
) -> Result<profile::BackupReport, String> {
    let made = {
        let _notes = notes_lock();
        let _chat = chat_lock();
        profile::backup_folder(dir, dest, name, sealed)
    };
    made.map(|mut report| {
        if let Some(root) = report.path.parent() {
            match backups::prune(root, keep) {
                Ok(removed) => report.removed = removed,
                Err(err) => report.clear_failed = Some(err),
            }
        }
        report
    })
}

fn write_snapshot(
    dir: &Path,
    id: Option<&str>,
    title: &str,
    body: &str,
) -> Result<(String, Vec<NoteSummary>), String> {
    let _notes = notes_lock();
    let book = Notebook::open(dir).map_err(|err| err.to_string())?;
    let saved = match id {
        Some(id) => {
            book.edit(id, title, body).map_err(|err| err.to_string())?;
            id.to_owned()
        }
        None => book.add(title, body).map_err(|err| err.to_string())?,
    };
    let notes = book.list().map_err(|err| err.to_string())?;
    lane::publish_saved(book);
    Ok((saved, notes))
}

fn write_chapter(
    dir: &Path,
    current: Option<&(Option<String>, String, String)>,
    title: &str,
) -> Result<MadeChapter, String> {
    let _notes = notes_lock();
    let book = Notebook::open(dir).map_err(|err| err.to_string())?;
    let saved = if let Some((id, note_title, note_body)) = current {
        let id = match id {
            Some(id) => {
                book.edit(id, note_title, note_body)
                    .map_err(|err| err.to_string())?;
                id.clone()
            }
            None => book
                .add(note_title, note_body)
                .map_err(|err| err.to_string())?,
        };
        Some(SavedDraft {
            id,
            title: note_title.clone(),
            body: note_body.clone(),
        })
    } else {
        None
    };
    let id = book.add(title, "").map_err(|err| err.to_string())?;
    let notes = book.list().map_err(|err| err.to_string())?;
    lane::publish_saved(book);
    Ok(MadeChapter { notes, id, saved })
}

fn choice_button(label: &str, active: bool, message: Message) -> Element<'_, Message> {
    button(
        text(label)
            .size(14)
            .width(Fill)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Fill)
    .padding([10.0, 12.0])
    .on_press(message)
    .style(segment_style(active))
    .into()
}

fn binding(press: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    let character = match press.key.as_ref() {
        Key::Character(key) => Some(key.to_owned()),
        _ => None,
    };
    let command = press.modifiers.control() || press.modifiers.command();
    let shift = press.modifiers.shift();
    if !command
        && !press.modifiers.alt()
        && matches!(
            press.key.as_ref(),
            Key::Named(iced::keyboard::key::Named::Tab)
        )
    {
        return Some(text_editor::Binding::Custom(Message::ShiftItems {
            back: shift,
        }));
    }
    if command
        && !shift
        && matches!(
            press.key.as_ref(),
            Key::Named(iced::keyboard::key::Named::Enter)
        )
    {
        return Some(text_editor::Binding::Custom(Message::ToggleTaskUnderCaret));
    }
    match (character.as_deref(), command, shift) {
        (Some("z" | "Z"), true, true) | (Some("y" | "Y"), true, _) => {
            Some(text_editor::Binding::Custom(Message::Redo))
        }
        // Formatting, on the same marks the buttons use. Shift keeps the ones a browser or a
        // word processor already gives to something else out of the way.
        (Some("b" | "B"), true, false) => Some(format_binding(FormatKind::Bold)),
        (Some("i" | "I"), true, false) => Some(format_binding(FormatKind::Italic)),
        (Some("k" | "K"), true, false) => Some(format_binding(FormatKind::Link)),
        (Some("e" | "E"), true, false) => Some(format_binding(FormatKind::Code)),
        (Some("x" | "X"), true, true) => Some(format_binding(FormatKind::Strike)),
        (Some("h" | "H"), true, true) => Some(format_binding(FormatKind::Highlight)),
        (Some("d" | "D"), true, true) => Some(text_editor::Binding::Custom(Message::AddWord)),
        (Some("z" | "Z"), true, false) => Some(text_editor::Binding::Custom(Message::Undo)),
        (Some("f" | "F"), true, _) => Some(text_editor::Binding::Custom(Message::FindOpen)),
        (Some("h" | "H"), true, false) => {
            Some(text_editor::Binding::Custom(Message::ReplaceToggle))
        }
        (Some("p" | "P"), true, false) => Some(text_editor::Binding::Custom(Message::PaletteOpen)),
        (Some("j" | "J"), true, false) => Some(text_editor::Binding::Custom(Message::CaptureOpen)),
        (Some("v" | "V"), true, false) => Some(text_editor::Binding::Custom(Message::PasteNote)),
        (Some("s"), true, _) => Some(text_editor::Binding::Custom(Message::Save)),
        (Some("n"), true, _) => Some(text_editor::Binding::Custom(Message::NewNote)),
        (Some("c"), true, _) => Some(text_editor::Binding::Custom(Message::CopyNote)),
        (Some("x"), true, _) => Some(text_editor::Binding::Custom(Message::CutNote)),
        _ => text_editor::Binding::from_key_press(press),
    }
}

fn format_binding(kind: FormatKind) -> text_editor::Binding<Message> {
    text_editor::Binding::Custom(Message::Format(kind))
}

fn composer_binding(press: text_editor::KeyPress) -> Option<text_editor::Binding<Message>> {
    let enter = matches!(
        press.key.as_ref(),
        Key::Named(iced::keyboard::key::Named::Enter)
    );
    if enter && press.modifiers.shift() {
        return Some(text_editor::Binding::Enter);
    }
    if enter && !press.modifiers.command() && !press.modifiers.control() && !press.modifiers.alt() {
        return Some(text_editor::Binding::Custom(Message::SendChat));
    }
    text_editor::Binding::from_key_press(press)
}

fn generate_qr(data: &str) -> Result<Vec<u8>, String> {
    if data.is_empty() {
        return Err("no data for QR".to_owned());
    }
    let code = QrCode::new(data.as_bytes()).map_err(|_| "could not make QR")?;
    let img = code
        .render::<::image::Luma<u8>>()
        .min_dimensions(200, 200)
        .build();
    let mut buf = Vec::new();
    let mut cursor = Cursor::new(&mut buf);
    let encoder = ::image::codecs::png::PngEncoder::new(&mut cursor);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ::image::ExtendedColorType::L8,
        )
        .map_err(|_| "could not encode QR")?;
    Ok(buf)
}

/// `card` floating just under `anchor`, over everything else and pushing nothing aside. It keeps
/// clear of the edges of the window, goes above the anchor when there is no room below, and a
/// press anywhere else sends `dismiss`.
fn anchored<'a>(
    anchor: impl Into<Element<'a, Message>>,
    card: Option<Element<'a, Message>>,
    dismiss: Message,
) -> Element<'a, Message> {
    Anchored {
        anchor: anchor.into(),
        card,
        dismiss,
        under: false,
    }
    .into()
}

/// `card` floating under the left edge of `anchor`, a line of the page being typed in. A press
/// elsewhere is not taken: it goes to the page, which closes the card by moving the caret. The
/// press that is on the card is the card's.
fn anchored_under<'a>(
    anchor: impl Into<Element<'a, Message>>,
    card: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    Anchored {
        anchor: anchor.into(),
        card,
        dismiss: Message::FieldDone,
        under: true,
    }
    .into()
}

struct Anchored<'a> {
    anchor: Element<'a, Message>,
    card: Option<Element<'a, Message>>,
    dismiss: Message,
    /// Left edges together and presses elsewhere left alone, instead of right edges together and
    /// a press elsewhere closing it.
    under: bool,
}

impl iced::advanced::widget::Widget<Message, Theme, iced::Renderer> for Anchored<'_> {
    fn size(&self) -> iced::Size<iced::Length> {
        self.anchor.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<iced::Length> {
        self.anchor.as_widget().size_hint()
    }

    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        let mut children = vec![iced::advanced::widget::Tree::new(&self.anchor)];
        if let Some(card) = &self.card {
            children.push(iced::advanced::widget::Tree::new(card));
        }
        children
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        match &self.card {
            Some(card) => tree.diff_children(&[self.anchor.as_widget(), card.as_widget()]),
            None => tree.diff_children(&[self.anchor.as_widget()]),
        }
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let Some(child) = tree.children.first_mut() else {
            return iced::advanced::layout::Node::new(iced::Size::ZERO);
        };
        self.anchor.as_widget_mut().layout(child, renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &iced::Rectangle,
    ) {
        let Some(child) = tree.children.first_mut() else {
            return;
        };
        self.anchor.as_widget_mut().update(
            child, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        let Some(child) = tree.children.first() else {
            return;
        };
        self.anchor
            .as_widget()
            .draw(child, renderer, theme, style, layout, cursor, viewport);
    }

    /// What an operation looks for, a field to focus or a scroll area, is in the anchor. Without
    /// this the line being typed in was out of reach of `focus`, so it was never focused and
    /// drew no caret until a key was pressed.
    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        let Some(child) = tree.children.first_mut() else {
            return;
        };
        self.anchor
            .as_widget_mut()
            .operate(child, layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::advanced::mouse::Interaction {
        let Some(child) = tree.children.first() else {
            return iced::advanced::mouse::Interaction::None;
        };
        self.anchor
            .as_widget()
            .mouse_interaction(child, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let (anchor_tree, card_trees) = tree.children.split_first_mut()?;
        let anchor_overlay = self.anchor.as_widget_mut().overlay(
            anchor_tree,
            layout,
            renderer,
            viewport,
            translation,
        );
        let Some(card) = self.card.as_mut() else {
            return anchor_overlay;
        };
        let Some(card_tree) = card_trees.first_mut() else {
            return anchor_overlay;
        };
        let mut anchor = layout.bounds();
        anchor.x += translation.x;
        anchor.y += translation.y;
        let card_overlay = iced::advanced::overlay::Element::new(Box::new(CardOverlay {
            anchor,
            viewport: *viewport,
            card,
            tree: card_tree,
            dismiss: self.dismiss.clone(),
            under: self.under,
        }));
        let mut layers = Vec::new();
        if let Some(layer) = anchor_overlay {
            layers.push(layer);
        }
        layers.push(card_overlay);
        Some(iced::advanced::overlay::Group::with_children(layers).overlay())
    }
}

impl<'a> From<Anchored<'a>> for Element<'a, Message> {
    fn from(anchored: Anchored<'a>) -> Self {
        Element::new(anchored)
    }
}

struct CardOverlay<'a, 'b> {
    anchor: iced::Rectangle,
    viewport: iced::Rectangle,
    card: &'b mut Element<'a, Message>,
    tree: &'b mut iced::advanced::widget::Tree,
    dismiss: Message,
    under: bool,
}

impl iced::advanced::Overlay<Message, Theme, iced::Renderer> for CardOverlay<'_, '_> {
    fn layout(
        &mut self,
        renderer: &iced::Renderer,
        bounds: iced::Size,
    ) -> iced::advanced::layout::Node {
        let node = self.card.as_widget_mut().layout(
            self.tree,
            renderer,
            // A margin of eight pixels each side, so a wide card never touches the window.
            &iced::advanced::layout::Limits::new(
                iced::Size::ZERO,
                iced::Size::new(
                    (bounds.width - 16.0).max(0.0),
                    (bounds.height - 16.0).max(0.0),
                ),
            ),
        );
        let size = node.size();
        let mut x = if self.under {
            self.anchor.x
        } else {
            self.anchor.x + self.anchor.width - size.width
        };
        let mut y = self.anchor.y + self.anchor.height + 4.0;
        if x < 8.0 {
            x = 8.0;
        }
        let right = bounds.width - 8.0;
        if x + size.width > right {
            x = (right - size.width).max(8.0);
        }
        let bottom = bounds.height - 8.0;
        if y + size.height > bottom {
            let above = self.anchor.y - size.height - 4.0;
            y = if above >= 8.0 { above } else { 8.0 };
        }
        node.move_to(iced::Point::new(x, y))
    }

    fn update(
        &mut self,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
    ) {
        let press = matches!(
            event,
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_))
        );
        let on_card = cursor.is_over(layout.bounds());
        let on_anchor = cursor.is_over(self.anchor);
        if press && !on_card && !on_anchor && !self.under {
            shell.publish(self.dismiss.clone());
            shell.capture_event();
            return;
        }
        self.card.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &self.viewport,
        );
        if press && on_card {
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
    ) {
        self.card.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &self.viewport,
        );
    }

    fn mouse_interaction(
        &self,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        renderer: &iced::Renderer,
    ) -> iced::advanced::mouse::Interaction {
        let interaction = self.card.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &self.viewport,
            renderer,
        );
        if cursor.is_over(layout.bounds())
            && interaction == iced::advanced::mouse::Interaction::None
        {
            iced::advanced::mouse::Interaction::Idle
        } else {
            interaction
        }
    }
}

struct Breeze {
    phase: f32,
    bg: Color,
    ink: Color,
    second: Color,
    word: Color,
}

impl canvas::Program<Message> for Breeze {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), self.bg);
        stroke_current(&mut frame, self.phase, 0.50, self.ink, 1.0);
        stroke_current(&mut frame, self.phase + 0.8, 0.58, self.second, 0.85);
        paint_word(&mut frame, self.phase, self.word);
        vec![frame.into_geometry()]
    }
}

fn paint_word(frame: &mut canvas::Frame, phase: f32, color: Color) {
    let size = (frame.width() * 0.072).clamp(42.0, 84.0);
    let advance = size * 0.58;
    let count = 8.0;
    let total = advance * count;
    let mut x = (frame.width() - total) / 2.0 + advance / 2.0;
    let y = frame.height() * 0.34;
    let mut start = 0.0;
    for letter in "Aerodash".chars() {
        let t = ((phase - start) / 0.35).clamp(0.0, 1.0);
        let alpha = t * t * (3.0 - 2.0 * t);
        if alpha > 0.01 {
            frame.fill_text(canvas::Text {
                content: letter.to_string(),
                position: iced::Point::new(x, y),
                color: Color { a: alpha, ..color },
                size: iced::Pixels(size),
                font: serif(),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        start += 0.28;
        x += advance;
    }
}

fn stroke_current(
    frame: &mut canvas::Frame,
    phase: f32,
    y_frac: f32,
    color: Color,
    width_mul: f32,
) {
    let width = frame.width();
    let height = frame.height();
    let span = width * 3.5;
    let amp = 7.0 + 20.0 * (phase * 0.85).sin().abs();
    let drift = phase * width * 0.7;
    let freq = std::f32::consts::TAU / (width * 1.25);
    let base_y = height * y_frac + (phase * 1.15).sin() * height * 0.035;
    let mut x = -span;
    let end = width + span * 0.35;
    let step = (width / 90.0).max(1.0);
    let mut first = true;
    let path = canvas::Path::new(|builder| {
        while x <= end {
            let along = x - drift;
            let y = base_y
                + (along * freq).sin() * amp
                + (along * freq * 0.43 + 0.6).sin() * amp * 0.32;
            let point = iced::Point::new(x, y);
            if first {
                builder.move_to(point);
                first = false;
            } else {
                builder.line_to(point);
            }
            x += step;
        }
    });
    let thickness = (1.15 + 0.7 * (phase * 1.6 + y_frac).sin().abs()) * width_mul;
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(Color { a: 0.82, ..color })
            .with_width(thickness)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round),
    );
}

#[cfg(test)]
mod history_tests {
    use std::time::{Duration, Instant};

    use iced::widget::text_editor;

    use super::{Burst, EditSnap, NoteHistory, chat_preview, edit_burst};

    fn snap(body: &str) -> EditSnap {
        EditSnap {
            title: String::new(),
            body: body.to_owned(),
            cursor: text_editor::Cursor {
                position: text_editor::Position { line: 0, column: 0 },
                selection: None,
            },
        }
    }

    #[test]
    fn typing_gathers_into_one_step() {
        let mut history = NoteHistory::new();
        let start = Instant::now();
        let empty = snap("");
        history.begin("", "", empty.cursor, Burst::Type, start);
        history.begin(
            "",
            "a",
            snap("a").cursor,
            Burst::Type,
            start + Duration::from_millis(120),
        );
        let back = history.undo(snap("ab")).expect("step");
        assert_eq!(back.body, "");
        let forward = history.redo(back).expect("forward");
        assert_eq!(forward.body, "ab");
    }

    #[test]
    fn a_pause_starts_another_step() {
        let mut history = NoteHistory::new();
        let start = Instant::now();
        history.begin("", "", snap("").cursor, Burst::Type, start);
        history.begin(
            "",
            "a",
            snap("a").cursor,
            Burst::Type,
            start + Duration::from_millis(900),
        );
        let back = history.undo(snap("ab")).expect("step");
        assert_eq!(back.body, "a");
        let earlier = history.undo(back).expect("earlier");
        assert_eq!(earlier.body, "");
    }

    #[test]
    fn a_format_does_not_merge_with_typing() {
        let mut history = NoteHistory::new();
        let start = Instant::now();
        history.begin("", "", snap("").cursor, Burst::Type, start);
        history.begin(
            "",
            "hi",
            snap("hi").cursor,
            Burst::Break,
            start + Duration::from_millis(40),
        );
        let back = history.undo(snap("**hi**")).expect("step");
        assert_eq!(back.body, "hi");
    }

    #[test]
    fn a_failed_edit_puts_the_step_back() {
        let mut history = NoteHistory::new();
        let gate = history.begin("", "a", snap("a").cursor, Burst::Erase, Instant::now());
        history.abort(gate);
        assert!(history.undo(snap("a")).is_none());
    }

    #[test]
    fn redo_is_dropped_when_typing_starts_again() {
        let mut history = NoteHistory::new();
        let start = Instant::now();
        history.begin("", "", snap("").cursor, Burst::Type, start);
        let back = history.undo(snap("a")).expect("step");
        assert_eq!(back.body, "");
        history.begin(
            "",
            "",
            snap("").cursor,
            Burst::Type,
            start + Duration::from_millis(40),
        );
        assert!(history.redo(snap("b")).is_none());
    }

    #[test]
    fn the_stack_keeps_eighty_steps() {
        let mut history = NoteHistory::new();
        let start = Instant::now();
        for index in 0..90 {
            let body = "x".repeat(index);
            let cursor = snap(&body).cursor;
            let at = start + Duration::from_millis(u64::try_from(index).unwrap_or(0));
            history.begin("", &body, cursor, Burst::Break, at);
        }
        assert_eq!(history.undo.len(), 80);
    }

    #[test]
    fn a_chat_preview_is_one_short_line() {
        assert_eq!(chat_preview("\nhello\nthere"), "hello");
        let long = "a".repeat(80);
        let preview = chat_preview(&long);
        assert!(preview.ends_with("..."));
        assert_eq!(preview.chars().count(), 75);
    }

    #[test]
    fn paste_is_its_own_step() {
        let pasted = text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(
            "x".to_owned(),
        )));
        assert_eq!(edit_burst(&pasted), Some(Burst::Break));
        let typed = text_editor::Action::Edit(text_editor::Edit::Insert('a'));
        assert_eq!(edit_burst(&typed), Some(Burst::Type));
    }
}

#[cfg(test)]
mod scrollbar_tests {
    use iced::widget::scrollable::Status;

    use super::{SCROLL_WAKE, scroll_hot, scroll_seen, scrolled_recently, thumb_alpha};

    fn resting() -> Status {
        Status::Active {
            is_horizontal_scrollbar_disabled: false,
            is_vertical_scrollbar_disabled: false,
        }
    }

    fn over_pane() -> Status {
        Status::Hovered {
            is_horizontal_scrollbar_hovered: false,
            is_vertical_scrollbar_hovered: false,
            is_horizontal_scrollbar_disabled: false,
            is_vertical_scrollbar_disabled: false,
        }
    }

    fn over_bar() -> Status {
        Status::Hovered {
            is_horizontal_scrollbar_hovered: false,
            is_vertical_scrollbar_hovered: true,
            is_horizontal_scrollbar_disabled: false,
            is_vertical_scrollbar_disabled: false,
        }
    }

    fn dragging() -> Status {
        Status::Dragged {
            is_horizontal_scrollbar_dragged: false,
            is_vertical_scrollbar_dragged: true,
            is_horizontal_scrollbar_disabled: false,
            is_vertical_scrollbar_disabled: false,
        }
    }

    #[test]
    fn a_scrollbar_is_not_drawn_at_rest() {
        assert!(thumb_alpha(resting(), false) < f32::EPSILON);
        // Hovering a pane is not scrolling it.
        assert!(thumb_alpha(over_pane(), false) < f32::EPSILON);
        // A pane the pointer is not over stays bare even right after another one scrolled.
        assert!(thumb_alpha(resting(), true) < f32::EPSILON);
    }

    #[test]
    fn a_scrollbar_shows_for_a_moment_after_the_pane_under_the_pointer_scrolls() {
        let shown = thumb_alpha(over_pane(), true);
        assert!(
            shown > 0.0 && shown < 0.62,
            "faint, not the full thumb: {shown}"
        );
    }

    #[test]
    fn the_bar_can_still_be_found_and_dragged() {
        assert!(scroll_hot(over_bar()) && scroll_hot(dragging()));
        assert!(!scroll_hot(over_pane()) && !scroll_hot(resting()));
        assert!(thumb_alpha(over_bar(), false) > thumb_alpha(over_pane(), true));
        assert!(thumb_alpha(dragging(), false) > 0.5);
    }

    #[test]
    fn a_burst_of_wheel_ticks_sends_one_message() {
        // Scrolling must not go through `update`, which rebuilds the whole view. A tick only
        // records the time. The first tick of a burst asks for the wake that hides the bar.
        SCROLL_WAKE.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(scroll_seen().is_some(), "the first tick starts the wake");
        for _ in 0..500 {
            assert!(scroll_seen().is_none(), "a later tick sent a message");
        }
        assert!(scrolled_recently());
        // Once the wake has run, the next burst starts a new one.
        SCROLL_WAKE.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(scroll_seen().is_some());
    }
}

/// What a test needs from the app's background writes. They are recorded so a test can do them
/// itself, the way the worker thread would, and hand the result back.
#[cfg(test)]
mod tests_support {
    use std::cell::RefCell;

    type Write = (Option<String>, String, String);

    thread_local! {
        static WRITES: RefCell<Vec<Write>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn record_write(id: Option<&str>, title: &str, body: &str) {
        WRITES.with(|writes| {
            writes
                .borrow_mut()
                .push((id.map(str::to_owned), title.to_owned(), body.to_owned()));
        });
    }

    pub(super) fn take_writes() -> Vec<Write> {
        WRITES.with(|writes| std::mem::take(&mut *writes.borrow_mut()))
    }

    /// The published notebook and the personal dictionary are each one per process, so the
    /// tests that touch them take turns.
    pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TURN.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Tests that drive a real `App` on a real folder, through the same `update` the window uses.
#[cfg(test)]
mod headless;

#[cfg(test)]
mod app_tests {
    use super::tests_support::one_at_a_time;
    use super::{App, Message, Notebook, tests_support, write_snapshot};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    pub(super) fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aerodash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    pub(super) fn open_app(dir: &Path) -> App {
        Notebook::create(dir).expect("create");
        let (mut app, _) = App::at(dir.to_path_buf());
        app.loaded = true;
        // The splash is over, so the window takes keys.
        app.boot_at = Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now);
        app.adopt_open_book(Notebook::open(dir).expect("open"));
        let _ = tests_support::take_writes();
        app
    }

    /// Do the writes the app asked for, as its worker thread would, and hand each result back.
    fn settle(app: &mut App) {
        for (id, title, body) in tests_support::take_writes() {
            let result =
                write_snapshot(&app.dir, id.as_deref(), &title, &body).map(|(_id, notes)| notes);
            let _ = app.update(Message::Applied(result));
        }
    }

    fn listed(app: &App) -> Vec<String> {
        app.tasks.iter().map(|task| task.text.clone()).collect()
    }

    #[test]
    fn the_tasks_tab_updates_when_a_task_is_added_removed_or_checked() {
        let _turn = one_at_a_time();
        let dir = folder("tasks");
        let mut app = open_app(&dir);
        let _ = app.update(Message::ShowTasks);
        assert!(listed(&app).is_empty());

        // The first task creates the Tasks note.
        let _ = app.update(Message::TaskDraft("buy milk".to_owned()));
        let _ = app.update(Message::AddTask);
        settle(&mut app);
        assert_eq!(listed(&app), ["buy milk"], "the first task did not show");

        // The second goes into the note that is there now.
        let _ = app.update(Message::TaskDraft("call the clinic".to_owned()));
        let _ = app.update(Message::AddTask);
        assert!(
            app.task_draft.is_empty(),
            "the field is empty for the next task"
        );
        settle(&mut app);
        let _ = app.update(Message::TaskDraft("third".to_owned()));
        let _ = app.update(Message::AddTask);
        assert!(
            app.task_draft.is_empty(),
            "and again, with a message already up"
        );
        settle(&mut app);
        let _ = app.update(Message::TaskDraft("fourth".to_owned()));
        let _ = app.update(Message::AddTask);
        assert!(app.task_draft.is_empty(), "every time");
        settle(&mut app);
        // Take the two extra tasks out so the checks below are as they were.
        let extra: Vec<(String, usize)> = app
            .tasks
            .iter()
            .filter(|task| task.text == "third" || task.text == "fourth")
            .map(|task| (task.note_id.clone(), task.line))
            .collect();
        assert_eq!(extra.len(), 2);
        for (id, line) in extra.into_iter().rev() {
            let _ = app.update(Message::RemoveTask { id, line });
            settle(&mut app);
        }
        assert_eq!(listed(&app), ["buy milk", "call the clinic"]);

        // Checking one moves it to done, without leaving the tab.
        let milk = app
            .tasks
            .iter()
            .find(|task| task.text == "buy milk")
            .expect("task");
        let (id, line) = (milk.note_id.clone(), milk.line);
        let _ = app.update(Message::SetTask {
            id: id.clone(),
            line,
            done: true,
        });
        settle(&mut app);
        let milk = app
            .tasks
            .iter()
            .find(|task| task.text == "buy milk")
            .expect("task");
        assert!(milk.done, "the check did not show");

        // Removing one takes it off the list.
        let _ = app.update(Message::RemoveTask { id, line });
        settle(&mut app);
        assert_eq!(
            listed(&app),
            ["call the clinic"],
            "the removal did not show"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enter_checks_the_task_the_arrows_are_on() {
        let _turn = one_at_a_time();
        let dir = folder("task-enter");
        let mut app = open_app(&dir);
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::ShowTaskView(super::TaskView::Open));
        let _ = app.update(Message::TaskDraft("buy milk".to_owned()));
        let _ = app.update(Message::AddTask);
        settle(&mut app);
        let _ = app.update(Message::PickTask { down: true });
        let _ = app.update(Message::TogglePicked);
        settle(&mut app);
        let milk = app
            .tasks
            .iter()
            .find(|task| task.text == "buy milk")
            .expect("task");
        assert!(milk.done, "enter did not check it");
        let _ = app.update(Message::TogglePicked);
        settle(&mut app);
        let milk = app
            .tasks
            .iter()
            .find(|task| task.text == "buy milk")
            .expect("task");
        assert!(!milk.done, "enter again did not clear it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_bottom_of_a_chat_is_an_offset_of_zero() {
        assert!(super::chat_is_at_end(800.0, 400.0, 0.0));
        assert!(super::chat_is_at_end(800.0, 400.0, 12.0));
        assert!(!super::chat_is_at_end(800.0, 400.0, 80.0));
        assert!(
            super::chat_is_at_end(200.0, 400.0, 400.0),
            "a short log is already at the end"
        );
    }

    #[test]
    fn a_conversation_name_is_text_and_the_pencil_opens_its_panel() {
        let _turn = one_at_a_time();
        let dir = folder("alias");
        let mut app = open_app(&dir);
        app.chats = vec![ambient_cli::ConversationSummary {
            id: "abc".to_owned(),
            label: "Key 12ab".to_owned(),
            other: String::new(),
            members: 2,
            started: false,
            others: Vec::new(),
        }];
        app.chat_id = Some("abc".to_owned());
        assert!(app.alias_editing.is_none(), "the name starts as plain text");

        let _ = app.update(Message::EditAlias);
        assert_eq!(app.alias_editing.as_deref(), Some("abc"));
        let _ = app.update(Message::AliasDraft("abc".to_owned(), "Sam".to_owned()));
        let chat = app.chats[0].clone();
        assert_eq!(app.chat_name(&chat), "Sam", "typing names them at once");

        // Enter, or Done, puts the plain name back.
        let _ = app.update(Message::FinishAlias);
        assert!(app.alias_editing.is_none());
        assert_eq!(app.chat_name(&chat), "Sam");

        // The pencil opens the right panel on the name, and does not close it by pressing again.
        app.show_context = false;
        let _ = app.update(Message::EditAlias);
        assert!(app.alias_editing.is_some() && app.show_context);
        let _ = app.update(Message::EditAlias);
        assert!(app.alias_editing.is_some() && app.show_context);

        // Leaving and coming back does not leave the field open.
        let _ = app.update(Message::EditAlias);
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::ShowChat);
        assert!(app.alias_editing.is_none());

        // Clearing the name falls back to the label the conversation came with.
        let _ = app.update(Message::AliasDraft("abc".to_owned(), String::new()));
        assert_eq!(app.chat_name(&chat), "Key 12ab");
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(super) fn wide(app: &mut App) {
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 720.0)));
    }

    #[test]
    fn focus_hides_the_panels_and_sends_the_bar_away() {
        let _turn = one_at_a_time();
        let dir = folder("focus");
        let mut app = open_app(&dir);
        wide(&mut app);
        assert!(!app.focused(), "focus starts off");
        assert!(app.slide_bar.open);

        let _ = app.update(Message::ToggleFocus);
        assert!(app.focused());
        assert!(!app.slide_bar.open, "the bar slides away");
        assert!(app.slide_bar.moving(), "and it moves, not jumps");

        // The Aa button brings it back, and sends it away again.
        let _ = app.update(Message::FocusBar);
        assert!(app.slide_bar.open);
        let _ = app.update(Message::FocusBar);
        assert!(!app.slide_bar.open);

        let _ = app.update(Message::ToggleSpotlight);
        assert!(app.spotlight, "the light is on");
        let _ = app.update(Message::ToggleSpotlight);
        assert!(!app.spotlight, "the light is off");
        let _ = app.update(Message::ToggleSpotlight);

        // Leaving puts everything back at once, so nothing is left hidden.
        let _ = app.update(Message::ToggleFocus);
        assert!(!app.focused());
        assert!(!app.spotlight, "leaving focus turns the light off");
        assert!(app.slide_bar.open);
        assert!((app.slide_bar.shown() - 1.0).abs() < f32::EPSILON);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn focus_only_applies_to_writing_a_note_in_the_wide_layout() {
        let _turn = one_at_a_time();
        let dir = folder("focus-where");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ToggleFocus);
        assert!(app.focused());
        // Another screen is not changed by it.
        let _ = app.update(Message::ShowTasks);
        assert!(!app.focused());
        let _ = app.update(Message::ShowNotes);
        assert!(app.focused(), "it is still on when the notes are back");
        // A narrow window has its own layout.
        let _ = app.update(Message::Resized(iced::Size::new(600.0, 700.0)));
        assert!(!app.focused());
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 720.0)));
        assert!(app.focused());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_window_draws_in_every_state_of_focus() {
        let _turn = one_at_a_time();
        let dir = folder("focus-draw");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        // Normal, going into focus (mid-slide), in focus with each thing pulled in, and out again.
        drop(app.view());
        let _ = app.update(Message::ToggleFocus);
        drop(app.view());
        let _ = app.update(Message::FocusBar);
        drop(app.view());
        let _ = app.update(Message::ToggleSpotlight);
        drop(app.view());
        let _ = app.update(Message::FocusBar);
        drop(app.view());
        // With the delete question open, which is drawn in the corner where the buttons were.
        let _ = app.update(Message::AskDelete);
        drop(app.view());
        let _ = app.update(Message::CancelDelete);
        let _ = app.update(Message::ToggleFocus);
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tasks_note_is_not_in_the_notes_list_and_opens_over_the_tasks_tab() {
        let _turn = one_at_a_time();
        let dir = folder("tasks-note-hidden");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::TaskDraft("buy milk".to_owned()));
        let _ = app.update(Message::AddTask);
        settle(&mut app);
        assert!(app.catalog.iter().any(|note| note.title == "Tasks"));
        assert!(
            app.notes.iter().all(|note| note.title != "Tasks"),
            "the notes list does not show it"
        );
        let _ = app.update(Message::ToggleTasksNote);
        assert!(
            app.tasks_note_text()
                .is_some_and(|text| text.contains("buy milk"))
        );
        drop(app.view());
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::ShowTasks);
        assert!(!app.tasks_note_open, "it is shut on the way back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_habits_note_is_not_in_the_notes_list_and_opens_over_the_habits_view() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habits-note-hidden");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        let _ = app.update(Message::HabitDraft("stretch every weekday".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        assert!(app.catalog.iter().any(|note| note.title == "Habits"));
        // It is in no list of notes, no group, no graph, and not in the palette.
        let _ = app.update(Message::ShowNotes);
        assert!(
            app.notes.iter().all(|note| note.title != "Habits"),
            "the notes list"
        );
        let graph = super::build_graph(&app.catalog, &[], 1.5);
        assert!(
            graph.nodes.iter().all(|node| node.title != "Habits"),
            "the graph"
        );
        app.palette = Some("habits".to_owned());
        assert!(
            app.palette_rows().iter().all(|row| row.hint != "Open"),
            "the palette offers no note called Habits"
        );
        app.palette = None;
        // It opens over the Habits view, and shows the line.
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::ToggleHabitsNote);
        assert!(app.habits_note_open);
        assert!(
            app.habits_note_text()
                .is_some_and(|text| text.contains("stretch habit:weekdays")),
        );
        drop(app.view());
        // Edit in the note closes the card and opens the note in the editor.
        let id = app.habits_note_id().expect("note");
        let _ = app.update(Message::Chain(vec![
            Message::ToggleHabitsNote,
            Message::OpenAt {
                id: id.clone(),
                line: 0,
            },
        ]));
        assert!(!app.habits_note_open);
        assert_eq!(app.selected.as_deref(), Some(id.as_str()));
        // It is shut on the way back to the tab.
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::ToggleHabitsNote);
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::ShowTasks);
        assert!(!app.habits_note_open);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_selection_goes_to_a_chat_with_where_it_is_from() {
        assert_eq!(
            super::selection_message("Plan", (3, 3), "", "one idea"),
            "> one idea\n\n— Plan, line 3"
        );
        assert_eq!(
            super::selection_message("", (2, 4), "Laptop", "a\nb\n"),
            "> a\n> b\n\n— Untitled, lines 2–4, written on Laptop"
        );
    }

    #[test]
    fn tags_used_before_are_offered_and_narrow_as_you_type() {
        let _turn = one_at_a_time();
        let dir = folder("tag-suggest");
        let mut app = open_app(&dir);
        let note = |id: &str, tags: &[&str]| super::NoteSummary {
            id: id.to_owned(),
            title: id.to_owned(),
            writer: String::new(),
            conflict: false,
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            version: String::new(),
            modified: None,
            ..Default::default()
        };
        app.catalog = vec![
            note("a", &["project", "reading"]),
            note("b", &["project", "recipes"]),
            note("c", &["Research"]),
        ];
        assert!(
            app.tag_suggestions().is_empty(),
            "nothing typed, nothing offered"
        );
        let _ = app.update(Message::TagDraft("r".to_owned()));
        assert_eq!(
            app.tag_suggestions(),
            ["reading", "recipes", "Research", "project"],
            "those that start with it first, then those that only contain it"
        );
        let _ = app.update(Message::TagDraft("re".to_owned()));
        assert_eq!(app.tag_suggestions(), ["reading", "recipes", "Research"]);
        let _ = app.update(Message::TagDraft("rec".to_owned()));
        assert_eq!(app.tag_suggestions(), ["recipes"]);
        drop(app.view());
        let _ = app.update(Message::PickSuggestion("recipes".to_owned()));
        assert_eq!(app.tags, ["recipes"]);
        assert!(app.tag_draft.is_empty());
        let _ = app.update(Message::TagDraft("rec".to_owned()));
        assert!(
            app.tag_suggestions().is_empty(),
            "one already on the note is not offered"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wheel_notch_is_a_page_step_not_a_fixed_sixty() {
        assert!(
            (super::wheel_step(100.0) - 60.0).abs() < f32::EPSILON,
            "a small window keeps 60"
        );
        let tall = super::wheel_step(720.0);
        assert!((79.0..81.0).contains(&tall), "{tall}");
        assert!(
            (super::wheel_step(100_000.0) - 150.0).abs() < f32::EPSILON,
            "and a huge one is capped"
        );
    }

    #[test]
    fn the_side_panels_ease_out_and_back_with_focus() {
        let _turn = one_at_a_time();
        let dir = folder("panel-slide");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        assert!((app.panel_shown() - 1.0).abs() < f32::EPSILON);
        let _ = app.update(Message::ToggleFocus);
        assert!(app.slide_panels.moving(), "they move, not jump");
        assert!(app.panel_shown() > 0.5, "they have only just started to go");
        drop(app.view());
        app.slide_panels.jump(false);
        assert!(
            app.panel_shown() < f32::EPSILON,
            "and in the end they are away"
        );
        drop(app.view());
        let _ = app.update(Message::ToggleFocus);
        assert!(app.slide_panels.moving(), "they come back by sliding");
        app.slide_panels.jump(true);
        assert!((app.panel_shown() - 1.0).abs() < f32::EPSILON);
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(super) fn summary(id: &str, tags: &[&str]) -> super::NoteSummary {
        super::NoteSummary {
            id: id.to_owned(),
            title: id.to_owned(),
            writer: String::new(),
            conflict: false,
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            version: String::new(),
            modified: None,
            ..Default::default()
        }
    }

    #[test]
    fn a_group_is_a_tag_and_a_slash_makes_a_group_inside_a_group() {
        use super::ListLine::Group;
        let note = |index, depth, group: &str| super::ListLine::Note {
            index,
            depth,
            group: group.to_owned(),
        };
        let notes = [
            summary("ch1", &["Novel/Part 1"]),
            summary("ch2", &["novel / part 1", "Research"]),
            summary("map", &["Novel"]),
            summary("loose", &[]),
        ];
        let open = std::collections::BTreeSet::new();
        let lines = super::group_outline(&notes, &open, &std::collections::BTreeMap::new());
        let group = |path: &str, name: &str, depth, count| Group {
            path: path.to_owned(),
            name: name.to_owned(),
            depth,
            count,
            open: true,
        };
        assert_eq!(
            lines,
            [
                group("novel", "Novel", 0, 3),
                group("novel/part 1", "Part 1", 1, 2),
                note(0, 2, "novel/part 1"),
                note(1, 2, "novel/part 1"),
                note(2, 1, "novel"),
                group("research", "Research", 0, 1),
                note(1, 1, "research"),
                note(3, 0, ""),
            ],
            "case and spacing do not make a second group, a note in two groups shows in both, \
             and an untagged note comes after the groups"
        );
        // Folding a group hides what is in it, not the groups beside it.
        let mut folded = std::collections::BTreeSet::new();
        folded.insert("novel".to_owned());
        let shut = super::group_outline(&notes, &folded, &std::collections::BTreeMap::new());
        assert_eq!(shut.len(), 4, "{shut:?}");
        assert!(matches!(
            shut.first(),
            Some(Group {
                open: false,
                count: 3,
                ..
            })
        ));
    }

    #[test]
    fn a_tag_is_in_a_group_when_it_is_that_tag_or_inside_it() {
        let tags = ["Novel/Part 1".to_owned()];
        assert!(super::in_group(&tags, "novel"));
        assert!(super::in_group(&tags, "Novel / Part 1"));
        assert!(
            !super::in_group(&tags, "Nov"),
            "a prefix of a name is not a group"
        );
        assert!(!super::in_group(&tags, "Novel/Part 2"));
    }

    #[test]
    fn a_group_path_is_tidied_when_it_is_added() {
        assert_eq!(
            super::clean_tag(" #Novel / Part 1 ").as_deref(),
            Some("Novel/Part 1")
        );
        assert_eq!(super::clean_tag("/ / "), None);
        assert_eq!(super::clean_tag("a|b"), None);
    }

    #[test]
    fn a_note_can_link_to_a_group_at_any_depth_and_the_graph_and_panel_show_it() {
        use super::lane::{NoteFile, OpenSnap, compute};
        let _turn = one_at_a_time();
        let file = |id: &str, body: &str| NoteFile {
            id: id.to_owned(),
            title: id.to_owned(),
            body: body.to_owned(),
        };
        let files = [
            file(
                "story",
                "about [[#Legendarium/Stories/Epic 1]] and [[#nowhere]]\n%%ambient-tags: short-stories%%",
            ),
            file(
                "chapter",
                "a chapter\n%%ambient-tags: legendarium/stories/epic 1/book 1%%",
            ),
        ];
        let open = OpenSnap {
            selected: Some("story".to_owned()),
            title: "story".to_owned(),
            stored: files[0].body.clone(),
            unsaved: Vec::new(),
        };
        let done = compute(&files, &open);
        assert_eq!(
            done.group_edges,
            [
                ("story".to_owned(), "legendarium/stories/epic 1".to_owned()),
                ("story".to_owned(), "nowhere".to_owned())
            ],
            "by key, whatever the case"
        );
        assert!(done.edges.is_empty(), "a group is not a note");
        assert_eq!(done.group_links_to.len(), 2);
        // Every group a note is in, and every group that holds it, can be linked to.
        for key in [
            "#legendarium",
            "#legendarium/stories",
            "#legendarium/stories/epic 1",
            "#legendarium/stories/epic 1/book 1",
            "#short-stories",
        ] {
            assert!(done.known.contains(key), "{key}");
        }
        assert!(!done.known.contains("#nowhere"));
        assert_eq!(
            done.group_backlinks
                .iter()
                .find(|(key, _)| key == "legendarium/stories/epic 1")
                .map(|(_, from)| from.clone()),
            Some(vec![("story".to_owned(), "story".to_owned())])
        );
        // The graph: a line from the story's dot to the circle of the group it links to, which is
        // not the group the story is in, and a link to a group that is not there is left out.
        let catalog = vec![
            summary("story", &["short-stories"]),
            summary("chapter", &["Legendarium/Stories/Epic 1/Book 1"]),
        ];
        let graph = super::build_graph_linked(
            &catalog,
            &[],
            &super::GroupLinks {
                to_group: &done.group_edges,
                ..super::GroupLinks::default()
            },
            1.5,
        );
        assert_eq!(graph.group_edges.len(), 1);
        let (dot, circle) = graph.group_edges[0];
        assert_eq!(graph.nodes[dot].id, "story");
        assert_eq!(graph.groups[circle].name, "Epic 1");
        assert_eq!(graph.groups[circle].depth, 2);
    }

    #[test]
    fn the_link_field_at_the_top_links_to_notes_and_groups_and_keeps_a_web_address() {
        use super::lane::{NoteFile, OpenSnap, compute};
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("link-field");
        let id_b = "bb".repeat(32);
        app.catalog = vec![
            summary("a", &["Legendarium/Stories"]),
            summary(&id_b, &["short-stories"]),
        ];
        app.catalog[1].title = "The Lantern".to_owned();
        let _ = app.update(Message::ShowNotes);
        // Typing offers matching notes and groups.
        let _ = app.update(Message::LinkDraft("lan".to_owned()));
        assert_eq!(
            app.link_options(),
            [(id_b.clone(), "The Lantern".to_owned())]
        );
        let _ = app.update(Message::LinkDraft("stor".to_owned()));
        let labels: Vec<String> = app.link_options().into_iter().map(|(_, l)| l).collect();
        assert_eq!(labels, ["# Legendarium/Stories", "# short-stories"]);
        drop(app.view());
        // Enter on an exact name links to it, a group by its path.
        let _ = app.update(Message::LinkDraft("legendarium/stories".to_owned()));
        let _ = app.update(Message::SetLink);
        assert_eq!(app.refs, ["#Legendarium/Stories"]);
        assert!(app.link_draft.is_empty());
        // A pick from the list links to it, once.
        let _ = app.update(Message::AddRef(id_b.clone()));
        let _ = app.update(Message::AddRef(id_b.clone()));
        assert_eq!(app.refs, ["#Legendarium/Stories", id_b.as_str()]);
        assert!(
            app.stored_body()
                .contains("%%ambient-refs: #Legendarium/Stories, ")
        );
        // Words that fit nothing are not kept, and an address is the one web link.
        let _ = app.update(Message::LinkDraft("nothing like it".to_owned()));
        let _ = app.update(Message::SetLink);
        assert_eq!(app.refs.len(), 2);
        assert!(app.link.is_empty());
        let _ = app.update(Message::LinkDraft("example.org/a".to_owned()));
        let _ = app.update(Message::SetLink);
        assert_eq!(app.link, "https://example.org/a");
        assert_eq!(app.refs.len(), 2);
        drop(app.view());
        // What it links to is a link like any other: in the panel, the graph, and the backlinks.
        let body = app.stored_body();
        let files = [
            NoteFile {
                id: "me".to_owned(),
                title: "Me".to_owned(),
                body,
            },
            NoteFile {
                id: id_b.clone(),
                title: "The Lantern".to_owned(),
                body: "words".to_owned(),
            },
        ];
        let open = OpenSnap {
            selected: Some("me".to_owned()),
            title: "Me".to_owned(),
            stored: files[0].body.clone(),
            unsaved: Vec::new(),
        };
        let done = compute(&files, &open);
        assert_eq!(done.links_to, [(id_b.clone(), "The Lantern".to_owned())]);
        assert_eq!(
            done.group_edges,
            [("me".to_owned(), "legendarium/stories".to_owned())]
        );
        let back = OpenSnap {
            selected: Some(id_b.clone()),
            title: "The Lantern".to_owned(),
            stored: "words".to_owned(),
            unsaved: Vec::new(),
        };
        assert_eq!(
            compute(&files, &back).backlinks,
            [("me".to_owned(), "Me".to_owned())]
        );
        // Removing one is a change to save.
        let _ = app.update(Message::RemoveRef(id_b));
        assert_eq!(app.refs, ["#Legendarium/Stories"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_chat_message_can_become_a_task_or_a_quotation_in_the_open_note() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("message-actions");
        // A task, in the words as they were, with no day read out of them.
        let _ = app.update(Message::TaskFromChat(
            "ship the draft tomorrow\nand a second line".to_owned(),
        ));
        settle(&mut app);
        assert_eq!(app.tasks.len(), 1);
        assert!(app.tasks[0].text.contains("ship the draft tomorrow"));
        assert!(app.tasks[0].due.is_none(), "{:?}", app.tasks[0].due);
        assert!(
            app.task_draft.is_empty(),
            "the task field was left as it was"
        );
        // Nothing to make a task of.
        let _ = app.update(Message::TaskFromChat("   \n ".to_owned()));
        settle(&mut app);
        assert_eq!(app.tasks.len(), 1);
        // A quotation at the caret of the open note, a line of its own.
        let (id, _) = write_snapshot(&dir, None, "Draft", "first line").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        app.show_note(&id);
        app.body.place_byte(10);
        let _ = app.update(Message::QuoteIntoNote("said this\nand that".to_owned()));
        assert_eq!(app.body.text(), "first line\n> said this\n> and that\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_note_panel_gathers_its_tasks_and_chats_and_the_palette_finds_across_the_tabs() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("related");
        let note = "ab".repeat(32);
        app.selected = Some(note.clone());
        app.catalog = vec![summary(&note, &["Legendarium/Stories"])];
        app.tasks = vec![
            task_row(&note, 3, false, "fix the ending"),
            task_row(&note, 4, true, "done thing"),
            task_row(
                "other",
                1,
                false,
                &format!("read it again [[{note}|Draft]]"),
            ),
            task_row("other", 2, false, "unrelated"),
        ];
        let words = |found: Vec<(String, usize, String)>| -> Vec<String> {
            found.into_iter().map(|(_, _, words)| words).collect()
        };
        assert_eq!(
            words(app.tasks_in_note()),
            ["fix the ending"],
            "open ones only"
        );
        assert_eq!(words(app.tasks_citing_note()), ["read it again"]);
        // The chats with a message that cites it, by the name this computer gives them.
        app.chats = vec![ambient_cli::ConversationSummary {
            id: "c1".to_owned(),
            label: "Maya".to_owned(),
            other: String::new(),
            members: 2,
            started: true,
            others: Vec::new(),
        }];
        app.chat_cited
            .insert(note.clone(), vec!["c1".to_owned(), "gone".to_owned()]);
        app.chat_texts.insert(
            "c1".to_owned(),
            vec!["did you see the lantern scene".to_owned()],
        );
        assert_eq!(
            app.chats_citing_note(),
            [("c1".to_owned(), "Maya".to_owned())]
        );
        drop(app.view());
        let _ = app.update(Message::ToggleProps);
        drop(app.view());
        // A group in view says how many open tasks are in it, and goes to them.
        // Only the task written in a note of the group counts, not one that cites it.
        assert_eq!(app.open_tasks_in_group("legendarium"), 1);
        assert_eq!(app.open_tasks_in_group("legendarium/stories"), 1);
        assert_eq!(app.open_tasks_in_group("elsewhere"), 0);
        // One search: a task by its words, a group by its path, a chat by what was said in it.
        app.palette = Some("ending".to_owned());
        let hints: Vec<String> = app.palette_rows().into_iter().map(|row| row.hint).collect();
        assert!(
            hints.iter().any(|hint| hint.starts_with("Task")),
            "{hints:?}"
        );
        app.palette = Some("legend".to_owned());
        let hints: Vec<String> = app.palette_rows().into_iter().map(|row| row.hint).collect();
        assert!(hints.iter().any(|hint| hint == "Group"), "{hints:?}");
        app.palette = Some("lantern".to_owned());
        let hints: Vec<String> = app.palette_rows().into_iter().map(|row| row.hint).collect();
        assert!(
            hints.iter().any(|hint| hint == "Chat · said there"),
            "{hints:?}"
        );
        app.palette = Some("maya".to_owned());
        let hints: Vec<String> = app.palette_rows().into_iter().map(|row| row.hint).collect();
        assert!(hints.iter().any(|hint| hint == "Chat"), "{hints:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_keeps_a_synopsis_and_a_status_that_the_rest_of_its_lines_leave_alone() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("synopsis");
        let (id, _) = write_snapshot(
            &dir,
            None,
            "Chapter",
            &ambient_cli::join_note_tags("words here", &["Novel".to_owned()]),
        )
        .expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        app.show_note(&id);
        let _ = app.update(Message::SynopsisChanged(
            "Maya finds the lantern.".to_owned(),
        ));
        let _ = app.update(Message::SetStatus("First draft".to_owned()));
        let sealed = app.stored_body();
        assert!(sealed.contains("%%ambient-synopsis: Maya finds the lantern.%%"));
        assert!(sealed.contains("%%ambient-status: First draft%%"));
        assert!(app.editor_dirty(), "it is a change to save");
        // Pressing the one chosen takes it away, and the tags are as they were.
        let _ = app.update(Message::SetStatus(String::new()));
        assert!(!app.stored_body().contains("ambient-status"));
        assert!(app.stored_body().contains("%%ambient-tags: Novel%%"));
        // A rename of the group leaves both in place.
        app.load_sealed(&sealed);
        app.rename = Some(("novel".to_owned(), "Book".to_owned()));
        let _ = ambient_cli::split_note_meta(&sealed);
        let (_, meta) = ambient_cli::split_note_meta(&sealed);
        assert_eq!(meta.synopsis, "Maya finds the lantern.");
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_can_be_seen_as_a_board_or_an_outline_with_its_words_and_a_target() {
        use super::group_view::{GroupView, next_status, parse_target, thousands};
        let _turn = one_at_a_time();
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(12_400), "12,400");
        assert_eq!(thousands(1_000_000), "1,000,000");
        assert_eq!(parse_target("12,400 words"), Some(12_400));
        assert_eq!(parse_target("0"), None);
        assert_eq!(parse_target("many"), None);
        assert_eq!(next_status(""), "To do");
        assert_eq!(next_status("Done"), "");
        assert_eq!(next_status("Something else"), "To do");
        let dir = folder("group-board");
        let mut app = open_app(&dir);
        wide(&mut app);
        let mut ids = Vec::new();
        for (title, words) in [
            ("Chapter 2", "two words"),
            ("Chapter 1", "one two three four"),
        ] {
            let (id, _) = write_snapshot(
                &dir,
                None,
                title,
                &ambient_cli::join_meta(
                    words,
                    &ambient_cli::NoteMeta {
                        tags: vec!["Legendarium/Stories".to_owned()],
                        synopsis: format!("About {title}."),
                        ..ambient_cli::NoteMeta::default()
                    },
                ),
            )
            .expect("note");
            ids.push(id);
        }
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        // The words are counted from the writing, not the hidden lines, and the order is by title
        // until it is set by hand.
        let one = app
            .catalog
            .iter()
            .find(|n| n.title == "Chapter 1")
            .expect("one");
        assert_eq!((one.words, one.synopsis.as_str()), (4, "About Chapter 1."));
        let _ = app.update(Message::PickTag(Some("legendarium".to_owned())));
        assert_eq!(app.group_words("legendarium"), 6);
        let titles: Vec<&str> = app
            .group_notes("legendarium")
            .iter()
            .map(|n| n.title.as_str())
            .collect();
        assert_eq!(titles, ["Chapter 1", "Chapter 2"]);
        // A view needs a group in view.
        let _ = app.update(Message::PickTag(None));
        let _ = app.update(Message::ShowGroupView(Some(GroupView::Board)));
        assert!(app.group_view.is_none());
        let _ = app.update(Message::PickTag(Some("legendarium".to_owned())));
        for view in [GroupView::Board, GroupView::Outline] {
            let _ = app.update(Message::ShowGroupView(Some(view)));
            assert_eq!(app.group_view, Some(view));
            drop(app.view());
        }
        // A target is kept on this computer, and met when the words reach it.
        let _ = app.update(Message::TargetDraft("1,000".to_owned()));
        let _ = app.update(Message::SetTarget);
        assert_eq!(app.targets.get("legendarium"), Some(&1000));
        assert_eq!(
            super::profile::load_targets(&dir).get("legendarium"),
            Some(&1000)
        );
        assert_eq!(app.target_draft, "1,000");
        drop(app.view());
        let _ = app.update(Message::TargetDraft("soon".to_owned()));
        let _ = app.update(Message::SetTarget);
        assert_eq!(
            app.targets.get("legendarium"),
            Some(&1000),
            "not a number, so not kept"
        );
        let _ = app.update(Message::TargetDraft(String::new()));
        let _ = app.update(Message::SetTarget);
        assert!(app.targets.is_empty() && super::profile::load_targets(&dir).is_empty());
        // Pressing a card's status writes the next one into that note, and opening a note leaves.
        let _ = tests_support::take_writes();
        let _ = app.update(Message::CycleStatus(ids[1].clone()));
        settle(&mut app);
        let cycled = app.catalog.iter().find(|n| n.id == ids[1]).expect("note");
        assert_eq!(cycled.status, "To do");
        assert_eq!(cycled.synopsis, "About Chapter 1.", "the synopsis is kept");
        let _ = app.update(Message::Select(ids[0].clone()));
        assert!(app.group_view.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_is_written_as_one_page_and_the_caret_steps_from_one_note_to_the_next() {
        use iced::widget::text_editor::{Action, Edit, Motion};
        let _turn = one_at_a_time();
        let dir = folder("group-edit");
        let mut app = open_app(&dir);
        wide(&mut app);
        let mut ids = Vec::new();
        for (title, words) in [
            ("One", "first words"),
            ("Two", "second words"),
            ("Three", "third"),
        ] {
            let (id, _) = write_snapshot(
                &dir,
                None,
                title,
                &ambient_cli::join_note_tags(words, &["Novel".to_owned()]),
            )
            .expect("note");
            ids.push(id);
        }
        let (outside, _) = write_snapshot(&dir, None, "Elsewhere", "somewhere else").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        // It needs a group in view.
        let _ = app.update(Message::ShowGroupEdit(true));
        assert!(!app.group_edit);
        let _ = app.update(Message::PickTag(Some("novel".to_owned())));
        let _ = app.update(Message::ShowGroupEdit(true));
        assert!(app.writing_group());
        assert_eq!(
            app.selected.as_deref(),
            Some(ids[0].as_str()),
            "it starts at the first"
        );
        assert_eq!(app.group_quiet.len(), 3);
        // The order is by title: One, Three, Two.
        let ids: Vec<String> = app.group_quiet.iter().map(|each| each.id.clone()).collect();
        drop(app.view());
        // A key in the note being written goes to it, and what was written is on the page when
        // the caret has moved on, before it is saved.
        let end = app.body.text().len();
        app.body.place_byte(end);
        let _ = app.update(Message::BodyEdited(Action::Edit(Edit::Insert('!'))));
        assert_eq!(app.body.text(), "first words!");
        // The end of the note: right goes on into the next, at its start.
        let _ = app.update(Message::BodyEdited(Action::Move(Motion::Right)));
        assert_eq!(app.selected.as_deref(), Some(ids[1].as_str()));
        assert_eq!(app.body.caret_byte(), 0);
        let first = app
            .group_quiet
            .iter()
            .find(|each| each.id == ids[0])
            .expect("first");
        assert_eq!(
            first.prose, "first words!",
            "what was written is still on the page"
        );
        drop(app.view());
        // The start of the note: left goes back to the end of the one before.
        let _ = app.update(Message::BodyEdited(Action::Move(Motion::Left)));
        assert_eq!(app.selected.as_deref(), Some(ids[0].as_str()));
        assert_eq!(app.body.caret_byte(), app.body.text().len());
        assert_eq!(app.body.text(), "first words!");
        // Not at an edge, a motion is the editor's. Past the last note there is nowhere to go.
        app.body.place_byte(3);
        let _ = app.update(Message::BodyEdited(Action::Move(Motion::Left)));
        assert_eq!(app.selected.as_deref(), Some(ids[0].as_str()));
        let _ = app.update(Message::GroupOpenNote(ids[2].clone()));
        app.body.place_byte(app.body.text().len());
        let _ = app.update(Message::BodyEdited(Action::Move(Motion::Down)));
        assert_eq!(
            app.selected.as_deref(),
            Some(ids[2].as_str()),
            "the last note"
        );
        // A note outside the group takes the page away from it.
        let _ = app.update(Message::Select(outside));
        assert!(!app.group_edit && app.group_quiet.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_can_be_read_beside_the_one_being_written_and_swapped_in() {
        let _turn = one_at_a_time();
        let dir = folder("split");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::Resized(iced::Size::new(1500.0, 900.0)));
        let (a, _) = write_snapshot(&dir, None, "Writing", "being written").expect("note");
        let (b, _) =
            write_snapshot(&dir, None, "Reference", "to look at\n\nsecond line").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        app.show_note(&a);
        let whole = app.writing_column();
        // Opening the one being written beside itself says no.
        let _ = app.update(Message::OpenBeside(a.clone()));
        assert!(app.reference.is_none());
        let _ = app.update(Message::OpenBeside(b.clone()));
        assert_eq!(app.reference.as_deref(), Some(b.as_str()));
        assert!(app.split_open());
        assert_eq!(
            app.beside.as_ref().map(|each| each.prose.as_str()),
            Some("to look at\n\nsecond line")
        );
        // The writing has a half of the page, and the page draws.
        assert!(
            app.writing_column() < whole,
            "{} against {whole}",
            app.writing_column()
        );
        drop(app.view());
        // What is written and not yet saved is what the other side shows when they swap.
        app.body.place_byte(app.body.text().len());
        let _ = app.update(Message::BodyEdited(
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert('!')),
        ));
        let _ = app.update(Message::SwapBeside);
        assert_eq!(app.selected.as_deref(), Some(b.as_str()));
        assert_eq!(app.reference.as_deref(), Some(a.as_str()));
        assert_eq!(
            app.beside.as_ref().map(|each| each.prose.as_str()),
            Some("being written!")
        );
        drop(app.view());
        // Opening the note beside in the editor by any other way takes it from beside.
        let _ = app.update(Message::Select(a.clone()));
        assert!(app.reference.is_none() && app.beside.is_none());
        // Too narrow for two, it is not offered and the page is whole.
        let _ = app.update(Message::Resized(iced::Size::new(900.0, 900.0)));
        let _ = app.update(Message::OpenBeside(b.clone()));
        assert!(app.reference.is_none());
        let _ = app.update(Message::Resized(iced::Size::new(1500.0, 900.0)));
        let _ = app.update(Message::OpenBeside(b));
        let _ = app.update(Message::CloseBeside);
        assert!(app.reference.is_none() && !app.split_open());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_export_card_offers_each_format_and_writes_the_one_chosen() {
        use super::export::Kind;
        use super::export_view::Subject;
        let _turn = one_at_a_time();
        let dir = folder("export-card");
        let mut app = open_app(&dir);
        wide(&mut app);
        for (title, words) in [("Alpha", "first words"), ("Beta", "second words")] {
            let _ = write_snapshot(
                &dir,
                None,
                title,
                &ambient_cli::join_note_tags(words, &["Book".to_owned()]),
            )
            .expect("note");
        }
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::PickTag(Some("book".to_owned())));
        // The card is a modal, and it closes the way the others do.
        let _ = app.update(Message::ExportOpen(Subject::Group));
        assert!(app.modal().is_some() && app.overlay_open());
        drop(app.view());
        let _ = app.update(Message::CloseOverlays);
        assert!(app.modal().is_none() && app.export_open.is_none());
        // Choosing a format writes it and closes the card.
        for (kind, file) in [(Kind::Epub, "Book.epub"), (Kind::Docx, "Book.docx")] {
            let _ = app.update(Message::ExportOpen(Subject::Group));
            let _ = app.update(Message::ExportRun(kind));
            assert!(app.export_open.is_none());
            let bytes = std::fs::read(dir.join("export").join(file)).expect("the file");
            assert_eq!(&bytes[..2], b"PK", "{file} is a zip");
            assert!(app.message.contains(file), "{}", app.message);
        }
        // The open note is exported as itself, a single piece with no title page.
        let (id, _) = write_snapshot(&dir, None, "Solo", "just this").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        app.show_note(&id);
        let _ = app.update(Message::ExportOpen(Subject::Note));
        let _ = app.update(Message::ExportRun(Kind::Epub));
        assert!(dir.join("export/Solo.epub").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_book_is_set_on_a_chosen_size_kept_between_exports_previewed_and_made_as_a_pdf() {
        use super::export::Kind;
        use super::export_view::{BookChange, Subject};
        let _turn = one_at_a_time();
        let dir = folder("book-card");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::Resized(iced::Size::new(1400.0, 900.0)));
        let para = "The lantern had stood in the tower for as long as anyone in the valley could remember, and nobody had ever thought to ask who lit it. ".repeat(6);
        for n in 1..=3 {
            let _ = write_snapshot(
                &dir,
                None,
                &format!("Chapter {n}"),
                &ambient_cli::join_note_tags(
                    &vec![para.clone(); 12].join("\n\n"),
                    &["Book".to_owned()],
                ),
            )
            .expect("note");
        }
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::PickTag(Some("book".to_owned())));
        // The card has a page for a book's settings, and each choice is kept on this computer.
        let _ = app.update(Message::ExportOpen(Subject::Group));
        let _ = app.update(Message::ExportBook(true));
        assert!(app.export_book);
        drop(app.view());
        let _ = app.update(Message::BookSet(BookChange::Author("A. Writer".to_owned())));
        let _ = app.update(Message::BookSet(BookChange::Trim("mass-market".to_owned())));
        let _ = app.update(Message::BookSet(BookChange::Size(11.0)));
        let _ = app.update(Message::BookSet(BookChange::Justify(false)));
        let kept = super::profile::load_book(&dir);
        assert_eq!(kept, app.book);
        assert_eq!(kept.trim, "mass-market");
        assert_eq!(kept.author, "A. Writer");
        assert!(!kept.justify && (kept.size - 11.0).abs() < 0.01);
        // Looking at it lays it out and shows the first pages, and turns by spreads.
        let _ = app.update(Message::PreviewOpen(Subject::Group));
        assert!(app.export_open.is_none());
        let mass = app
            .preview
            .as_ref()
            .map(|each| each.pages.len())
            .expect("a preview");
        assert!(mass > 10, "{mass}");
        drop(app.view());
        let _ = app.update(Message::PreviewStep(-1));
        assert_eq!(app.preview.as_ref().map(|each| each.spread), Some(0));
        let _ = app.update(Message::PreviewStep(2));
        assert_eq!(app.preview.as_ref().map(|each| each.spread), Some(2));
        let _ = app.update(Message::PreviewStep(10_000));
        let last = app
            .preview
            .as_ref()
            .map(|each| each.spread)
            .expect("preview");
        assert_eq!(
            last,
            app.preview.as_ref().map_or(0, |each| each.spreads() - 1)
        );
        assert!(
            !app.preview
                .as_ref()
                .map_or(String::new(), super::book_preview::Preview::label)
                .is_empty()
        );
        drop(app.view());
        // A bigger page has fewer of them, and the preview is set again at once.
        let _ = app.update(Message::BookSet(BookChange::Trim("trade-large".to_owned())));
        let large = app
            .preview
            .as_ref()
            .map(|each| each.pages.len())
            .expect("preview");
        assert!(large < mass, "{large} against {mass}");
        // Making the PDF writes it at that size, and the preview stays.
        let _ = app.update(Message::ExportRun(Kind::Pdf));
        assert!(app.preview.is_some());
        // Not run without the card: nothing is exported when nothing was asked.
        let _ = app.update(Message::ExportOpen(Subject::Group));
        let _ = app.update(Message::ExportRun(Kind::Pdf));
        let bytes = std::fs::read(dir.join("export/Book.pdf")).expect("the pdf");
        assert_eq!(&bytes[..5], b"%PDF-");
        // 6 by 9 inches, in points.
        assert!(
            bytes.windows(20).any(|w| w == b"/MediaBox [0 0 432 6"),
            "the size is in it"
        );
        // Opening a note leaves the preview.
        let (id, _) = write_snapshot(&dir, None, "Solo", "words").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        app.show_note(&id);
        assert!(app.preview.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_has_its_own_hidden_note_and_the_group_links_through_it() {
        let _turn = one_at_a_time();
        let dir = folder("group-note");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = tests_support::take_writes();
        // A group needs a note in it to be one. Asking for the note of one that is not says so.
        let _ = app.update(Message::ViewGroupNote("Nowhere".to_owned()));
        assert!(app.title_text.is_empty());
        let _ = write_snapshot(
            &dir,
            None,
            "Chapter",
            &ambient_cli::join_note_tags("words", &["Legendarium/Stories".to_owned()]),
        )
        .expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        // The first time makes it, with the group's key for a name, and it is being written.
        let _ = tests_support::take_writes();
        let _ = app.update(Message::ViewGroupNote("Legendarium/Stories".to_owned()));
        assert_eq!(app.title_text, "#:legendarium/stories");
        assert!(app.saving, "it is being written");
        // What the save would have written.
        let _ = write_snapshot(&dir, None, "#:legendarium/stories", "").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let note = app
            .catalog
            .iter()
            .find(|note| note.title == "#:legendarium/stories")
            .expect("the group's note");
        let note_id = note.id.clone();
        // It is in none of the places notes are listed.
        assert!(super::is_group_note(note));
        assert!(app.notes.iter().all(|shown| shown.id != note_id));
        assert!(
            super::build_graph(&app.catalog, &[], 1.5)
                .nodes
                .iter()
                .all(|node| node.id != note_id)
        );
        // Its name is not for editing.
        let _ = app.update(Message::TitleChanged("Mine".to_owned()));
        assert_eq!(app.title_text, "#:legendarium/stories");
        drop(app.view());
        // Asking again opens the one that is there and makes no second.
        let _ = app.update(Message::NewNote);
        let _ = tests_support::take_writes();
        let _ = app.update(Message::ViewGroupNote("legendarium/stories".to_owned()));
        assert_eq!(app.selected.as_deref(), Some(note_id.as_str()));
        assert!(tests_support::take_writes().is_empty());
        // Renaming the group renames its note, so it stays the group's.
        app.rename = Some((
            "legendarium/stories".to_owned(),
            "Legendarium/Tales".to_owned(),
        ));
        let _ = tests_support::take_writes();
        let _ = app.update(Message::RenameSave);
        let writes = tests_support::take_writes();
        assert!(
            writes.iter().any(|(id, title, _)| {
                id.as_deref() == Some(note_id.as_str()) && title == "#:legendarium/tales"
            }),
            "{writes:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_links_to_a_note_and_to_other_groups_through_its_note() {
        use super::lane::{NoteFile, OpenSnap, compute};
        let (own, chapter) = ("ab".repeat(32), "cd".repeat(32));
        // What it links to is what the group links to, to a note and to another group.
        let body = ambient_cli::join_note_meta(
            "",
            &[],
            "",
            &[
                chapter.clone(),
                "#Legendarium".to_owned(),
                "#short-stories".to_owned(),
            ],
        );
        let files = [
            NoteFile {
                id: own.clone(),
                title: "#:legendarium/stories".to_owned(),
                body,
            },
            NoteFile {
                id: chapter.clone(),
                title: "Chapter".to_owned(),
                body: "words".to_owned(),
            },
        ];
        let open = OpenSnap {
            selected: Some(own.clone()),
            title: "#:legendarium/stories".to_owned(),
            stored: files[0].body.clone(),
            unsaved: Vec::new(),
        };
        let done = compute(&files, &open);
        assert_eq!(
            done.group_out,
            [("legendarium/stories".to_owned(), chapter.clone())]
        );
        assert_eq!(
            done.group_pairs,
            [
                ("legendarium/stories".to_owned(), "legendarium".to_owned()),
                ("legendarium/stories".to_owned(), "short-stories".to_owned())
            ]
        );
        assert!(done.edges.is_empty() && done.group_edges.is_empty());
        assert_eq!(
            done.links_to,
            [(chapter.clone(), "Chapter".to_owned())],
            "its panel"
        );
        assert_eq!(done.group_links_to.len(), 2);
        // The chapter sees the group's note as a note that links to it.
        let back = OpenSnap {
            selected: Some(chapter.clone()),
            title: "Chapter".to_owned(),
            stored: "words".to_owned(),
            unsaved: Vec::new(),
        };
        let seen = compute(&files, &back).backlinks;
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].1, "# legendarium/stories");
    }

    #[test]
    fn what_a_group_links_to_is_drawn_in_the_graph() {
        let _turn = one_at_a_time();
        // A line from the circle to the dot and from circle to circle.
        let catalog = vec![
            summary("x", &["Legendarium/Stories"]),
            summary("y", &["short-stories"]),
        ];
        let graph = super::build_graph_linked(
            &catalog,
            &[],
            &super::GroupLinks {
                from_group: &[("legendarium/stories".to_owned(), "y".to_owned())],
                between: &[("legendarium/stories".to_owned(), "short-stories".to_owned())],
                ..super::GroupLinks::default()
            },
            1.5,
        );
        assert_eq!(graph.from_groups.len(), 1);
        assert_eq!(graph.group_pairs.len(), 1);
        assert_eq!(graph.groups[graph.from_groups[0].0].name, "Stories");
        assert_eq!(graph.nodes[graph.from_groups[0].1].id, "y");
    }

    #[test]
    fn a_link_to_a_group_is_started_picked_and_followed() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("group-link");
        app.catalog = vec![
            summary("a", &["Legendarium/Stories"]),
            summary("b", &["short-stories"]),
        ];
        let _ = app.update(Message::ShowNotes);
        app.body.load("see ");
        app.body.place_byte(4);
        let _ = app.update(Message::StartGroupLink);
        assert_eq!(app.body.text(), "see [[#");
        assert!(super::markdown::open_wiki(&app.body.text(), app.body.caret_byte()).is_some());
        assert_eq!(
            app.group_paths(),
            ["Legendarium", "Legendarium/Stories", "short-stories"]
        );
        drop(app.view());
        let _ = app.update(Message::CompleteGroupLink("Legendarium/Stories".to_owned()));
        assert_eq!(app.body.text(), "see [[#Legendarium/Stories]]");
        // Following it shows the group, whatever the case it was written in.
        app.tag = None;
        app.open_note_link("#legendarium/STORIES", None);
        assert_eq!(app.tag.as_deref(), Some("legendarium/stories"));
        app.open_note_link("#nothing", None);
        assert_eq!(
            app.tag.as_deref(),
            Some("legendarium/stories"),
            "none to go to"
        );
        // The right-press menu in the writing offers it too.
        let _ = app.update(Message::OpenContext(super::context::Target::Editor));
        let items = app.context_items();
        assert!(items.iter().any(|item| item.label == "Link to a group"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_open_note_lists_what_it_links_to_and_the_graph_has_every_link() {
        use super::lane::{NoteFile, OpenSnap, compute};
        let file = |id: &str, body: &str| NoteFile {
            id: id.to_owned(),
            title: id.to_owned(),
            body: body.to_owned(),
        };
        let files = [
            file("a", "to [[b]] and [[c]] and [[a]]"),
            file("b", "back to [[a]]"),
            file("c", "nothing"),
            file("d", "to [[missing]]"),
        ];
        let open = OpenSnap {
            selected: Some("a".to_owned()),
            title: "a".to_owned(),
            stored: files[0].body.clone(),
            unsaved: Vec::new(),
        };
        let done = compute(&files, &open);
        assert_eq!(
            done.links_to,
            [
                ("b".to_owned(), "b".to_owned()),
                ("c".to_owned(), "c".to_owned())
            ],
            "a link to itself and a link to nothing are not listed"
        );
        assert_eq!(done.backlinks, [("b".to_owned(), "b".to_owned())]);
        assert_eq!(done.edges.len(), 3, "a-b, a-c, b-a: {:?}", done.edges);
    }

    #[test]
    fn a_group_is_one_cluster_in_a_circle_and_the_circles_do_not_touch() {
        let mut catalog = Vec::new();
        for index in 0..7 {
            catalog.push(summary(&format!("n{index}"), &["Novel/Part 1"]));
        }
        for index in 0..4 {
            catalog.push(summary(&format!("r{index}"), &["research"]));
        }
        catalog.push(summary("solo", &[]));
        let links = vec![("n0".to_owned(), "r0".to_owned())];
        let graph = super::build_graph(&catalog, &links, 1.5);
        assert_eq!(
            graph.groups.len(),
            4,
            "novel, research, no group, and Part 1 as a circle inside novel"
        );
        let names: Vec<_> = graph
            .groups
            .iter()
            .take(3)
            .map(|group| group.name.as_str())
            .collect();
        assert_eq!(names, ["Novel", "research", "No group"]);
        assert!(graph.groups[2].shade.is_none(), "no group has no color");
        // Every dot is inside its own circle.
        for node in &graph.nodes {
            let group = &graph.groups[node.group];
            assert!(
                (node.x - group.x).hypot(node.y - group.y) <= group.r,
                "{node:?}"
            );
        }
        // No two circles overlap, with room between.
        for (a, first) in graph.groups.iter().enumerate() {
            for second in &graph.groups[a + 1..] {
                if first.depth != second.depth {
                    continue;
                }
                let far = (first.x - second.x).hypot(first.y - second.y);
                assert!(far >= first.r + second.r, "{first:?} {second:?}");
            }
        }
        // The box holds every circle, and the picture is the same each time.
        let (left, top, right, bottom) = graph.bounds;
        for group in &graph.groups {
            assert!(group.x - group.r >= left - 0.01 && group.x + group.r <= right + 0.01);
            assert!(group.y - group.r >= top - 0.01 && group.y + group.r <= bottom + 0.01);
        }
        let again = super::build_graph(&catalog, &links, 1.5);
        assert_eq!(format!("{graph:?}"), format!("{again:?}"));
        assert_eq!(super::build_graph(&[], &[], 1.5).nodes.len(), 0);
    }

    /// How large the graph is drawn in a canvas: the scale `fit` finds.
    fn drawn_scale(graph: &super::GraphData, canvas: iced::Size) -> f32 {
        let view = super::GraphView {
            cam: super::GraphCam::default(),
            data: std::sync::Arc::new(super::GraphData {
                nodes: Vec::new(),
                groups: Vec::new(),
                edges: Vec::new(),
                group_edges: Vec::new(),
                from_groups: Vec::new(),
                group_pairs: Vec::new(),
                bounds: graph.bounds,
                aspect: graph.aspect,
            }),
            selected: None,
        };
        view.fit(iced::Rectangle::new(iced::Point::ORIGIN, canvas))
            .0
    }

    #[test]
    fn a_lone_group_fills_the_page_and_groups_are_packed_for_the_window() {
        let canvas = iced::Size::new(1000.0, 560.0);
        // One group of a few notes is drawn big, well past the old limit of 1.3.
        let lone: Vec<_> = (0..5)
            .map(|n| summary(&format!("n{n}"), &["Solo"]))
            .collect();
        let one = super::build_graph(&lone, &[], 1.8);
        assert!(
            drawn_scale(&one, canvas) > 2.0,
            "{}",
            drawn_scale(&one, canvas)
        );
        // Five groups of unequal size, packed for a wide window, are drawn larger than the same
        // groups packed for a square one.
        let mut many = Vec::new();
        for (group, count) in [("a", 12), ("b", 3), ("c", 7), ("d", 1), ("e", 5)] {
            for index in 0..count {
                many.push(summary(&format!("{group}{index}"), &[group]));
            }
        }
        let wide = super::build_graph(&many, &[], 1.8);
        let square = super::build_graph(&many, &[], 1.0);
        let (w, s) = (drawn_scale(&wide, canvas), drawn_scale(&square, canvas));
        assert!(w > s * 1.1, "wide {w}, square {s}");
        // And none of the circles touch.
        for (i, first) in wide.groups.iter().enumerate() {
            for second in wide.groups.iter().skip(i + 1) {
                let far = (first.x - second.x).hypot(first.y - second.y);
                assert!(
                    far >= first.r + second.r,
                    "{} touches {}",
                    first.name,
                    second.name
                );
            }
        }
    }

    #[test]
    fn groups_that_link_sit_nearer_than_groups_that_do_not() {
        let mut catalog = Vec::new();
        for (group, count) in [("a", 3), ("b", 3), ("c", 3)] {
            for index in 0..count {
                catalog.push(summary(&format!("{group}{index}"), &[group]));
            }
        }
        let links = vec![
            ("a0".to_owned(), "b0".to_owned()),
            ("a1".to_owned(), "b1".to_owned()),
            ("a2".to_owned(), "b2".to_owned()),
        ];
        let graph = super::build_graph(&catalog, &links, 1.5);
        let far = |x: usize, y: usize| {
            let (first, second) = (&graph.groups[x], &graph.groups[y]);
            (first.x - second.x).hypot(first.y - second.y)
        };
        assert!(far(0, 1) < far(0, 2), "a and b link, a and c do not");
        assert!(far(0, 1) < far(1, 2));
    }

    #[test]
    fn the_graph_opens_in_place_of_the_note_and_a_dot_opens_a_note() {
        let _turn = one_at_a_time();
        let dir = folder("graph");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![summary("a", &["Novel"]), summary("b", &[])];
        app.graph_edges = vec![("a".to_owned(), "b".to_owned())];
        let _ = app.update(Message::ToggleGraph);
        let data = app.graph.clone().expect("built when opened");
        assert_eq!(data.nodes.len(), 2);
        assert_eq!(data.edges, [(0, 1)]);
        assert!(data.groups[data.nodes[0].group].shade.is_some());
        assert!(data.groups[data.nodes[1].group].shade.is_none());
        drop(app.view());
        let _ = app.update(Message::ToggleGraph);
        assert!(app.graph.is_none(), "dropped when closed");
        let _ = app.update(Message::ToggleGraph);
        let _ = app.update(Message::GraphPick("a".to_owned()));
        assert!(!app.graph_open, "picking a dot goes back to the page");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_links_no_longer_make_a_group_and_a_group_is_read_by_its_members() {
        let _turn = one_at_a_time();
        let dir = folder("read-group");
        let mut app = open_app(&dir);
        wide(&mut app);
        // A note that links two others is an ordinary note. Nothing turns on.
        let _ = app.update(Message::TitleChanged("Hub".to_owned()));
        let _ = app.update(Message::BodyEdited(
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(
                std::sync::Arc::new("[[One]] and [[Two]]".to_owned()),
            )),
        ));
        assert!(!app.reading && app.cached_chapters.is_empty());
        let _ = app.update(Message::ToggleRead);
        assert!(!app.reading, "no group in view, nothing to read");

        // With a group in view, Read draws its notes in title order, and goes back.
        app.catalog = vec![
            summary("b", &["Novel/Part 1"]),
            summary("a", &["Novel"]),
            summary("x", &[]),
        ];
        app.tag = Some("Novel".to_owned());
        let _ = app.update(Message::ToggleRead);
        // The notes are not in a folder here, so the bodies are empty, but the order is real.
        assert!(app.reading);
        let names: Vec<_> = app
            .cached_chapters
            .iter()
            .map(|chapter| chapter.name.as_str())
            .collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(app.read_title, "Novel");
        drop(app.view());
        let _ = app.update(Message::ToggleRead);
        assert!(!app.reading);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn titles_sort_the_way_a_person_counts() {
        let mut titles = vec![
            "Chapter 10",
            "chapter 2",
            "Chapter 1",
            "Epilogue",
            "Appendix",
            "Chapter 02b",
        ];
        titles.sort_by(|a, b| super::natural_cmp(a, b));
        assert_eq!(
            titles,
            [
                "Appendix",
                "Chapter 1",
                "chapter 2",
                "Chapter 02b",
                "Chapter 10",
                "Epilogue"
            ]
        );
    }

    #[test]
    fn notes_in_a_group_are_alphabetical_until_placed_by_hand() {
        let item = |id: &str, title: &str| (id.to_owned(), title.to_owned());
        let mut items = vec![
            item("c10", "Chapter 10"),
            item("pre", "Prequel"),
            item("c2", "Chapter 2"),
            item("c1", "Chapter 1"),
        ];
        super::order_ids(&mut items, &[]);
        let ids: Vec<_> = items.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(
            ids,
            ["c1", "c2", "c10", "pre"],
            "alphabetical, Chapter 2 before Chapter 10"
        );
        // The prequel pulled to the top, and the rest left as they were.
        let saved = super::move_in_order(
            &ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>(),
            "pre",
            None,
        );
        assert_eq!(saved, ["pre", "c1", "c2", "c10"]);
        super::order_ids(&mut items, &saved);
        assert_eq!(items[0].0, "pre");
        // A note added later is not in the saved order, so it comes after, alphabetically.
        items.push(item("c3", "Chapter 3"));
        items.push(item("a", "A new one"));
        super::order_ids(&mut items, &saved);
        let ids: Vec<_> = items.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["pre", "c1", "c2", "c10", "a", "c3"]);
    }

    #[test]
    fn a_dropped_note_lands_where_the_pointer_was() {
        let ids: Vec<String> = ["a", "b", "c", "d"].map(str::to_owned).into();
        let moved = |id: &str, before: Option<&str>| super::move_in_order(&ids, id, before);
        assert_eq!(
            moved("a", Some("c")),
            ["b", "c", "a", "d"],
            "down: after the one it is dropped on"
        );
        assert_eq!(moved("d", Some("b")), ["a", "d", "b", "c"], "up: before it");
        assert_eq!(
            moved("c", None),
            ["c", "a", "b", "d"],
            "on the group's name: first"
        );
        assert_eq!(moved("b", Some("b")), ids, "on itself: nothing");
        assert_eq!(moved("zz", Some("a")), ids, "a stranger: nothing");
        assert_eq!(moved("a", Some("zz")), ids, "onto a stranger: nothing");
    }

    #[test]
    fn the_outline_follows_the_order_set_by_hand() {
        let notes = [
            summary("ch1", &["Novel"]),
            summary("ch2", &["Novel"]),
            summary("pre", &["Novel"]),
        ];
        let mut orders = std::collections::BTreeMap::new();
        orders.insert("novel".to_owned(), vec!["pre".to_owned()]);
        let lines = super::group_outline(&notes, &std::collections::BTreeSet::new(), &orders);
        let order: Vec<_> = lines
            .iter()
            .filter_map(|line| match line {
                super::ListLine::Note { index, .. } => Some(notes[*index].id.as_str()),
                super::ListLine::Group { .. } => None,
            })
            .collect();
        assert_eq!(order, ["pre", "ch1", "ch2"]);
    }

    #[test]
    fn dragging_a_note_to_the_top_is_kept_and_survives_a_restart() {
        let _turn = one_at_a_time();
        let dir = folder("drag-order");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![
            summary("c1", &["Novel"]),
            summary("c2", &["Novel"]),
            summary("pre", &["Novel"]),
        ];
        app.catalog[0].title = "Chapter 1".to_owned();
        app.catalog[1].title = "Chapter 2".to_owned();
        app.catalog[2].title = "Prequel".to_owned();
        app.refresh_shown();
        let shown = |app: &App| -> Vec<String> {
            app.exact_members("novel")
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        };
        assert_eq!(shown(&app), ["c1", "c2", "pre"]);
        // Press the grip on the prequel, move onto the group's name, let go.
        let _ = app.update(Message::DragStart {
            group: "novel".to_owned(),
            id: "pre".to_owned(),
        });
        drop(app.view());
        let _ = app.update(Message::RowHover(super::top_of("novel"), true));
        drop(app.view());
        let _ = app.update(Message::SelectStop);
        assert!(app.list_drag.is_none());
        assert_eq!(shown(&app), ["pre", "c1", "c2"]);
        // Letting go over nothing changes nothing.
        let _ = app.update(Message::DragStart {
            group: "novel".to_owned(),
            id: "c2".to_owned(),
        });
        let _ = app.update(Message::SelectStop);
        assert_eq!(shown(&app), ["pre", "c1", "c2"]);
        // Another note's row: c2 goes before c1.
        let _ = app.update(Message::DragStart {
            group: "novel".to_owned(),
            id: "c2".to_owned(),
        });
        let _ = app.update(Message::RowHover("c1".to_owned(), true));
        let _ = app.update(Message::SelectStop);
        assert_eq!(shown(&app), ["pre", "c2", "c1"]);
        assert_eq!(
            super::profile::load_order(&dir).get("novel").map(Vec::len),
            Some(3)
        );
        let (mut again, _) = App::at(dir.clone());
        again.orders = super::profile::load_order(&dir);
        again.catalog = app.catalog.clone();
        assert_eq!(shown(&again), ["pre", "c2", "c1"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typing_in_a_dropdown_does_not_change_the_shape_of_what_holds_the_field() {
        let _turn = one_at_a_time();
        let dir = folder("tag-shape");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![summary("a", &["recipes"])];
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        // Nothing offered, then something offered, then nothing again: the dropdown is built the
        // same way each time, so the field keeps its place and the caret.
        for kind in [super::MetaMenu::Tags, super::MetaMenu::Links] {
            for draft in ["", "r", "re", "rez", ""] {
                let _ = app.update(Message::TagDraft(draft.to_owned()));
                let _ = app.update(Message::LinkDraft(draft.to_owned()));
                let card = app.meta_card(kind);
                let tree = iced::advanced::widget::Tree::new(&card);
                // The field, what fits, a line, and what the note has: always those four.
                assert_eq!(tree.children.len(), 4, "{kind:?} for {draft:?}");
            }
        }
        // The dropdowns open from the bar, one at a time, and a press elsewhere closes them.
        let _ = app.update(Message::ToggleMetaMenu(super::MetaMenu::Tags));
        assert_eq!(app.meta_menu, Some(super::MetaMenu::Tags));
        drop(app.view());
        let _ = app.update(Message::ToggleMetaMenu(super::MetaMenu::Links));
        assert_eq!(app.meta_menu, Some(super::MetaMenu::Links));
        drop(app.view());
        let _ = app.update(Message::CloseMetaMenu);
        assert_eq!(app.meta_menu, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fix the clock at 2026-11-20 in Los Angeles, at this minute of the day.
    pub(super) fn pinned(app: &mut App, minutes: u32) -> super::dates::Date {
        let today = super::dates::Date::new(2026, 11, 20).expect("a day");
        let clock = super::clock::Clock {
            today,
            minutes,
            offset: -8 * 3_600,
            zone: "America/Los_Angeles".to_owned(),
        };
        app.clock = clock.clone();
        app.pinned_clock = Some(clock);
        today
    }

    fn task_row(id: &str, line: usize, done: bool, text: &str) -> super::TaskRow {
        super::TaskRow {
            note_id: id.to_owned(),
            note_title: id.to_owned(),
            line,
            done,
            due: super::due::Due::of(&super::markdown::without_cites(text)),
            priority: super::markdown::task_priority(text),
            depth: 0,
            parent: None,
            kids: (0, 0),
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_reference_list_is_revised_by_a_form_and_its_names_show_in_other_notes() {
        let _turn = one_at_a_time();
        let dir = folder("reference-list");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::NewNote);
        let _ = app.update(Message::ToggleReferenceList);
        assert!(app.is_list);
        // Add an entry, then revise it with the form, as typed.
        let _ = app.update(Message::EntryNewDraft("Maya Chen".to_owned()));
        let _ = app.update(Message::EntryNew);
        assert!(
            app.body.text().contains("## Maya Chen"),
            "{}",
            app.body.text()
        );
        let _ = app.update(Message::EntryAliases("Maya, ".to_owned()));
        let _ = app.update(Message::EntryAliases("Maya, Mia".to_owned()));
        let _ = app.update(Message::EntryAddField);
        let _ = app.update(Message::EntryFieldKey(0, "role".to_owned()));
        let _ = app.update(Message::EntryFieldValue(0, "lantern keeper".to_owned()));
        let text = app.body.text();
        let found = super::entries::parse(&text, "list");
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(found[0].aliases, ["Maya", "Mia"], "{text}");
        assert_eq!(
            found[0].fields,
            [("role".to_owned(), "lantern keeper".to_owned())]
        );
        drop(app.view());
        // A field can be removed and the name changed.
        let _ = app.update(Message::EntryRemoveField(0));
        let _ = app.update(Message::EntryName("Maya Chen-Ro".to_owned()));
        let found = super::entries::parse(&app.body.text(), "list");
        assert!(found[0].fields.is_empty() && found[0].name == "Maya Chen-Ro");
        // Another note shows the names, and pointing at one brings up the card.
        app.entries = found;
        app.is_list = false;
        app.body.load("Mia waved at the harbor.");
        app.refresh_entry_words();
        assert!(app.entry_words.contains("maya") && app.entry_words.contains("mia"));
        assert_eq!(app.entries_named("mia").len(), 1);
        let _ = app.update(Message::EntryHover(Some(("mia".to_owned(), 200.0, 200.0))));
        assert!(app.entry_layer().is_some(), "the card is drawn");
        drop(app.view());
        let _ = app.update(Message::EntryHover(None));
        assert!(app.entry_layer().is_none());
        // A list that applies to a group does not apply to a note outside it.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_written_on_a_task_is_a_task_group_and_not_part_of_its_title() {
        use super::TaskView;
        let _turn = one_at_a_time();
        let dir = folder("task-inline-tags");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        app.catalog = vec![summary("biz", &["Business"]), summary("home", &[])];
        app.tasks = vec![
            task_row("biz", 0, false, "plain"),
            task_row("biz", 1, false, "fix the build #business/tech"),
            task_row("home", 0, false, "pay a bill #Business/General !2"),
            task_row("home", 1, false, "call #12 back"),
        ];
        let ids = |app: &App, view: TaskView| -> Vec<String> {
            app.tasks
                .iter()
                .filter(|task| app.in_view(task, &view))
                .map(|task| format!("{}{}", task.note_id, task.line))
                .collect()
        };
        let group = |key: &str| TaskView::Group(key.to_owned());
        // The Tasks groups are only what is written on tasks.
        assert_eq!(ids(&app, group("business")), ["biz1", "home0"]);
        assert_eq!(ids(&app, group("business/tech")), ["biz1"]);
        assert_eq!(ids(&app, group("business/general")), ["home0"]);
        assert!(ids(&app, group("12")).is_empty(), "a number is not a tag");
        // The notes' groups are the notes' own, and have the note's tasks.
        assert_eq!(
            ids(&app, TaskView::NoteGroup("business".to_owned())),
            ["biz0", "biz1"]
        );
        // The title never shows the group.
        assert_eq!(
            super::markdown::task_words("fix the build #business/tech !2"),
            "fix the build"
        );
        // Editing the title keeps the group, and a group typed into the words is moved to it.
        let mut parts = super::LabelParts::of("fix the build #business/tech !2");
        parts.words = "fix the build now #ops".to_owned();
        assert_eq!(parts.label(), "fix the build now #business/tech #ops !2");
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_task_views_sort_by_date_group_and_note() {
        use super::TaskView;
        let _turn = one_at_a_time();
        let dir = folder("task-views");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        app.catalog = vec![summary("plan", &["Novel/Part 1"]), summary("home", &[])];
        app.tasks = vec![
            task_row("plan", 0, false, "late 2026-11-01"),
            task_row("plan", 1, false, "now 2026-11-20"),
            task_row("home", 0, false, "soon 2026-12-24"),
            task_row("home", 1, false, "someday"),
            task_row("home", 2, true, "finished 2026-11-01"),
            task_row("home", 3, false, "impossible 2026-02-30"),
            task_row("plan", 2, false, "cited 2026-11-20 [[abc|Plan]]"),
        ];
        let ids = |app: &App, view: &TaskView| -> Vec<String> {
            app.tasks
                .iter()
                .filter(|task| app.in_view(task, view))
                .map(|task| format!("{}{}", task.note_id, task.line))
                .collect()
        };
        assert_eq!(
            ids(&app, &TaskView::Today),
            ["plan0", "plan1", "plan2"],
            "late ones are in Today, and a cite after the date still counts"
        );
        assert_eq!(
            ids(&app, &TaskView::Overdue),
            ["plan0"],
            "done ones are not overdue"
        );
        assert_eq!(ids(&app, &TaskView::Upcoming), ["home0"]);
        assert_eq!(
            ids(&app, &TaskView::NoDate),
            ["home1", "home3"],
            "a date that does not exist is no date"
        );
        assert_eq!(ids(&app, &TaskView::Done), ["home2"]);
        assert_eq!(ids(&app, &TaskView::Note("home".to_owned())).len(), 4);
        assert_eq!(
            ids(&app, &TaskView::NoteGroup("novel".to_owned())),
            ["plan0", "plan1", "plan2"],
            "a group has the tasks of its notes, and so does the group above it"
        );
        assert_eq!(
            ids(&app, &TaskView::NoteGroup("novel/part 1".to_owned())).len(),
            3
        );
        assert!(ids(&app, &TaskView::NoteGroup("other".to_owned())).is_empty());
        assert!(
            ids(&app, &TaskView::Group("novel".to_owned())).is_empty(),
            "a note's group is not a group written on a task"
        );
        for view in [
            TaskView::Open,
            TaskView::Today,
            TaskView::Overdue,
            TaskView::Upcoming,
            TaskView::NoDate,
            TaskView::Done,
            TaskView::NoteGroup("novel".to_owned()),
            TaskView::Group("novel".to_owned()),
            TaskView::Note("home".to_owned()),
        ] {
            let _ = app.update(Message::ShowTaskView(view));
            let _ = app.update(Message::ShowTasks);
            drop(app.view());
        }
        let _ = app.update(Message::ShowTaskView(TaskView::Note("gone".to_owned())));
        assert_eq!(
            app.task_view_name(),
            "that note",
            "a note not in the list has no name"
        );
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_task_with_a_time_turns_late_in_its_minute_and_moves_views_with_the_clock() {
        use super::TaskView;
        let _turn = one_at_a_time();
        let dir = folder("task-late");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        app.tasks = vec![
            task_row("n", 0, false, "early 2026-11-20 09:00"),
            task_row("n", 1, false, "later 2026-11-20 11:00"),
            task_row("n", 2, false, "all day 2026-11-20"),
        ];
        let now = |app: &App, view: &TaskView| -> Vec<usize> {
            app.tasks
                .iter()
                .filter(|task| app.in_view(task, view))
                .map(|task| task.line)
                .collect()
        };
        assert_eq!(now(&app, &TaskView::Overdue), [0], "nine is past at ten");
        // Today is what is late and what is due today.
        assert_eq!(now(&app, &TaskView::Today), [0, 1, 2]);
        // Two hours on: the eleven has passed, the day with no time has not.
        pinned(&mut app, 12 * 60);
        assert_eq!(now(&app, &TaskView::Overdue), [0, 1]);
        assert_eq!(now(&app, &TaskView::Today), [0, 1, 2]);
        // At the end of the day it is still today, and a minute into the next it is late.
        pinned(&mut app, 23 * 60 + 59);
        assert_eq!(now(&app, &TaskView::Overdue), [0, 1]);
        app.clock.today = super::dates::Date::new(2026, 11, 21).expect("a day");
        app.clock.minutes = 1;
        assert_eq!(now(&app, &TaskView::Overdue), [0, 1, 2]);
        assert_eq!(now(&app, &TaskView::Today), [0, 1, 2]);
        // The panel says what day and time it is, and where, and the lines say what is late.
        let _ = app.update(Message::ShowTasks);
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_calendar_writes_a_real_date_in_the_one_form() {
        use super::CalFor;
        let _turn = one_at_a_time();
        let dir = folder("calendar");
        let mut app = open_app(&dir);
        wide(&mut app);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        drop(app.view());
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        assert_eq!(app.cal, Some(CalFor::New));
        assert_eq!(app.cal_month, (2026, 11));
        drop(app.view());
        let _ = app.update(Message::CalMonth(2));
        assert_eq!(app.cal_month, (2027, 1));
        drop(app.view());
        let _ = app.update(Message::PickDay("2027-01-09".to_owned()));
        assert_eq!(app.new_due.date, "2027-01-09");
        assert!(app.cal.is_none(), "choosing a day shuts it");
        // Something that is not a day is not taken.
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::PickDay("2027-02-30".to_owned()));
        assert_eq!(app.new_due.date, "2027-01-09");
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::PickDay("tomorrow".to_owned()));
        assert_eq!(app.new_due.date, "2027-01-09");
        // Opening it again shows the month of the day already picked, and the button shuts it.
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        assert_eq!(app.cal_month, (2027, 1));
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        assert!(app.cal.is_none());
        // The quick ones count from the real today, worked out when they are pressed.
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::PickQuick(1));
        assert_eq!(app.new_due.date, "2026-11-21");
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::PickQuick(7));
        assert_eq!(app.new_due.date, "2026-11-27");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_calendar_sets_a_time_and_a_repeat_and_keeps_them_in_step_with_the_day() {
        use super::CalFor;
        use super::due::{Repeat, Time, Unit};
        let _turn = one_at_a_time();
        let dir = folder("calendar-time");
        let mut app = open_app(&dir);
        wide(&mut app);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        // Stepping a time with no day starts at nine and sets today.
        let _ = app.update(Message::StepTime {
            hours: 0,
            minutes: 0,
        });
        assert_eq!(
            (app.new_due.date.as_str(), app.new_due.time.as_str()),
            ("2026-11-20", "09:00")
        );
        let _ = app.update(Message::StepTime {
            hours: 1,
            minutes: 5,
        });
        assert_eq!(app.new_due.time, "10:05");
        // Past midnight wraps, both ways, and never makes a time that does not exist.
        let _ = app.update(Message::StepTime {
            hours: 14,
            minutes: 0,
        });
        assert_eq!(app.new_due.time, "00:05");
        let _ = app.update(Message::StepTime {
            hours: 0,
            minutes: -10,
        });
        assert_eq!(app.new_due.time, "23:55");
        let _ = app.update(Message::SetTime("17:00".to_owned()));
        assert_eq!(app.new_due.time, "17:00");
        let _ = app.update(Message::SetTime("25:99".to_owned()));
        assert_eq!(
            app.new_due.time, "17:00",
            "a time that is not one is not taken"
        );
        drop(app.view());
        // A repeat keeps the day, picks one when there is none, and keeps how many.
        let _ = app.update(Message::SetRepeat(Some(Repeat {
            every: 1,
            unit: Unit::Week,
        })));
        let _ = app.update(Message::RepeatEvery(1));
        let _ = app.update(Message::RepeatEvery(1));
        assert_eq!(app.new_due.repeat.map(|repeat| repeat.every), Some(3));
        let _ = app.update(Message::RepeatEvery(500));
        assert_eq!(
            app.new_due.repeat.map(|repeat| repeat.every),
            Some(99),
            "at most 99"
        );
        let _ = app.update(Message::RepeatEvery(-500));
        assert_eq!(
            app.new_due.repeat.map(|repeat| repeat.every),
            Some(1),
            "at least one"
        );
        let _ = app.update(Message::RepeatEvery(2));
        drop(app.view());
        assert_eq!(
            app.new_due.due().map(|due| due.time),
            Some(Time::new(17, 0))
        );
        // Weekdays is only ever every one.
        let _ = app.update(Message::SetRepeat(Some(Repeat {
            every: 1,
            unit: Unit::Weekday,
        })));
        let _ = app.update(Message::RepeatEvery(4));
        assert_eq!(app.new_due.repeat.map(|repeat| repeat.every), Some(1));
        drop(app.view());
        // No date takes the time and the repeat with it.
        let _ = app.update(Message::ClearDue);
        assert_eq!(app.new_due, super::DueDraft::default());
        // A repeat with no day starts today.
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::SetRepeat(Some(Repeat {
            every: 1,
            unit: Unit::Day,
        })));
        assert_eq!(app.new_due.date, "2026-11-20");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_task_added_with_a_moment_ends_in_it_and_a_repeating_one_is_moved_not_checked() {
        use super::CalFor;
        use super::due::{Repeat, Unit};
        let _turn = one_at_a_time();
        let dir = folder("task-date");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::TaskDraft("buy milk".to_owned()));
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::PickDay("2026-11-21".to_owned()));
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::SetTime("08:30".to_owned()));
        let _ = app.update(Message::SetRepeat(Some(Repeat {
            every: 1,
            unit: Unit::Week,
        })));
        let _ = app.update(Message::AddTask);
        assert_eq!(
            app.new_due,
            super::DueDraft::default(),
            "the next task starts with nothing"
        );
        assert!(app.task_draft.is_empty());
        settle(&mut app);
        let task = app
            .tasks
            .iter()
            .find(|task| task.text.starts_with("buy milk"));
        assert_eq!(
            task.map(|task| task.text.as_str()),
            Some("buy milk 2026-11-21 08:30 repeat:weekly")
        );
        assert!(
            task.is_some_and(|task| task.due.is_some()),
            "and it reads back"
        );
        // A plain one has none.
        let _ = app.update(Message::TaskDraft("call".to_owned()));
        let _ = app.update(Message::AddTask);
        settle(&mut app);
        assert!(
            app.tasks
                .iter()
                .any(|task| task.text == "call" && task.due.is_none())
        );
        // Checking the repeating one moves it a week on, and leaves it open.
        let (id, line) = app
            .tasks
            .iter()
            .find(|task| task.text.starts_with("buy milk"))
            .map(|task| (task.note_id.clone(), task.line))
            .expect("task");
        let _ = app.update(Message::SetTask {
            id: id.clone(),
            line,
            done: true,
        });
        settle(&mut app);
        let milk = app
            .tasks
            .iter()
            .find(|task| task.text.starts_with("buy milk"))
            .expect("still here");
        assert!(!milk.done, "it is not checked off");
        assert_eq!(milk.text, "buy milk 2026-11-28 08:30 repeat:weekly");
        assert!(app.message.contains("next"), "{}", app.message);
        // One that does not repeat is checked as before.
        let (id, line) = app
            .tasks
            .iter()
            .find(|task| task.text == "call")
            .map(|task| (task.note_id.clone(), task.line))
            .expect("task");
        let _ = app.update(Message::SetTask {
            id,
            line,
            done: true,
        });
        settle(&mut app);
        assert!(
            app.tasks
                .iter()
                .any(|task| task.text == "call" && task.done)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_moment_of_a_task_already_there_is_changed_through_the_same_calendar() {
        use super::CalFor;
        let _turn = one_at_a_time();
        let dir = folder("task-edit-date");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::TaskDraft(
            "buy milk 2026-11-28 08:30 repeat:weekly".to_owned(),
        ));
        let _ = app.update(Message::AddTask);
        settle(&mut app);
        let (id, line) = app
            .tasks
            .iter()
            .find(|task| task.text.starts_with("buy milk"))
            .map(|task| (task.note_id.clone(), task.line))
            .expect("task");
        let _ = app.update(Message::BeginTaskEdit { id, line });
        assert_eq!(app.edit_due.date, "2026-11-28");
        assert_eq!(app.edit_due.time, "08:30");
        let _ = app.update(Message::OpenCalendar(CalFor::Edit));
        let _ = app.update(Message::PickDay("2026-12-01".to_owned()));
        let _ = app.update(Message::OpenCalendar(CalFor::Edit));
        let _ = app.update(Message::SetRepeat(None));
        drop(app.view());
        let _ = app.update(Message::CommitTaskRename);
        settle(&mut app);
        assert!(
            app.tasks
                .iter()
                .any(|task| task.text == "buy milk 2026-12-01 08:30")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn times_read_on_a_twelve_hour_clock_until_the_person_says_otherwise_and_it_is_kept() {
        use super::{CalFor, due};
        let _turn = one_at_a_time();
        let dir = folder("time-settings");
        let mut app = open_app(&dir);
        wide(&mut app);
        pinned(&mut app, 15 * 60 + 42);
        assert!(app.hour12, "twelve hour is the default");
        assert_eq!(app.clock.time_label(), "3:42 PM");
        let moment = due::Due {
            date: super::dates::Date::new(2026, 11, 21).expect("a day"),
            time: due::Time::new(14, 30),
            repeat: None,
        };
        assert_eq!(app.due_words(&moment, true), "Tomorrow 2:30 PM");
        // The settings page draws with the new section, and a choice takes effect and is kept.
        let _ = app.update(Message::ShowSettings);
        drop(app.view());
        let _ = app.update(Message::PickHour12(false));
        assert_eq!(app.clock.time_label(), "15:42");
        assert_eq!(app.due_words(&moment, true), "Tomorrow 14:30");
        assert!(
            !super::profile::load_profile(&dir).hour12,
            "kept for next time"
        );
        drop(app.view());
        let _ = app.update(Message::PickWeekMonday(true));
        assert!(super::profile::load_profile(&dir).week_monday);
        // What is written on a task does not depend on how it is read.
        assert_eq!(due::Due::write("a", Some(&moment)), "a 2026-11-21 14:30");
        let _ = app.update(Message::PickHour12(true));
        assert_eq!(due::Due::write("a", Some(&moment)), "a 2026-11-21 14:30");
        // Back on the twelve hour clock, the calendar steps the hour 1 to 12 and flips AM and PM.
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        let _ = app.update(Message::SetTime("12:00".to_owned()));
        drop(app.view());
        let _ = app.update(Message::StepTime {
            hours: 12,
            minutes: 0,
        });
        assert_eq!(
            app.new_due.time, "00:00",
            "PM to AM keeps the minute and the hour on the clock face"
        );
        let _ = app.update(Message::StepTime {
            hours: 12,
            minutes: 0,
        });
        assert_eq!(app.new_due.time, "12:00");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_calendar_draws_in_every_setting_and_at_every_width() {
        use super::CalFor;
        let _turn = one_at_a_time();
        let dir = folder("calendar-draw");
        let mut app = open_app(&dir);
        pinned(&mut app, 9 * 60);
        let _ = app.update(Message::ShowTasks);
        for monday in [false, true] {
            for twelve in [false, true] {
                for width in [1100.0, 700.0, 420.0] {
                    let _ = app.update(Message::Resized(iced::Size::new(width, 760.0)));
                    let _ = app.update(Message::PickWeekMonday(monday));
                    let _ = app.update(Message::PickHour12(twelve));
                    for whose in [CalFor::New, CalFor::Edit] {
                        let _ = app.update(Message::OpenCalendar(whose));
                        drop(app.view());
                        let _ = app.update(Message::SetTime("08:05".to_owned()));
                        let _ = app.update(Message::SetRepeat(Some(super::due::Repeat {
                            every: 2,
                            unit: super::due::Unit::Week,
                        })));
                        drop(app.view());
                        let _ = app.update(Message::ClearDue);
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_trip_is_noticed_said_once_and_leaves_the_tasks_alone() {
        let _turn = one_at_a_time();
        let dir = folder("trip");
        let mut app = open_app(&dir);
        wide(&mut app);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        app.tasks = vec![task_row("n", 0, false, "call 2026-11-20 09:00")];
        // At home: no notice.
        app.home_zone = "America/Los_Angeles".to_owned();
        app.zone_name = Some("America/Los_Angeles".to_owned());
        assert!(app.trip_banner().is_none());
        // Somewhere else: a notice, and it names both places and what the clock at home says.
        app.zone_name = Some("America/New_York".to_owned());
        app.clock.offset = -5 * 3_600;
        app.trip = Some(super::clock::Trip {
            home_name: "America/Los_Angeles".to_owned(),
            home: Some(super::clock::Clock {
                today: app.clock.today,
                minutes: 7 * 60,
                offset: -8 * 3_600,
                zone: "America/Los_Angeles".to_owned(),
            }),
        });
        let words = app.trip_words(app.trip.as_ref().expect("trip"));
        assert_eq!(
            words,
            "Home is America/Los_Angeles, where it is 7:00 AM now, 3 hours behind here."
        );
        assert!(app.trip_banner().is_some());
        drop(app.view());
        // The task is as it was written, whatever zone this is.
        assert_eq!(app.tasks[0].text, "call 2026-11-20 09:00");
        // Put away, it stays away for this zone, and comes back for another one.
        let _ = app.update(Message::DismissTrip);
        assert!(app.trip_banner().is_none());
        drop(app.view());
        app.zone_name = Some("Asia/Tokyo".to_owned());
        assert!(
            app.trip_banner().is_some(),
            "a different place is a different notice"
        );
        // Making it home ends the trip and is kept.
        let _ = app.update(Message::SetHomeHere);
        assert_eq!(app.home_zone, "Asia/Tokyo");
        assert!(app.trip.is_none() && app.trip_banner().is_none());
        assert_eq!(super::profile::load_profile(&dir).home_zone, "Asia/Tokyo");
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_first_named_zone_is_home_without_asking() {
        let _turn = one_at_a_time();
        let dir = folder("home-zone");
        let mut app = open_app(&dir);
        assert!(app.home_zone.is_empty());
        app.zone_name = Some("Europe/London".to_owned());
        app.check_trip();
        assert_eq!(app.home_zone, "Europe/London");
        assert!(app.trip.is_none());
        assert_eq!(
            super::profile::load_profile(&dir).home_zone,
            "Europe/London"
        );
        // A computer that names no zone is not home anywhere, and nothing is made up.
        let mut blank = open_app(&folder("home-zone-blank"));
        blank.zone_name = None;
        blank.check_trip();
        assert!(blank.home_zone.is_empty() && blank.trip.is_none());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(folder("home-zone-blank"));
    }

    #[test]
    fn the_right_panel_sits_beside_the_page_only_when_there_is_room_and_is_a_sheet_otherwise() {
        let _turn = one_at_a_time();
        let dir = folder("panel-modes");
        let mut app = open_app(&dir);
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        let _ = app.update(Message::Resized(iced::Size::new(1300.0, 800.0)));
        let _ = app.update(Message::ToggleContext);
        assert!(app.show_context && app.side_by_side_context());
        assert!(
            app.context_sheet().is_none(),
            "beside the page, not over it"
        );
        let wide_page = app.pane_inner();
        drop(app.view());
        // Narrowing past the point where it fits closes it, and does not put it over the writing.
        let _ = app.update(Message::Resized(iced::Size::new(900.0, 800.0)));
        assert!(!app.side_by_side_context() && !app.show_context);
        assert!(app.context_sheet().is_none());
        drop(app.view());
        // Opened on purpose at this width it is a sheet, and the page keeps all its width.
        let _ = app.update(Message::ToggleContext);
        assert!(app.context_sheet().is_some());
        assert!(
            app.pane_inner() > 400.0,
            "the page was not squeezed: {}",
            app.pane_inner()
        );
        assert!(wide_page < 1300.0);
        drop(app.view());
        let _ = app.update(Message::ToggleContext);
        assert!(app.context_sheet().is_none());
        // A narrow window has it as a sheet too, but only over a note, not over the list.
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        let _ = app.update(Message::ToggleContext);
        drop(app.view());
        assert_eq!(app.context_sheet().is_some(), app.detail);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_question_is_a_centered_card_at_every_width_and_the_calendar_is_one_on_a_narrow_screen() {
        use super::CalFor;
        let _turn = one_at_a_time();
        let dir = folder("modals");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        let _ = app.update(Message::ShowTasks);
        // The calendar is under its button on a wide window, so it is not a card over the page.
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 760.0)));
        let _ = app.update(Message::OpenCalendar(CalFor::New));
        assert!(app.modal().is_none(), "anchored under the Due button");
        drop(app.view());
        // On a narrow one it is the standard card, with the page dimmed behind it.
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        assert!(app.modal().is_some());
        drop(app.view());
        let _ = app.update(Message::CloseCalendar);
        assert!(app.modal().is_none());
        // Clearing done tasks.
        app.tasks = vec![task_row("n", 0, true, "finished")];
        let _ = app.update(Message::AskClearDone);
        assert!(app.modal().is_some());
        drop(app.view());
        let _ = app.update(Message::CancelClearDone);
        // Deleting and sending are cards over the page, not buttons in its corner.
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::AskDelete);
        assert!(app.modal().is_some());
        drop(app.view());
        let _ = app.update(Message::CancelDelete);
        assert!(app.modal().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_tab_is_a_list_then_the_thing_chosen_with_a_way_back_on_a_narrow_window() {
        use super::{Screen, TaskView};
        let _turn = one_at_a_time();
        let dir = folder("two-steps");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        app.catalog = vec![summary("a", &[]), summary("b", &[])];
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        // Tasks: the list is the views. Choosing one opens its tasks, and Back is the list again.
        let _ = app.update(Message::ShowTasks);
        assert!(app.screen == Screen::Tasks && !app.detail);
        drop(app.view());
        let _ = app.update(Message::ShowTaskView(TaskView::Today));
        assert!(app.detail, "its tasks");
        drop(app.view());
        let _ = app.update(Message::BackToList);
        assert!(!app.detail);
        drop(app.view());
        // The Tasks tab itself always lands on the list.
        let _ = app.update(Message::ShowTaskView(TaskView::Open));
        let _ = app.update(Message::ShowTasks);
        assert!(!app.detail);
        // Chat: a conversation, and Back to the list of them.
        let _ = app.update(Message::ShowChat);
        assert!(app.screen == Screen::Chat && !app.detail);
        app.chat_id = Some("c".to_owned());
        app.detail = true;
        drop(app.view());
        let _ = app.update(Message::BackToList);
        assert!(!app.detail);
        drop(app.view());
        // Notes: the graph is opened from the list, covers it, and Back closes it.
        let _ = app.update(Message::ShowNotes);
        assert!(!app.detail);
        let _ = app.update(Message::ToggleGraph);
        assert!(app.graph_open && app.detail, "the list is out of the way");
        drop(app.view());
        let _ = app.update(Message::BackToList);
        assert!(!app.graph_open && !app.detail);
        // Choosing a note from the graph opens it, and the graph is put away.
        let _ = app.update(Message::ToggleGraph);
        let _ = app.update(Message::GraphPick("a".to_owned()));
        assert!(!app.graph_open && app.detail);
        drop(app.view());
        // On a wide window none of this changes what is shown.
        let _ = app.update(Message::Resized(iced::Size::new(1300.0, 800.0)));
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_screen_draws_at_every_width_with_every_popup_open() {
        let _turn = one_at_a_time();
        let dir = folder("sweep");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        app.catalog = vec![summary("a", &["Novel"]), summary("b", &[])];
        app.trip = Some(super::clock::Trip {
            home_name: "America/Los_Angeles".to_owned(),
            home: None,
        });
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        for width in [
            1400.0, 1100.0, 1019.0, 900.0, 760.0, 719.0, 600.0, 420.0, 340.0,
        ] {
            let _ = app.update(Message::Resized(iced::Size::new(width, 760.0)));
            for screen in [
                Message::ShowNotes,
                Message::ShowTasks,
                Message::ShowChat,
                Message::ShowSettings,
                Message::ShowInvite,
                Message::ShowNotes,
            ] {
                let _ = app.update(screen);
                drop(app.view());
                let _ = app.update(Message::ToggleContext);
                drop(app.view());
                let _ = app.update(Message::ToggleTaskCite);
                let _ = app.update(Message::ToggleAddMenu);
                drop(app.view());
                let _ = app.update(Message::AddMenuCite);
                drop(app.view());
                let _ = app.update(Message::ToggleTaskCite);
                let _ = app.update(Message::ToggleAddMenu);
                let _ = app.update(Message::ToggleGraph);
                drop(app.view());
                let _ = app.update(Message::ToggleGraph);
                let _ = app.update(Message::ToggleFocus);
                drop(app.view());
                let _ = app.update(Message::ToggleFocus);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_new_icons_are_drawn_where_they_should_be() {
        use super::{plus_ink, quote_ink, send_ink};
        assert!(plus_ink(0.0, 10.0) && plus_ink(-10.0, 0.0) && !plus_ink(10.0, 10.0));
        assert!(quote_ink(0.0, 0.0) && quote_ink(14.0, 0.0) && quote_ink(-14.0, 5.0));
        assert!(!quote_ink(0.0, 10.0) && !quote_ink(30.0, 0.0));
        assert!(
            send_ink(0.0, 0.0) && send_ink(18.0, 0.0),
            "the body and the tip"
        );
        assert!(!send_ink(-14.0, 0.0), "the notch in the back");
        assert!(!send_ink(25.0, 0.0) && !send_ink(0.0, 25.0));
        for kind in [super::Mini::Plus, super::Mini::Quote, super::Mini::Send] {
            for dark in [true, false] {
                drop(super::mini_handle(kind, dark));
            }
        }
    }

    #[test]
    fn a_key_checks_the_task_the_caret_is_on_and_makes_a_task_of_a_plain_line() {
        use iced::widget::text_editor;
        let _turn = one_at_a_time();
        let dir = folder("task-key");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("List".to_owned()));
        for text in ["- [ ] call", "\nplain line", "\n- [x] done"] {
            let _ = app.update(Message::BodyEdited(text_editor::Action::Edit(
                text_editor::Edit::Paste(std::sync::Arc::new(text.to_owned())),
            )));
        }
        let put = |app: &mut App, line: usize| {
            app.body.place(text_editor::Cursor {
                position: text_editor::Position { line, column: 3 },
                selection: None,
            });
        };
        // Checked, then cleared.
        put(&mut app, 0);
        let _ = app.update(Message::ToggleTaskUnderCaret);
        assert_eq!(app.body.text().lines().next(), Some("- [x] call"));
        let _ = app.update(Message::ToggleTaskUnderCaret);
        assert_eq!(app.body.text().lines().next(), Some("- [ ] call"));
        // A checked one is cleared.
        put(&mut app, 2);
        let _ = app.update(Message::ToggleTaskUnderCaret);
        assert_eq!(app.body.text().lines().nth(2), Some("- [ ] done"));
        // A plain line becomes a task, and the other lines are as they were.
        put(&mut app, 1);
        let _ = app.update(Message::ToggleTaskUnderCaret);
        assert_eq!(app.body.text(), "- [ ] call\n- [ ] plain line\n- [ ] done");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_palette_finds_notes_and_actions_and_runs_the_picked_row() {
        let _turn = one_at_a_time();
        let dir = folder("palette");
        let mut app = open_app(&dir);
        wide(&mut app);
        let (id, _) = write_snapshot(&dir, None, "Market list", "oats").expect("note");
        let _ = write_snapshot(&dir, None, "Garden", "beans").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::PaletteOpen);
        assert!(app.overlay_open());
        drop(app.view());
        // Every word has to be in the title, in any case.
        let _ = app.update(Message::PaletteQuery("LIST mar".to_owned()));
        let rows = app.palette_rows();
        assert_eq!(
            rows.len(),
            1,
            "{:?}",
            rows.iter().map(|r| &r.label).collect::<Vec<_>>()
        );
        assert_eq!(rows[0].label, "Market list");
        // An action is found by its words too, and the notes come after the actions.
        let _ = app.update(Message::PaletteQuery("tasks".to_owned()));
        assert_eq!(app.palette_rows()[0].label, "Go to Tasks");
        // Enter runs the picked row and closes the palette.
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::PaletteQuery("market".to_owned()));
        let _ = app.update(Message::PaletteEnter);
        assert!(app.palette.is_none());
        assert_eq!(app.screen, super::Screen::Notes);
        assert_eq!(app.selected.as_deref(), Some(id.as_str()));
        // The arrows stay inside the rows.
        let _ = app.update(Message::PaletteOpen);
        let _ = app.update(Message::PaletteMove(-5));
        assert_eq!(app.palette_pick, 0);
        let _ = app.update(Message::PaletteMove(500));
        assert_eq!(app.palette_pick, app.palette_rows().len() - 1);
        let _ = app.update(Message::CloseOverlays);
        assert!(!app.overlay_open());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quick_capture_makes_a_note_or_a_task_without_touching_the_open_note() {
        let _turn = one_at_a_time();
        let dir = folder("capture");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("Open one".to_owned()));
        let _ = tests_support::take_writes();
        let _ = app.update(Message::CaptureOpen);
        // Nothing typed: it stays open and writes nothing.
        let _ = app.update(Message::CaptureSave);
        assert!(app.capture.is_some());
        assert!(tests_support::take_writes().is_empty());
        let _ = app.update(Message::CaptureText(
            "Call the vet\nabout the cat".to_owned(),
        ));
        let _ = app.update(Message::CaptureSave);
        assert!(app.capture.is_none());
        let writes = tests_support::take_writes();
        assert_eq!(
            writes,
            vec![(None, "Call the vet".to_owned(), "about the cat".to_owned())]
        );
        assert_eq!(app.title_text, "Open one", "the open note was not touched");
        // As a task it goes to the Tasks note, and a half-typed task in the Tasks field is kept.
        app.task_draft = "half typed".to_owned();
        let _ = app.update(Message::CaptureOpen);
        let _ = app.update(Message::CaptureMode(true));
        let _ = app.update(Message::CaptureText("Buy stamps".to_owned()));
        let _ = app.update(Message::CaptureSave);
        assert!(app.capture.is_none());
        assert_eq!(app.task_draft, "half typed");
        let writes = tests_support::take_writes();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].1, "Tasks");
        assert!(writes[0].2.contains("- [ ] Buy stamps"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_daily_note_is_the_first_template_and_is_never_made_until_chosen() {
        let _turn = one_at_a_time();
        let dir = folder("daily");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = tests_support::take_writes();
        assert!(
            app.catalog
                .iter()
                .all(|note| note.title != super::daily_title(app.clock.today))
        );
        let _ = app.update(Message::TemplatesOpen);
        assert!(app.templates_open);
        drop(app.view());
        let _ = app.update(Message::FromTemplate(None));
        assert!(!app.templates_open);
        let title = super::daily_title(app.clock.today);
        assert_eq!(app.title_text, title);
        assert!(app.body.text().contains("## Plan"));
        assert!(app.saving, "it is being written");
        // Choosing it again on the same day opens the one that is there.
        let (made, _) = write_snapshot(&dir, None, &title, "kept").expect("note");
        let _ = app.update(Message::NewNote);
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = tests_support::take_writes();
        let _ = app.update(Message::FromTemplate(None));
        assert_eq!(app.selected.as_deref(), Some(made.as_str()));
        assert!(tests_support::take_writes().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_tagged_templates_starts_a_new_note_without_the_tag() {
        let _turn = one_at_a_time();
        let dir = folder("template");
        let mut app = open_app(&dir);
        wide(&mut app);
        let sealed = ambient_cli::join_note_tags(
            "Met on {{date}}\n\n- agenda",
            &["Templates".to_owned(), "Work".to_owned()],
        );
        let (id, _) = write_snapshot(&dir, None, "Meeting", &sealed).expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        assert_eq!(app.template_notes().len(), 1);
        let _ = tests_support::take_writes();
        let _ = app.update(Message::FromTemplate(Some(id)));
        assert_eq!(app.title_text, "Meeting");
        assert!(app.body.text().contains(&app.clock.today.to_string()));
        assert_eq!(app.tags, vec!["Work".to_owned()]);
        assert!(app.saving, "it is being written");
        assert!(!app.stored_body().contains("Templates"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pinned_note_is_listed_first_and_the_pin_is_kept_on_this_computer() {
        let _turn = one_at_a_time();
        let dir = folder("pins");
        let mut app = open_app(&dir);
        wide(&mut app);
        let (id, _) = write_snapshot(&dir, None, "Zebra", "z").expect("note");
        let _ = write_snapshot(&dir, None, "Apple", "a").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::TogglePin(id.clone()));
        assert_eq!(app.pinned, vec![id.clone()]);
        drop(app.view());
        assert_eq!(super::profile::load_pinned(&dir), vec![id.clone()]);
        let _ = app.update(Message::TogglePin(id.clone()));
        assert!(app.pinned.is_empty());
        assert!(super::profile::load_pinned(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_can_keep_one_link_beside_its_tags() {
        let _turn = one_at_a_time();
        let dir = folder("notelink");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::BodyEdited(
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert('x')),
        ));
        // A bare address gets a scheme, and what cannot be opened is not kept.
        let _ = app.update(Message::LinkDraft("example.org/read".to_owned()));
        let _ = app.update(Message::SetLink);
        assert_eq!(app.link, "https://example.org/read");
        assert!(app.link_draft.is_empty());
        assert!(
            app.stored_body()
                .contains("%%ambient-link: https://example.org/read%%")
        );
        assert!(app.editor_dirty());
        drop(app.view());
        let _ = app.update(Message::RemoveLink);
        let _ = app.update(Message::LinkDraft("javascript:alert(1)".to_owned()));
        let _ = app.update(Message::SetLink);
        assert!(app.link.is_empty(), "not an address this window opens");
        // It comes back with the note, and a new note starts without one.
        app.load_sealed("words\n%%ambient-link: https://a.org%%\n%%ambient-tags: t%%");
        assert_eq!(
            (app.link.as_str(), app.tags.clone()),
            ("https://a.org", vec!["t".to_owned()])
        );
        assert_eq!(app.body.text(), "words");
        assert_eq!(super::link_host("https://a.org/x?y"), "a.org");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_is_renamed_or_merged_in_every_note_and_in_what_this_computer_kept() {
        let _turn = one_at_a_time();
        let dir = folder("rename-group");
        let mut app = open_app(&dir);
        wide(&mut app);
        let tagged = |words: &str, tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            ambient_cli::join_note_tags(words, &tags)
        };
        let (a, _) =
            write_snapshot(&dir, None, "One", &tagged("a", &["Novel", "Keep"])).expect("note");
        let (b, _) =
            write_snapshot(&dir, None, "Two", &tagged("b", &["Novel/Part 1"])).expect("note");
        let (c, _) =
            write_snapshot(&dir, None, "Three", &tagged("c", &["Book", "Novel"])).expect("note");
        let _ = write_snapshot(&dir, None, "Four", &tagged("d", &["Novelty"])).expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        app.orders
            .insert("novel".to_owned(), vec![a.clone(), b.clone()]);
        app.orders
            .insert("book".to_owned(), vec![c.clone(), a.clone()]);
        app.folded.insert("novel/part 1".to_owned());
        app.tag = Some("novel".to_owned());
        let _ = tests_support::take_writes();
        // The pencil on a group's row opens the card with the name as it was written.
        let _ = app.update(Message::RenameGroupOpen("novel".to_owned()));
        assert_eq!(app.rename, Some(("novel".to_owned(), "Novel".to_owned())));
        drop(app.view());
        // Nothing typed is refused. A name that is a group already is a merge.
        let _ = app.update(Message::RenameText("  ".to_owned()));
        let _ = app.update(Message::RenameSave);
        assert!(app.rename.is_some() && tests_support::take_writes().is_empty());
        let _ = app.update(Message::RenameText("Book".to_owned()));
        let _ = app.update(Message::RenameSave);
        assert!(app.rename.is_none());
        let mut writes = tests_support::take_writes();
        writes.sort_by(|x, y| x.1.cmp(&y.1));
        let tags_of = |body: &str| ambient_cli::split_note_tags(body).1;
        // Three has Book and Novel: they become one tag. Four, `Novelty`, is a different word.
        assert_eq!(writes.len(), 3, "{writes:?}");
        assert_eq!(writes[0].1, "One");
        assert_eq!(
            tags_of(&writes[0].2),
            vec!["Book".to_owned(), "Keep".to_owned()]
        );
        assert_eq!(tags_of(&writes[1].2), vec!["Book".to_owned()]);
        assert_eq!(tags_of(&writes[2].2), vec!["Book/Part 1".to_owned()]);
        assert_eq!(ambient_cli::split_note_tags(&writes[0].2).0, "a");
        // The order, the fold, and the group in view followed the name, and merged.
        assert!(!app.orders.contains_key("novel"));
        assert_eq!(app.orders.get("book"), Some(&vec![c, a, b]));
        assert!(app.folded.contains("book/part 1"));
        assert_eq!(app.tag.as_deref(), Some("book"));
        assert_eq!(
            super::profile::load_order(&dir).get("book").map(Vec::len),
            Some(3)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_part_of_a_tag_is_a_circle_inside_its_group_and_a_group_can_be_viewed_alone() {
        let _turn = one_at_a_time();
        let catalog = vec![
            summary("a", &["Novel/Part 1"]),
            summary("b", &["Novel/Part 1"]),
            summary("c", &["Novel/Part 2"]),
            summary("d", &["Novel"]),
            summary("e", &["Notes"]),
        ];
        let graph = super::build_graph(&catalog, &[("a".to_owned(), "c".to_owned())], 1.5);
        let tops: Vec<_> = graph.groups.iter().filter(|g| g.depth == 0).collect();
        let subs: Vec<_> = graph.groups.iter().filter(|g| g.depth == 1).collect();
        assert_eq!(tops.len(), 2, "Notes and Novel");
        assert_eq!(
            subs.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            ["Part 1", "Part 2"]
        );
        let novel = graph
            .groups
            .iter()
            .find(|g| g.name == "Novel")
            .expect("novel");
        for sub in &subs {
            // A circle inside a circle: its whole edge is inside the group's.
            assert!(
                (sub.x - novel.x).hypot(sub.y - novel.y) + sub.r <= novel.r + 0.01,
                "{sub:?} is not inside {novel:?}"
            );
        }
        // Each dot is inside its own part, and the two parts do not overlap.
        let part = |name: &str| subs.iter().find(|g| g.name == name).copied().expect("part");
        for (id, name) in [("a", "Part 1"), ("b", "Part 1"), ("c", "Part 2")] {
            let dot = graph.nodes.iter().find(|n| n.id == id).expect("dot");
            let circle = part(name);
            assert!(
                (dot.x - circle.x).hypot(dot.y - circle.y) <= circle.r,
                "{id}"
            );
        }
        let (one, two) = (part("Part 1"), part("Part 2"));
        assert!((one.x - two.x).hypot(one.y - two.y) >= one.r + two.r);
        // With no second parts it is the plain group as before.
        assert!(
            super::build_graph(&[summary("x", &["Solo"])], &[], 1.5)
                .groups
                .iter()
                .all(|g| g.depth == 0)
        );
    }

    #[test]
    fn every_part_of_a_tag_is_a_circle_inside_the_one_before_it() {
        let _turn = one_at_a_time();
        let deep = "Legendarium/Stories/Epic 1/Book 1";
        let catalog = vec![
            summary("a", &[deep]),
            summary("b", &[deep]),
            summary("c", &["Legendarium/Stories/Epic 1"]),
            summary("d", &["Legendarium/Stories/Epic 2/Book 1"]),
            summary("e", &["Legendarium"]),
        ];
        let graph = super::build_graph(&catalog, &[], 1.5);
        let at = |depth: usize| -> Vec<&str> {
            graph
                .groups
                .iter()
                .filter(|g| g.depth == depth)
                .map(|g| g.name.as_str())
                .collect()
        };
        assert_eq!(at(0), ["Legendarium"]);
        assert_eq!(at(1), ["Stories"]);
        assert_eq!(at(2), ["Epic 1", "Epic 2"]);
        assert_eq!(at(3), ["Book 1", "Book 1"]);
        // Each circle is inside the one it is a part of, so every one is inside the group.
        let top = graph.groups.iter().find(|g| g.depth == 0).expect("top");
        for circle in &graph.groups {
            assert!(
                (circle.x - top.x).hypot(circle.y - top.y) + circle.r <= top.r + 0.01,
                "{circle:?} is not inside {top:?}"
            );
        }
        // The dots of the first book are inside a depth three circle that is inside Epic 1.
        let epic = graph
            .groups
            .iter()
            .find(|g| g.name == "Epic 1")
            .expect("epic");
        let dot = graph.nodes.iter().find(|n| n.id == "a").expect("dot");
        let book = graph
            .groups
            .iter()
            .filter(|g| g.depth == 3)
            .find(|g| (dot.x - g.x).hypot(dot.y - g.y) <= g.r)
            .expect("a book around the dot");
        assert!((book.x - epic.x).hypot(book.y - epic.y) + book.r <= epic.r + 0.01);
    }

    #[test]
    fn the_graph_opens_on_the_group_in_view_and_the_group_has_a_way_back() {
        let _turn = one_at_a_time();
        let dir = folder("graph-selected");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![summary("a", &["Novel/Part 1"]), summary("b", &["Notes"])];
        app.notes = app.catalog.clone();
        let _ = app.update(Message::PickTag(Some("Novel/Part 1".to_owned())));
        drop(app.view());
        let _ = app.update(Message::ToggleGraph);
        assert_eq!(app.graph_group.as_deref(), Some("novel"));
        assert_eq!(app.graph.as_ref().map(|g| g.nodes.len()), Some(1));
        // Closing and opening with nothing selected shows the whole graph.
        let _ = app.update(Message::ToggleGraph);
        let _ = app.update(Message::PickTag(Some("Novel/Part 1".to_owned())));
        assert!(app.tag.is_none(), "the same press again goes back to all");
        let _ = app.update(Message::ToggleGraph);
        assert!(app.graph_group.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_graph_can_show_one_group_and_is_zoomed_about_the_pointer() {
        let _turn = one_at_a_time();
        let dir = folder("graph-group");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![
            summary("a", &["Novel"]),
            summary("b", &["Notes"]),
            summary("c", &[]),
        ];
        let _ = app.update(Message::ToggleGraph);
        assert_eq!(app.graph.as_ref().map(|g| g.nodes.len()), Some(3));
        let _ = app.update(Message::GraphGroup(Some("novel".to_owned())));
        assert_eq!(app.graph.as_ref().map(|g| g.nodes.len()), Some(1));
        drop(app.view());
        // A group that is gone is not the one in view: the whole graph comes back.
        let _ = app.update(Message::GraphGroup(Some("gone".to_owned())));
        assert!(app.graph_group.is_none());
        assert_eq!(app.graph.as_ref().map(|g| g.nodes.len()), Some(3));
        // Zooming keeps the dot under the pointer where it was.
        let size = iced::Size::new(600.0, 400.0);
        let area = iced::Rectangle::new(iced::Point::ORIGIN, size);
        let view = |cam: super::GraphCam| super::GraphView {
            cam,
            data: app.graph.clone().expect("graph"),
            selected: None,
        };
        let before = super::GraphCam::default();
        let node = app.graph.as_ref().expect("graph").nodes[0].x;
        let at = view(before).spot(node, app.graph.as_ref().expect("graph").nodes[0].y, area);
        let after = before.zoomed(3.0, at, size).expect("zooms");
        assert!(after.zoom > 1.0);
        let again = view(after).spot(node, app.graph.as_ref().expect("graph").nodes[0].y, area);
        assert!((again.x - at.x).abs() < 0.01 && (again.y - at.y).abs() < 0.01);
        // The ends of the zoom stop it.
        let mut far = before;
        for _ in 0..80 {
            if let Some(next) = far.zoomed(5.0, at, size) {
                far = next;
            }
        }
        assert!(far.zoom <= 8.0 && far.zoomed(5.0, at, size).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_note_panel_shows_the_facts_chosen_and_the_choice_is_kept_on_this_computer() {
        let _turn = one_at_a_time();
        let dir = folder("props");
        let mut app = open_app(&dir);
        wide(&mut app);
        let (id, _) = write_snapshot(&dir, None, "Facts", "one two three").expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::Select(id.clone()));
        assert_eq!(app.note_fact("words").as_deref(), Some("3 words"));
        assert_eq!(app.note_fact("id").as_deref(), Some(id.as_str()));
        assert_eq!(
            app.note_fact("link"),
            None,
            "a note with no link has no line for it"
        );
        app.link = "https://a.org".to_owned();
        assert_eq!(app.note_fact("link").as_deref(), Some("https://a.org"));
        assert_eq!(app.note_fact("nonsense"), None);
        let _ = app.update(Message::ToggleContext);
        let _ = app.update(Message::ToggleProps);
        assert!(app.props_open);
        drop(app.view());
        let _ = app.update(Message::ToggleProp("id"));
        let _ = app.update(Message::ToggleProp("words"));
        assert!(app.hidden_props.contains("id") && app.hidden_props.contains("words"));
        drop(app.view());
        assert_eq!(super::profile::load_hidden_props(&dir), app.hidden_props);
        let _ = app.update(Message::ToggleProp("id"));
        assert!(!app.hidden_props.contains("id"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A fresh app on the Tasks tab, in the Open view, on Friday 2026-11-20 at ten.
    fn on_tasks(name: &str) -> (App, PathBuf) {
        let dir = folder(name);
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::ShowTaskView(super::TaskView::Open));
        (app, dir)
    }

    fn add(app: &mut App, typed: &str) {
        let _ = app.update(Message::TaskDraft(typed.to_owned()));
        let _ = app.update(Message::AddTask);
        settle(app);
    }

    #[test]
    fn a_typed_task_is_read_for_its_day_its_repeat_and_its_priority() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("quick-add");
        let _ = app.update(Message::TaskDraft("call vet tomorrow 3pm !2".to_owned()));
        drop(app.view());
        add(&mut app, "call vet tomorrow 3pm !2");
        assert_eq!(listed(&app), ["call vet !2 2026-11-21 15:00"]);
        assert_eq!(app.tasks[0].priority, Some(super::taskmeta::Priority::Two));
        assert_eq!(
            app.tasks[0].due.map(|due| due.date.to_string()).as_deref(),
            Some("2026-11-21")
        );
        // A day picked in the calendar wins over the one typed.
        let _ = app.update(Message::OpenCalendar(super::CalFor::New));
        let _ = app.update(Message::PickDay("2026-12-01".to_owned()));
        add(&mut app, "pay rent friday");
        assert!(
            listed(&app).contains(&"pay rent 2026-12-01".to_owned()),
            "{:?}",
            listed(&app)
        );
        // Keeping it as typed leaves every word where it was, and applies to one task only.
        let _ = app.update(Message::TaskDraft("read daily news tomorrow".to_owned()));
        let _ = app.update(Message::QuickKeep);
        assert!(app.quick_literal);
        drop(app.view());
        let _ = app.update(Message::AddTask);
        settle(&mut app);
        assert!(listed(&app).contains(&"read daily news tomorrow".to_owned()));
        assert!(!app.quick_literal, "it was for that one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_flag_changes_the_priority_and_a_repeat_and_a_rename_keep_it() {
        use super::taskmeta::Priority;
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("priority");
        add(&mut app, "water plants 2026-11-20 repeat:weekly");
        let (id, line) = (app.tasks[0].note_id.clone(), app.tasks[0].line);
        for want in [
            Some(Priority::One),
            Some(Priority::Two),
            Some(Priority::Three),
            None,
        ] {
            let _ = app.update(Message::CyclePriority {
                id: id.clone(),
                line,
            });
            settle(&mut app);
            assert_eq!(app.tasks[0].priority, want);
        }
        let _ = app.update(Message::CyclePriority {
            id: id.clone(),
            line,
        });
        settle(&mut app);
        assert_eq!(
            app.tasks[0].text,
            "water plants !1 2026-11-20 repeat:weekly"
        );
        // Checking a task that repeats moves it on, and the priority goes with it.
        let _ = app.update(Message::SetTask {
            id: id.clone(),
            line,
            done: true,
        });
        settle(&mut app);
        assert_eq!(
            app.tasks[0].text,
            "water plants !1 2026-11-27 repeat:weekly"
        );
        // Renaming keeps the priority, and a priority typed in the words replaces it.
        let _ = app.update(Message::BeginTaskEdit {
            id: id.clone(),
            line,
        });
        let _ = app.update(Message::TaskLabel("water the plants".to_owned()));
        let _ = app.update(Message::CommitTaskRename);
        settle(&mut app);
        assert_eq!(
            app.tasks[0].text,
            "water the plants !1 2026-11-27 repeat:weekly"
        );
        let _ = app.update(Message::BeginTaskEdit { id, line });
        let _ = app.update(Message::TaskLabel("water the plants !3".to_owned()));
        let _ = app.update(Message::CommitTaskRename);
        settle(&mut app);
        assert_eq!(app.tasks[0].priority, Some(Priority::Three));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snoozing_puts_a_task_off_and_keeps_its_time_and_repeat() {
        use super::{SnoozeTo, snoozed};
        let today = super::dates::Date::new(2026, 11, 20).expect("a day");
        let timed = super::due::Due::of("x 2026-11-20 09:30 repeat:weekly");
        let later = snoozed(timed, SnoozeTo::Later, today, 10 * 60);
        assert_eq!(
            (later.date, later.time.map(super::due::Time::minutes)),
            (today, Some(13 * 60))
        );
        assert!(later.repeat.is_some());
        let night = snoozed(timed, SnoozeTo::Later, today, 22 * 60);
        assert_eq!(night.date.to_string(), "2026-11-21");
        assert_eq!(night.time.map(super::due::Time::minutes), Some(9 * 60));
        let tomorrow = snoozed(timed, SnoozeTo::Tomorrow, today, 600);
        assert_eq!(tomorrow.date.to_string(), "2026-11-21");
        assert_eq!(
            tomorrow.time.map(super::due::Time::minutes),
            Some(9 * 60 + 30),
            "its time stays"
        );
        assert_eq!(
            snoozed(None, SnoozeTo::NextWeek, today, 600)
                .date
                .to_string(),
            "2026-11-23"
        );
        assert!(snoozed(None, SnoozeTo::Tomorrow, today, 600).time.is_none());

        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("snooze");
        add(&mut app, "stretch");
        let (id, line) = (app.tasks[0].note_id.clone(), app.tasks[0].line);
        let _ = app.update(Message::SnoozeToggle {
            id: id.clone(),
            line,
        });
        assert!(app.snooze_open.is_some());
        drop(app.view());
        let _ = app.update(Message::Snooze {
            id,
            line,
            to: SnoozeTo::Tomorrow,
        });
        settle(&mut app);
        assert!(app.snooze_open.is_none());
        assert_eq!(app.tasks[0].text, "stretch 2026-11-21");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_subtask_is_typed_under_its_task_and_shown_there_once() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("subtasks");
        add(&mut app, "plan trip");
        add(&mut app, "other thing");
        let parent = app
            .tasks
            .iter()
            .find(|t| t.text == "plan trip")
            .map(|t| (t.note_id.clone(), t.line))
            .expect("task");
        let _ = app.update(Message::SubtaskOpen {
            id: parent.0.clone(),
            line: parent.1,
        });
        drop(app.view());
        let _ = app.update(Message::SubtaskAdd);
        assert!(app.tasks.len() == 2, "nothing typed adds nothing");
        for typed in ["book hotel tomorrow", "pack !1"] {
            let _ = app.update(Message::SubtaskText(typed.to_owned()));
            let _ = app.update(Message::SubtaskAdd);
            settle(&mut app);
        }
        let texts = listed(&app);
        assert!(
            texts.contains(&"book hotel 2026-11-21".to_owned()),
            "{texts:?}"
        );
        let mother = app
            .tasks
            .iter()
            .find(|t| t.text == "plan trip")
            .expect("parent");
        assert_eq!(mother.kids, (0, 2));
        let kid = app
            .tasks
            .iter()
            .find(|t| t.text == "book hotel 2026-11-21")
            .expect("kid");
        assert_eq!((kid.depth, kid.parent), (1, Some(mother.line)));
        // In the list the subtasks follow their task, and are not listed again by themselves.
        let open = app.open_tasks();
        let rows = app.nested(&open);
        let names: Vec<(String, usize)> = rows.iter().map(|(t, d)| (t.text.clone(), *d)).collect();
        assert_eq!(names.len(), 4, "{names:?}");
        let at = names
            .iter()
            .position(|(t, _)| t == "plan trip")
            .expect("parent shown");
        assert_eq!(names.get(at + 1).map(|(_, d)| *d), Some(1));
        assert_eq!(names.get(at + 2).map(|(_, d)| *d), Some(1));
        drop(app.view());
        // A subtask done under an open task stays under it, and is not in the Done list.
        let (id, line) = (kid.note_id.clone(), kid.line);
        let _ = app.update(Message::SetTask {
            id,
            line,
            done: true,
        });
        settle(&mut app);
        let open = app.open_tasks();
        assert!(
            app.nested(&open).iter().any(|(t, _)| t.done),
            "shown under its task"
        );
        let shown: std::collections::HashSet<(&str, usize)> =
            open.iter().map(|t| (t.note_id.as_str(), t.line)).collect();
        assert!(
            app.done_tasks()
                .iter()
                .all(|t| app.has_ancestor_in(t, &shown))
        );
        drop(app.view());
        let _ = app.update(Message::BackToList);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_today_page_has_what_is_late_what_is_due_and_what_was_done() {
        let _turn = one_at_a_time();
        let dir = folder("today-page");
        let mut app = open_app(&dir);
        pinned(&mut app, 10 * 60);
        let _ = app.update(Message::ShowTasks);
        assert_eq!(
            app.task_view,
            super::TaskView::Today,
            "Today is where the tab opens"
        );
        drop(app.view());
        add(&mut app, "tomorrow only 2026-11-21");
        drop(app.view());
        add(&mut app, "old thing 2026-11-01");
        add(&mut app, "now thing 2026-11-20 18:00");
        add(&mut app, "someday thing");
        let shown: Vec<String> = app.open_tasks().iter().map(|t| t.text.clone()).collect();
        assert_eq!(
            shown,
            ["old thing 2026-11-01", "now thing 2026-11-20 18:00"]
        );
        drop(app.view());
        // Checking one off keeps it on the page, under Done today.
        let (id, line) = {
            let t = app
                .tasks
                .iter()
                .find(|t| t.text.starts_with("now thing"))
                .expect("task");
            (t.note_id.clone(), t.line)
        };
        let _ = app.update(Message::SetTask {
            id,
            line,
            done: true,
        });
        settle(&mut app);
        assert_eq!(app.done_tasks().len(), 1);
        // Hide done takes it off Today, too, and showing them brings it back.
        let _ = app.update(Message::ToggleDone);
        assert!(app.done_tasks().is_empty(), "Today hides what was done");
        let _ = app.update(Message::ToggleDone);
        assert_eq!(app.done_tasks().len(), 1);
        drop(app.view());
        // With nothing left, the page says so and points at tomorrow.
        let (id, line) = {
            let t = app
                .tasks
                .iter()
                .find(|t| t.text.starts_with("old thing"))
                .expect("task");
            (t.note_id.clone(), t.line)
        };
        let _ = app.update(Message::SetTask {
            id,
            line,
            done: true,
        });
        settle(&mut app);
        assert!(app.open_tasks().is_empty());
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_habit_is_added_from_words_and_written_as_a_line_of_the_habits_note() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habit-add");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        drop(app.view());
        let _ = app.update(Message::HabitAdd);
        assert!(app.habits.is_empty(), "nothing typed adds nothing");
        let _ = app.update(Message::HabitDraft("run 3 times a week".to_owned()));
        drop(app.view());
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        assert_eq!(app.habits.len(), 1);
        assert_eq!(app.habits[0].name, "run");
        assert_eq!(app.habits[0].schedule, super::habits::Schedule::PerWeek(3));
        let id = app.habits_note_id().expect("the note was made");
        let (body, _, _) = app.task_source(&id).expect("its text");
        let run_id = app.habits[0].id.clone();
        assert_eq!(run_id.len(), 8, "a habit is given an id when it is made");
        assert_eq!(body, format!("- run habit:3/week id:{run_id}\n"));
        // A second goes on a new line, and the same name is not added twice.
        let _ = app.update(Message::HabitDraft("read every weekday".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        let _ = app.update(Message::HabitDraft("Run".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        assert_eq!(app.habits.len(), 2);
        let (body, _, _) = app.task_source(&id).expect("its text");
        let read_id = app.habits[1].id.clone();
        assert_ne!(read_id, run_id);
        assert_eq!(
            body,
            format!("- run habit:3/week id:{run_id}\n- read habit:weekdays id:{read_id}\n")
        );
        // A time of day in the words is kept on the line.
        let _ = app.update(Message::HabitDraft(
            "stretch at 7:30am mon wed fri".to_owned(),
        ));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        let stretch = app
            .habits
            .iter()
            .find(|h| h.name == "stretch")
            .expect("stretch");
        assert_eq!(stretch.at, Some(7 * 60 + 30));
        let (body, _, _) = app.task_source(&id).expect("its text");
        assert!(
            body.contains("- stretch habit:mon,wed,fri at:07:30 id:"),
            "{body}"
        );
        drop(app.view());
        // The note is a note: a line written in it by hand is a habit, and other lines are words.
        let _ = write_snapshot(
            &dir,
            Some(&id),
            "Habits",
            "My habits\n- run habit:3/week\n- stretch habit:mon,wed,fri\n- just a thought\n",
        )
        .expect("edit");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::ShowTasks);
        let names: Vec<&str> = app.habits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["run", "stretch"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_habit_is_checked_on_a_day_and_the_check_is_kept_on_this_computer() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habit-check");
        let _ = app.update(Message::ShowTaskView(super::TaskView::Today));
        for typed in ["meditate", "water 3 times a day", "stretch every saturday"] {
            let _ = app.update(Message::HabitDraft(typed.to_owned()));
            let _ = app.update(Message::HabitAdd);
            settle(&mut app);
        }
        let today = app.clock.today.to_string();
        let key_of = |app: &App, name: &str| {
            app.habits
                .iter()
                .find(|habit| habit.name == name)
                .map(super::habits::Habit::key)
                .expect("a habit")
        };
        let (meditate, water) = (key_of(&app, "meditate"), key_of(&app, "water"));
        assert_eq!(meditate.len(), 8, "known by an id, not by its name");
        // Friday: meditate and water are asked for, and stretch (Saturday) is not.
        let due: Vec<&str> = app
            .habits_due_today()
            .iter()
            .map(|h| h.name.as_str())
            .collect();
        assert_eq!(due, ["meditate", "water"]);
        assert_eq!(app.habits_left(), 2);
        drop(app.view());
        let check = |app: &mut App, key: &str, day: &str| {
            let _ = app.update(Message::HabitCheck {
                key: key.to_owned(),
                day: day.to_owned(),
            });
        };
        check(&mut app, &meditate, &today);
        assert_eq!(app.habits_left(), 1);
        // Again clears it. A count goes up one at a time and clears after the last.
        check(&mut app, &meditate, &today);
        assert_eq!(app.habits_left(), 2);
        for want in [1, 2, 3, 0] {
            check(&mut app, &water, &today);
            let kept = app
                .habit_log
                .get(&water)
                .and_then(|c| c.get(&today))
                .copied()
                .unwrap_or(0);
            assert_eq!(kept, want);
        }
        check(&mut app, &meditate, &today);
        check(&mut app, &meditate, "2026-11-18");
        // A day that is not a day, and a habit that is not there, change nothing.
        check(&mut app, &meditate, "nonsense");
        check(&mut app, "nothing", &today);
        assert_eq!(app.habit_log.len(), 1);
        // It is on this computer's disk, and comes back.
        let again = super::profile::load_habit_log(&dir);
        assert_eq!(
            again.get(&meditate).map(std::collections::BTreeMap::len),
            Some(2)
        );
        assert_eq!(again, app.habit_log);
        drop(app.view());
        // The Habits page, with a month open and moved back, and a past day filled in.
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        let _ = app.update(Message::HabitOpen(meditate.clone()));
        assert_eq!(app.habit_month, (2026, 11));
        let _ = app.update(Message::HabitMonth(-1));
        assert_eq!(app.habit_month, (2026, 10));
        drop(app.view());
        let _ = app.update(Message::HabitOpen(meditate.clone()));
        assert!(app.habit_open.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_habit_is_taken_out_of_its_note_after_asking_and_its_check_ins_go_with_it() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habit-remove");
        for typed in ["read every weekday", "run 3 times a week"] {
            let _ = app.update(Message::HabitDraft(typed.to_owned()));
            let _ = app.update(Message::HabitAdd);
            settle(&mut app);
        }
        let today = app.clock.today.to_string();
        let read = app.habits[0].key();
        let run = app.habits[1].key();
        let _ = app.update(Message::HabitCheck {
            key: read.clone(),
            day: today,
        });
        assert!(app.habit_log.contains_key(&read));
        // Removing asks first and takes nothing until it is said yes.
        let _ = app.update(Message::HabitAskRemove(read.clone()));
        assert_eq!(app.habit_confirm.as_deref(), Some(read.as_str()));
        drop(app.view());
        let _ = app.update(Message::HabitKeep);
        assert!(app.habit_confirm.is_none());
        assert_eq!(app.habits.len(), 2);
        let _ = app.update(Message::HabitAskRemove(read.clone()));
        let _ = app.update(Message::HabitRemove(read.clone()));
        settle(&mut app);
        assert_eq!(app.habits.len(), 1);
        let id = app.habits_note_id().expect("note");
        assert_eq!(
            app.task_source(&id).expect("text").0,
            format!("- run habit:3/week id:{run}\n")
        );
        assert!(
            !app.habit_log.contains_key(&read),
            "the check-ins are erased"
        );
        assert!(
            super::profile::load_habit_log(&dir).is_empty(),
            "on disk too"
        );
        // The same words again are a new habit with nothing kept.
        let _ = app.update(Message::HabitDraft("read every weekday".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        assert_eq!(
            app.habits_left(),
            2,
            "read is open again, and run is asked for"
        );
        // Edit in the note opens it on the habit's line.
        let _ = app.update(Message::HabitEdit(run));
        assert_eq!(app.selected.as_deref(), Some(id.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_habit_written_by_hand_is_given_an_id_and_keeps_its_history_when_renamed() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habit-ids");
        let _ = app.update(Message::HabitDraft("water".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        let note = app.habits_note_id().expect("note");
        // A line with no id, as an older version or a person wrote it, and a check-in under its
        // name, as an older version kept it.
        let _ = write_snapshot(&dir, Some(&note), "Habits", "- run habit:3/week\n").expect("edit");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::ShowTasks);
        let today = app.clock.today.to_string();
        app.habit_log
            .insert("run".to_owned(), std::iter::once((today, 1)).collect());
        assert_eq!(
            app.habits[0].key(),
            "run",
            "known by its name until it has an id"
        );
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        settle(&mut app);
        let id = app.habits[0].id.clone();
        assert_eq!(id.len(), 8);
        let (body, _, _) = app.task_source(&note).expect("text");
        assert_eq!(body, format!("- run habit:3/week id:{id}\n"));
        assert!(!app.habit_log.contains_key("run"), "moved to the id");
        assert_eq!(
            app.habit_log.get(&id).map(std::collections::BTreeMap::len),
            Some(1)
        );
        // Renaming it in the note keeps the history, because the id is what it is known by.
        let renamed = format!("- jog habit:3/week id:{id}\n");
        let _ = write_snapshot(&dir, Some(&note), "Habits", &renamed).expect("rename");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::ShowTasks);
        assert_eq!(app.habits[0].name, "jog");
        assert_eq!(app.habits[0].key(), id);
        assert_eq!(app.counts_of(&app.habits[0]).len(), 1);
        // A copied line keeps one habit, not two.
        let copied = format!("- jog habit:3/week id:{id}\n- jog copy habit:daily id:{id}\n");
        let _ = write_snapshot(&dir, Some(&note), "Habits", &copied).expect("copy");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::ShowTasks);
        assert_eq!(app.habits.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_thing_has_a_menu_of_what_can_be_done_with_it_and_only_what_applies() {
        use super::context::Target;
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("context-items");
        let labels = |app: &mut App, target: Target| -> Vec<String> {
            app.open_context(target);
            app.context_items()
                .into_iter()
                .map(|each| each.label)
                .collect()
        };
        // A note, pinned or not.
        let note = labels(&mut app, Target::Note("n".to_owned()));
        assert_eq!(note[1], "Pin to the top");
        assert!(note.contains(&"Delete".to_owned()));
        app.pinned = vec!["n".to_owned()];
        assert_eq!(labels(&mut app, Target::Note("n".to_owned()))[1], "Unpin");
        // A group, in view or not.
        let group = labels(&mut app, Target::Group("Novel".to_owned()));
        assert_eq!(group[0], "Show only this group");
        assert!(group.contains(&"Read as one".to_owned()));
        app.tag = Some("Novel".to_owned());
        assert_eq!(
            labels(&mut app, Target::Group("Novel".to_owned()))[0],
            "Show all notes"
        );
        // A task: open or done, and one that is not there has no menu.
        app.tasks = vec![super::TaskRow {
            note_id: "t".to_owned(),
            note_title: "Tasks".to_owned(),
            line: 0,
            done: false,
            due: None,
            priority: None,
            depth: 0,
            parent: None,
            kids: (0, 0),
            text: "call".to_owned(),
        }];
        let task = labels(
            &mut app,
            Target::Task {
                id: "t".to_owned(),
                line: 0,
            },
        );
        assert_eq!(task[0], "Check");
        assert!(task.contains(&"Add a subtask".to_owned()));
        app.tasks[0].done = true;
        let done = labels(
            &mut app,
            Target::Task {
                id: "t".to_owned(),
                line: 0,
            },
        );
        assert_eq!(done[0], "Uncheck");
        assert!(
            !done.contains(&"Add a subtask".to_owned()),
            "a done task is not given a subtask"
        );
        assert!(
            labels(
                &mut app,
                Target::Task {
                    id: "x".to_owned(),
                    line: 9
                }
            )
            .is_empty()
        );
        // A message, and the writing with and without words selected.
        assert_eq!(
            labels(&mut app, Target::Bubble("hi".to_owned(), String::new())),
            ["Copy", "Make a task"],
            "no note is open to add it to"
        );
        // A message with an id can be reacted to, and a mark already given is offered as taken back.
        let id = "ab".repeat(32);
        app.chat = vec![super::ChatBubble {
            id: id.clone(),
            reactions: vec![ambient_cli::Reaction {
                mark: "★".to_owned(),
                count: 2,
                mine: true,
            }],
            ..chat_line("hi", None)
        }];
        let menu = labels(&mut app, Target::Bubble("hi".to_owned(), id));
        assert!(menu.contains(&"React ♥".to_owned()));
        assert!(menu.contains(&"Take back ★".to_owned()));
        assert!(!menu.contains(&"React ★".to_owned()));
        drop(app.view());
        app.body.load("some words here");
        app.body.place_byte(3);
        let plain = labels(&mut app, Target::Editor);
        assert!(
            !plain.contains(&"Cut".to_owned()),
            "nothing selected, nothing to cut"
        );
        assert!(plain.contains(&"Paste".to_owned()) && plain.contains(&"Bold".to_owned()));
        assert!(plain.contains(&"Add the word to your dictionary".to_owned()));
        app.body.select_between(0, 4);
        assert!(labels(&mut app, Target::Editor).contains(&"Cut".to_owned()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_menu_is_moved_with_the_arrows_run_with_enter_and_opened_from_the_keyboard() {
        use super::context::Target;
        let _turn = one_at_a_time();
        let dir = folder("context-keys");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowChat);
        // The Menu key opens the menu for the open conversation, and nothing when none is open.
        let _ = app.update(Message::ContextKey);
        assert!(app.context.is_none());
        app.chat_id = Some("c".to_owned());
        let _ = app.update(Message::ContextKey);
        assert!(matches!(
            app.context.as_ref().map(|o| &o.target),
            Some(Target::Chat(_))
        ));
        // Arrows move the highlight and stop at the ends. Escape closes it.
        let _ = app.update(Message::PaletteMove(1));
        assert_eq!(app.context.as_ref().map(|o| o.pick), Some(1));
        let _ = app.update(Message::PaletteMove(-5));
        assert_eq!(app.context.as_ref().map(|o| o.pick), Some(0));
        let _ = app.update(Message::PaletteMove(50));
        assert_eq!(app.context.as_ref().map(|o| o.pick), Some(2), "three rows");
        assert!(app.overlay_open(), "the keys are the menu's while it is up");
        let _ = app.update(Message::CloseOverlays);
        assert!(app.context.is_none());
        // Enter runs the highlighted row: the second is Names and people, which opens the editor
        // of the names.
        let _ = app.update(Message::OpenContext(Target::Chat("c".to_owned())));
        let _ = app.update(Message::PaletteMove(1));
        let _ = app.update(Message::ContextEnter);
        assert!(app.context.is_none());
        assert_eq!(
            app.alias_editing.as_deref(),
            Some("c"),
            "Names and people opened its editor"
        );
        // Enter with no menu does nothing.
        let _ = app.update(Message::ContextEnter);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_calendar_names_each_open_task_on_its_day_by_time_and_moves_by_month_and_week() {
        use super::calendar::CalMode;
        use super::dates::Date;
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("calendar-days");
        let day = |y, m, d| Date::new(y, m, d).expect("a day");
        // Friday 2026-11-20 is today. Tasks on the 20th at two times and none, one on the 24th,
        // one done, one with no day.
        add(&mut app, "later 2026-11-20 15:00");
        add(&mut app, "earlier 2026-11-20 09:00");
        add(&mut app, "whenever 2026-11-20");
        add(&mut app, "dentist 2026-11-24");
        add(&mut app, "no day at all");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Calendar));
        let by_day = app.tasks_by_day(day(2026, 11, 1), day(2026, 11, 30));
        let names = |on: Date| -> Vec<String> {
            by_day
                .get(&on)
                .map(|tasks| {
                    tasks
                        .iter()
                        .map(|task| super::markdown::task_words(&task.text))
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(
            names(day(2026, 11, 20)),
            ["earlier", "later", "whenever"],
            "by time, then none"
        );
        assert_eq!(names(day(2026, 11, 24)), ["dentist"]);
        assert!(
            by_day
                .values()
                .all(|tasks| tasks.iter().all(|task| !task.done))
        );
        assert!(
            app.tasks_by_day(day(2026, 12, 1), day(2026, 12, 31))
                .is_empty(),
            "other months"
        );
        let _ = app.update(Message::CalMode(CalMode::Month));
        drop(app.view());
        // A month moves by a month, from the chosen day, to the end of a shorter one.
        assert_eq!(app.cal_on(), day(2026, 11, 20));
        assert_eq!(app.cal_title(), "November 2026");
        let _ = app.update(Message::CalShift(1));
        assert_eq!(app.cal_on(), day(2026, 12, 20));
        let _ = app.update(Message::CalShift(1));
        assert_eq!(
            (app.cal_on().year, app.cal_on().month),
            (2027, 1),
            "over the year"
        );
        let _ = app.update(Message::CalPick(day(2027, 1, 31)));
        let _ = app.update(Message::CalShift(1));
        assert_eq!(app.cal_on(), day(2027, 2, 28), "February is shorter");
        // A week moves by seven days, and says which days.
        let _ = app.update(Message::CalToday);
        assert_eq!(app.cal_on(), day(2026, 11, 20));
        let _ = app.update(Message::CalMode(CalMode::Week));
        assert_eq!(app.cal_title(), "Nov 15 – 21, 2026", "Sunday first");
        let _ = app.update(Message::CalShift(1));
        assert_eq!(app.cal_title(), "Nov 22 – 28, 2026");
        app.week_monday = true;
        let _ = app.update(Message::CalPick(day(2026, 11, 30)));
        assert_eq!(app.cal_title(), "Nov 30 – Dec 6, 2026", "over a month");
        drop(app.view());
        let _ = app.update(Message::CalMode(CalMode::Month));
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn overlapping_blocks_share_a_row_in_lanes_and_the_rest_keep_all_of_it() {
        use super::calendar::lane_layout;
        // Two apart: each has the whole width. Two that overlap: side by side, then a lone one.
        assert_eq!(lane_layout(&[(0, 30), (60, 90)]), [(0, 1), (0, 1)]);
        assert_eq!(
            lane_layout(&[(60, 90), (75, 105), (200, 230)]),
            [(0, 2), (1, 2), (0, 1)]
        );
        // A chain: the third is free of the first, so it takes the first's lane.
        assert_eq!(
            lane_layout(&[(0, 60), (30, 90), (60, 120)]),
            [(0, 2), (1, 2), (0, 2)]
        );
        assert!(lane_layout(&[]).is_empty());
    }

    #[test]
    fn a_press_below_the_all_day_things_opens_a_card_that_adds_a_task_with_no_time() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("calendar-all-day");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Calendar));
        let day = super::dates::Date::new(2026, 11, 25).expect("a day");
        let _ = app.update(Message::CalSlot { day, minutes: None });
        assert!(app.cal_pop && app.cal_slot.is_none());
        drop(app.view());
        assert!(app.modal().is_some(), "the card is a modal");
        // The day and the time can be changed in the card.
        let _ = app.update(Message::CalPopDay(1));
        assert_eq!(app.cal_on().day, 26);
        let _ = app.update(Message::CalPopTime(Some(9 * 60)));
        let _ = app.update(Message::CalPopTime(None));
        let _ = app.update(Message::CalDraft("send the invoice".to_owned()));
        let _ = app.update(Message::CalAdd);
        settle(&mut app);
        let task = app
            .tasks
            .iter()
            .find(|task| task.text.contains("send the invoice"))
            .expect("added");
        let due = task.due.expect("it has a day");
        assert_eq!(due.date.day, 26);
        assert!(due.time.is_none(), "all day has no time");
        assert!(!app.cal_pop);
        // Escape closes it without adding.
        let _ = app.update(Message::CalSlot { day, minutes: None });
        let _ = app.update(Message::CloseOverlays);
        assert!(!app.cal_pop);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_calendar_opens_on_a_week_and_a_pressed_hour_is_the_time_of_a_task_added() {
        use super::calendar::CalMode;
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("calendar-slot");
        assert_eq!(app.cal_mode, CalMode::Week, "the week is the first view");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Calendar));
        assert_eq!(app.task_mode, super::TaskMode::Calendar);
        let day = super::dates::Date::new(2026, 11, 25).expect("a day");
        let _ = app.update(Message::CalSlot {
            day,
            minutes: Some(15 * 60),
        });
        assert!(app.cal_pop, "the card is up");
        assert_eq!(app.cal_on(), day);
        assert_eq!(app.cal_slot, Some(15 * 60));
        let _ = app.update(Message::CalDraft("water the plants".to_owned()));
        let _ = app.update(Message::CalAdd);
        settle(&mut app);
        assert!(app.cal_draft.is_empty(), "added");
        assert!(app.cal_slot.is_none(), "the hour is used once");
        assert!(!app.cal_pop, "the card closes when the task is added");
        let task = app
            .tasks
            .iter()
            .find(|task| task.text.contains("water the plants"))
            .expect("the task");
        let due = task.due.expect("a day");
        assert_eq!(due.date, day);
        assert_eq!(due.time.map(|time| (time.hour, time.minute)), Some((15, 0)));
        // The week, the day and the month all draw, and the mini calendar moves a month apart
        // from the page.
        for mode in [CalMode::Day, CalMode::Week, CalMode::Month] {
            let _ = app.update(Message::CalMode(mode));
            drop(app.view());
        }
        let _ = app.update(Message::CalMiniShift(1));
        assert_eq!(app.cal_mini, Some((2026, 12)));
        assert_eq!(app.cal_on(), day, "the page stays where it was");
        let _ = app.update(Message::CalPick(day));
        assert!(app.cal_mini.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_task_added_under_the_calendar_goes_on_the_chosen_day_and_keeps_a_time_typed_in_it() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("calendar-add");
        let day = super::dates::Date::new(2026, 11, 25).expect("a day");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Calendar));
        let _ = app.update(Message::CalPick(day));
        // Nothing typed adds nothing.
        let _ = app.update(Message::CalAdd);
        assert!(app.tasks.is_empty());
        // The day is the chosen one, even if the words name another. The time is kept.
        let _ = app.update(Message::CalDraft("call the vet tomorrow 3pm".to_owned()));
        let _ = app.update(Message::CalAdd);
        settle(&mut app);
        assert!(app.cal_draft.is_empty(), "cleared");
        assert_eq!(app.tasks.len(), 1);
        let due = app.tasks[0].due.expect("a day");
        assert_eq!(due.date, day);
        assert_eq!(due.time.map(|time| (time.hour, time.minute)), Some((15, 0)));
        assert!(!super::markdown::task_words(&app.tasks[0].text).contains("tomorrow 3pm"));
        // The add field used by the Tasks tab was left as it was.
        assert!(app.task_draft.is_empty());
        let (timed, anytime) = app.day_items_on(day);
        assert_eq!((timed.len(), anytime.len()), (1, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_habit_is_on_the_days_it_is_asked_for_and_not_the_others() {
        use super::habit_view::DayItem;
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("calendar-habits");
        app.habits = vec![super::habits::Habit {
            name: "stretch".to_owned(),
            schedule: super::habits::Schedule::Days(0b010_1010),
            target: 1,
            at: Some(8 * 60),
            id: String::new(),
            line: 0,
        }];
        // Monday, Wednesday, Friday. The 23rd is a Monday and the 24th is a Tuesday.
        let on = |app: &App, d: u32| {
            let day = super::dates::Date::new(2026, 11, d).expect("a day");
            let (timed, anytime) = app.day_items_on(day);
            timed
                .iter()
                .map(|(_, item)| item)
                .chain(anytime.iter())
                .filter(|item| matches!(item, DayItem::Habit(_)))
                .count()
        };
        assert_eq!(on(&app, 23), 1);
        assert_eq!(on(&app, 24), 0);
        assert_eq!(on(&app, 20), 1, "today, a Friday");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Calendar));
        let _ = app.update(Message::CalPick(
            super::dates::Date::new(2026, 11, 23).expect("a day"),
        ));
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_palette_opens_the_calendar_from_any_tab() {
        let _turn = one_at_a_time();
        let dir = folder("calendar-palette");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowNotes);
        app.palette = Some("calendar".to_owned());
        let at = app
            .palette_rows()
            .iter()
            .position(|row| row.label == "Calendar")
            .expect("a row");
        let _ = app.palette_run(at);
        assert_eq!(app.screen, super::Screen::Tasks);
        assert_eq!(app.task_mode, super::TaskMode::Calendar);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_day_puts_tasks_and_habits_in_the_order_of_the_clock() {
        use super::habit_view::DayItem;
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("day-plan");
        let today = app.clock.today.to_string();
        let task = |line: usize, words: &str, due: &str| super::TaskRow {
            note_id: "t".to_owned(),
            note_title: "Tasks".to_owned(),
            line,
            done: false,
            due: super::due::Due::of(due),
            priority: None,
            depth: 0,
            parent: None,
            kids: (0, 0),
            text: format!("{words} {due}"),
        };
        app.tasks = vec![
            task(0, "call", &format!("{today} 15:00")),
            task(1, "email", &format!("{today} 09:00")),
            task(2, "tidy", &today),
            task(3, "later", "2099-01-01"),
        ];
        let habit = |name: &str, at: Option<u32>| super::habits::Habit {
            name: name.to_owned(),
            schedule: super::habits::Schedule::DAILY,
            target: 1,
            at,
            id: String::new(),
            line: 0,
        };
        app.habits = vec![
            habit("stretch", Some(7 * 60 + 30)),
            habit("read", Some(9 * 60)),
            habit("water", None),
        ];
        let _ = app.update(Message::Chain(vec![
            Message::ShowTaskMode(super::TaskMode::Calendar),
            Message::CalMode(super::calendar::CalMode::Day),
        ]));
        let (timed, anytime) = app.day_items_on(app.clock.today);
        let name = |item: &DayItem<'_>| match item {
            DayItem::Task(task) => task.text.split_whitespace().next().unwrap_or("").to_owned(),
            DayItem::Habit(habit) => habit.name.clone(),
        };
        let order: Vec<String> = timed.iter().map(|(_, item)| name(item)).collect();
        assert_eq!(
            order,
            ["stretch", "read", "email", "call"],
            "a habit first at one minute"
        );
        let any: Vec<String> = anytime.iter().map(name).collect();
        assert_eq!(
            any,
            ["tidy", "water"],
            "a task with a day and no time, and a habit with none"
        );
        // The task for another day is not in it.
        assert!(!order.iter().chain(&any).any(|each| each == "later"));
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_ins_of_habits_that_are_gone_are_offered_for_erasing_and_only_then_erased() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habit-orphans");
        // With no Habits note there is nothing to compare with, so nothing is called orphaned.
        app.habit_log.insert(
            "old".to_owned(),
            std::iter::once(("2026-11-01".to_owned(), 1)).collect(),
        );
        assert!(app.orphan_checkins().is_empty());
        let _ = app.update(Message::HabitDraft("read".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        assert_eq!(app.orphan_checkins(), ["old"]);
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        drop(app.view());
        let _ = app.update(Message::HabitEraseOrphans);
        assert!(app.orphan_checkins().is_empty());
        assert!(!app.habit_log.contains_key("old"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_group_is_exported_in_its_order_as_markdown_or_a_page_and_so_is_a_note() {
        let _turn = one_at_a_time();
        let dir = folder("export-group");
        let mut app = open_app(&dir);
        wide(&mut app);
        let tagged = |words: &str, tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            ambient_cli::join_note_tags(words, &tags)
        };
        let (a, _) =
            write_snapshot(&dir, None, "Alpha", &tagged("first words", &["Book"])).expect("note");
        let (b, _) = write_snapshot(
            &dir,
            None,
            "Beta",
            &tagged("# Inside\nsecond words", &["Book/Part 1"]),
        )
        .expect("note");
        let (c, _) = write_snapshot(
            &dir,
            None,
            "Gamma",
            &tagged("third <b>words</b>", &["Book"]),
        )
        .expect("note");
        let _ = write_snapshot(&dir, None, "Other", &tagged("not in it", &["Elsewhere"]))
            .expect("note");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        // Nothing in view: nothing happens. In view, the order set by hand is the order written.
        let _ = app.update(Message::ExportGroup(super::export::Kind::Markdown));
        assert!(!dir.join("export").exists());
        let _ = app.update(Message::PickTag(Some("book".to_owned())));
        app.orders.insert("book".to_owned(), vec![c, a, b]);
        let _ = app.update(Message::ExportGroup(super::export::Kind::Markdown));
        let text = std::fs::read_to_string(dir.join("export/Book.md")).expect("markdown");
        let at = |word: &str| text.find(word).unwrap_or(usize::MAX);
        assert!(
            at("Gamma") < at("Alpha") && at("Alpha") < at("Beta"),
            "{text}"
        );
        assert!(text.starts_with("# Book\n\n## Gamma"), "{text}");
        assert!(
            !text.contains("not in it") && !text.contains("%%ambient"),
            "{text}"
        );
        let _ = app.update(Message::ExportGroup(super::export::Kind::Page));
        let page = std::fs::read_to_string(dir.join("export/Book.html")).expect("page");
        assert!(
            page.contains("third &lt;b&gt;words&lt;/b&gt;"),
            "escaped: {page}"
        );
        assert!(page.contains("<h3>Inside</h3>"));
        assert!(app.message.contains("Save as PDF"), "{}", app.message);
        // The open note, as it is in the window now, edits not yet saved included.
        let _ = app.update(Message::NewNote);
        let _ = app.update(Message::TitleChanged("My Plan".to_owned()));
        let _ = app.update(Message::ExportNote(super::export::Kind::Markdown));
        let note = std::fs::read_to_string(dir.join("export/My-Plan.md")).expect("note");
        assert_eq!(note, "# My Plan\n");
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_pasted_into_a_note_is_kept_and_cited_on_a_line_of_its_own() {
        let _turn = one_at_a_time();
        let dir = folder("paste-picture");
        let mut app = open_app(&dir);
        wide(&mut app);
        let png: Vec<u8> = b"\x89PNG\r\n\x1a\nthe picture".to_vec();
        app.body.load("first line");
        app.body.place(iced::widget::text_editor::Cursor {
            position: iced::widget::text_editor::Position {
                line: 0,
                column: 10,
            },
            selection: None,
        });
        let _ = app.update(Message::PastedImage(Some(png.clone())));
        let text = app.body.text();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("first line"));
        let cite = lines.next().expect("the picture is on its own line");
        assert!(cite.starts_with("![screenshot](note-files/"), "{text}");
        let name = cite
            .trim_start_matches("![screenshot](")
            .trim_end_matches(')');
        assert_eq!(std::fs::read(dir.join(name)).expect("kept"), png);
        assert!(
            app.message.contains("Pasted the picture"),
            "{}",
            app.message
        );
        // At the start of a line it goes there, with no blank line before it.
        app.body.load("");
        let _ = app.update(Message::PastedImage(Some(png)));
        assert!(
            app.body.text().starts_with("![screenshot]"),
            "{}",
            app.body.text()
        );
        // A clipboard with no picture, or bytes that are not one, change nothing.
        let before = app.body.text();
        let _ = app.update(Message::PastedImage(None));
        let _ = app.update(Message::PastedImage(Some(b"not a picture".to_vec())));
        assert_eq!(app.body.text(), before);
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tab_and_enter_move_through_a_table_and_the_columns_are_lined_up_on_request() {
        let _turn = one_at_a_time();
        let dir = folder("table-keys");
        let mut app = open_app(&dir);
        wide(&mut app);
        let put = |app: &mut App, text: &str, line: usize, column: usize| {
            app.body.load(text);
            app.body.place(iced::widget::text_editor::Cursor {
                position: iced::widget::text_editor::Position { line, column },
                selection: None,
            });
        };
        let table = "| name | qty |\n| --- | --- |\n| apple | 3 |";
        // Tab in a table is the next cell, and the table is lined up on the way.
        put(&mut app, table, 0, 3);
        let _ = app.update(Message::ShiftItems { back: false });
        assert_eq!(
            app.body.text().lines().next(),
            Some("| name  | qty |"),
            "{}",
            app.body.text()
        );
        assert_eq!(app.body.cursor().position.line, 0);
        // From the last cell, on to a new row.
        put(&mut app, table, 2, 12);
        let _ = app.update(Message::ShiftItems { back: false });
        assert_eq!(app.body.text().lines().count(), 4, "{}", app.body.text());
        assert_eq!(app.body.cursor().position.line, 3);
        // Shift and Tab goes back.
        put(&mut app, table, 2, 3);
        let _ = app.update(Message::ShiftItems { back: true });
        assert_eq!(
            app.body.cursor().position.line,
            0,
            "over the dashes, to the head"
        );
        // Enter is a new row under this one, and from an empty row it is the way out.
        put(&mut app, table, 2, 4);
        let _ = app.update(Message::BodyEdited(
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Enter),
        ));
        assert_eq!(app.body.text().lines().count(), 4, "{}", app.body.text());
        assert_eq!(app.body.cursor().position.line, 3);
        let _ = app.update(Message::BodyEdited(
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Enter),
        ));
        let after = app.body.text();
        assert_eq!(
            after.split('\n').count(),
            4,
            "the empty row became the blank line: {after:?}"
        );
        assert_eq!(after.split('\n').next_back(), Some(""));
        // The palette offers the table actions only in a table, and Tab elsewhere is a list item.
        put(&mut app, table, 2, 3);
        let _ = app.update(Message::PaletteOpen);
        let _ = app.update(Message::PaletteQuery("table".to_owned()));
        assert_eq!(app.palette_rows().len(), 5);
        let _ = app.update(Message::CloseOverlays);
        let _ = app.update(Message::TableOp(super::table::Op::AddColumn));
        assert_eq!(
            app.body.text().lines().next(),
            Some("| name  |     | qty |"),
            "{}",
            app.body.text()
        );
        put(&mut app, "- item\n- another", 1, 3);
        let _ = app.update(Message::PaletteOpen);
        let _ = app.update(Message::PaletteQuery("table".to_owned()));
        assert!(app.palette_rows().is_empty());
        let _ = app.update(Message::CloseOverlays);
        let _ = app.update(Message::ShiftItems { back: false });
        assert!(
            app.body.text().contains("  - another"),
            "{}",
            app.body.text()
        );
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_writing_page_looks_as_the_settings_say_and_the_choice_is_kept() {
        use super::{WritingPick, profile};
        let _turn = one_at_a_time();
        let dir = folder("writing-look");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowSettings);
        drop(app.view());
        let before = app.writing_column();
        let _ = app.update(Message::PickWriting(WritingPick::Width(
            profile::WriteWidth::Narrow,
        )));
        assert!(app.writing_column() < before, "a narrower line");
        let _ = app.update(Message::PickWriting(WritingPick::Width(
            profile::WriteWidth::Wide,
        )));
        assert!(app.writing_column() > before, "a wider one");
        let _ = app.update(Message::PickWriting(WritingPick::Size(
            profile::WriteSize::Largest,
        )));
        let _ = app.update(Message::PickWriting(WritingPick::Font(
            profile::WriteFont::Serif,
        )));
        let _ = app.update(Message::PickWriting(WritingPick::Density(
            profile::Density::Compact,
        )));
        assert_eq!(app.writing.size, profile::WriteSize::Largest);
        drop(app.view());
        let _ = app.update(Message::ShowNotes);
        drop(app.view());
        // It is in the settings file, and a new window on the folder is set the same way.
        let kept = profile::load_profile(&dir).writing;
        assert_eq!(kept, app.writing);
        let (again, _) = App::at(dir.clone());
        assert_eq!(again.writing, kept);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn where_the_window_is_is_kept_after_it_stops_and_not_for_a_window_with_no_size() {
        use super::{Wake, profile};
        let _turn = one_at_a_time();
        let dir = folder("window-kept");
        let mut app = open_app(&dir);
        let _ = app.update(Message::Resized(iced::Size::new(1010.0, 640.0)));
        let _ = app.update(Message::Moved(iced::Point::new(30.0, 50.0)));
        assert!(app.win_armed);
        assert!(
            profile::load_window(&dir).is_none(),
            "nothing is written while it moves"
        );
        // A wake from an earlier time is not this one.
        let stale = app.win_token.wrapping_sub(1);
        let _ = app.update(Message::Woke(Wake::Window(stale)));
        assert!(app.win_armed && profile::load_window(&dir).is_none());
        let _ = app.update(Message::Woke(Wake::Window(app.win_token)));
        assert!(!app.win_armed);
        let place = profile::load_window(&dir).expect("kept");
        assert_eq!(
            (place.width, place.height, place.at),
            (1010.0, 640.0, Some((30.0, 50.0)))
        );
        // Moving again arms it again, and a window of no size is not written over it.
        let _ = app.update(Message::Moved(iced::Point::new(70.0, 90.0)));
        assert!(app.win_armed);
        let _ = app.update(Message::Resized(iced::Size::new(0.0, 0.0)));
        let _ = app.update(Message::Woke(Wake::Window(app.win_token)));
        assert_eq!(profile::load_window(&dir).map(|p| p.width), Some(1010.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_backup_plan_is_chosen_kept_and_the_custom_number_is_held_to_what_makes_sense() {
        use super::backups::{Every, Plan};
        let _turn = one_at_a_time();
        let dir = folder("backup-plan");
        let mut app = open_app(&dir);
        wide(&mut app);
        assert_eq!(
            app.backup_plan,
            Plan::BY_HAND,
            "an old notebook has not chosen"
        );
        let _ = app.update(Message::ShowSettings);
        drop(app.view());
        let _ = app.update(Message::PickBackupAuto(true));
        let _ = app.update(Message::PickBackupEvery(Every::Monthly));
        let _ = app.update(Message::PickBackupKeep(10));
        drop(app.view());
        assert_eq!(
            super::profile::load_profile(&dir).backup_plan,
            Plan {
                auto: true,
                every: Every::Monthly,
                keep: 10,
                sealed: false,
            }
        );
        // Custom takes digits only, and a number is held between one and ninety-nine.
        let _ = app.update(Message::BackupKeepCustom);
        assert!(app.keep_custom);
        drop(app.view());
        let _ = app.update(Message::BackupKeepText("7x".to_owned()));
        assert_eq!((app.keep_draft.as_str(), app.backup_plan.keep), ("7", 7));
        let _ = app.update(Message::BackupKeepText("0".to_owned()));
        assert_eq!(app.backup_plan.keep, 1);
        let _ = app.update(Message::BackupKeepText(String::new()));
        assert_eq!(app.backup_plan.keep, 1, "an empty field changes nothing");
        let _ = app.update(Message::BackupKeepText("987".to_owned()));
        assert_eq!((app.keep_draft.as_str(), app.backup_plan.keep), ("98", 98));
        // A preset puts the custom field away.
        let _ = app.update(Message::PickBackupKeep(5));
        assert!(!app.keep_custom && app.backup_plan.keep == 5);
        // A new window on the folder has the same plan, and a custom number is shown as custom.
        let _ = app.update(Message::BackupKeepText("3".to_owned()));
        let (again, _) = App::at(dir.clone());
        assert_eq!(again.backup_plan.keep, 3);
        assert!(again.keep_custom);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_automatic_backup_starts_only_when_due_and_free_and_a_failure_waits_for_a_decision() {
        use super::backups::{Every, Plan};
        let _turn = one_at_a_time();
        let dir = folder("backup-auto");
        let mut app = open_app(&dir);
        wide(&mut app);
        let place = dir.with_file_name(format!(
            "{}-copies",
            dir.file_name().and_then(|n| n.to_str()).unwrap_or("x")
        ));
        let _ = std::fs::remove_dir_all(&place);
        let _ = app.update(Message::BackupTo(place.display().to_string()));
        app.catalog = vec![summary("a", &[])];
        // By hand, nothing is due. Automatic and weekly, with something to keep and never done, it is.
        let _ = app.update(Message::BackupCheck);
        assert!(!app.backup_busy, "by hand");
        let _ = app.update(Message::PickBackupAuto(true));
        let _ = app.update(Message::PickBackupEvery(Every::Weekly));
        app.catalog.clear();
        let _ = app.update(Message::BackupCheck);
        assert!(!app.backup_busy, "an empty notebook has nothing to keep");
        app.catalog = vec![summary("a", &[])];
        app.title_text = "unsaved".to_owned();
        let _ = app.update(Message::BackupCheck);
        assert!(!app.backup_busy, "a note being typed is not interrupted");
        app.title_text.clear();
        let _ = app.update(Message::BackupCheck);
        assert!(app.backup_busy && app.backup_auto_run, "due, and free");
        assert!(app.message.is_empty(), "it makes no noise: {}", app.message);
        // It works: the time is kept, and the program asks for no more until a week has gone by.
        let report = super::make_backup(&app.dir, &place, "aerodash-2026-11-01-0900", 5, false);
        let _ = app.update(Message::BackedUp(report));
        assert!(!app.backup_busy && app.backup_at > 0 && app.backup_problem.is_empty());
        let _ = app.update(Message::BackupCheck);
        assert!(!app.backup_busy, "not due again");
        // A failure of the automatic kind is kept, in words, and nothing more is tried.
        app.backup_at = 0;
        let _ = app.update(Message::BackupCheck);
        assert!(app.backup_busy);
        let _ = app.update(Message::BackedUp(Err("The drive is not there.".to_owned())));
        assert_eq!(app.backup_problem, "The drive is not there.");
        assert!(!app.backup_busy && app.backup_at == 0);
        assert_eq!(
            super::profile::load_profile(&dir).backup_problem,
            "The drive is not there.",
            "it survives a restart"
        );
        let (again, _) = App::at(dir.clone());
        assert_eq!(again.backup_problem, "The drive is not there.");
        let _ = app.update(Message::BackupCheck);
        assert!(!app.backup_busy, "paused until the person decides");
        // The window still works, with the notice over a corner of it.
        for show in [
            Message::ShowNotes,
            Message::ShowTasks,
            Message::ShowChat,
            Message::ShowSettings,
        ] {
            let _ = app.update(show);
            drop(app.view());
        }
        assert!(app.backup_notice().is_some());
        // Three ways out. Try again starts one, and a success ends the problem.
        let _ = app.update(Message::BackupTryAgain);
        assert!(app.backup_problem.is_empty() && app.backup_busy && app.backup_auto_run);
        let _ = app.update(Message::BackedUp(Err("Still not there.".to_owned())));
        assert_eq!(app.backup_problem, "Still not there.");
        let _ = app.update(Message::BackupFolderChosen(Err(
            "No file chosen.".to_owned()
        )));
        assert_eq!(
            app.backup_problem, "Still not there.",
            "a closed dialog decides nothing"
        );
        let _ = app.update(Message::BackupFolderChosen(Ok(place.join("elsewhere"))));
        assert!(
            app.backup_problem.is_empty() && app.backup_busy,
            "a new place is tried at once"
        );
        assert_eq!(app.backup_to, place.join("elsewhere").display().to_string());
        let _ = app.update(Message::BackedUp(Err("No room.".to_owned())));
        let _ = app.update(Message::BackupUseManual);
        assert!(app.backup_problem.is_empty() && !app.backup_plan.auto);
        assert!(!super::profile::load_profile(&dir).backup_plan.auto);
        let _ = app.update(Message::BackupCheck);
        assert!(!app.backup_busy);
        assert!(app.backup_notice().is_none());
        // A copy the person made by hand also ends a problem that was waiting.
        app.backup_problem = "Old trouble.".to_owned();
        let report = super::make_backup(&app.dir, &place, "aerodash-2026-11-02-0900", 5, false);
        let _ = app.update(Message::BackedUp(report));
        assert!(app.backup_problem.is_empty());
        let _ = (Plan::BY_HAND, std::fs::remove_dir_all(&place));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_clears_the_oldest_copies_to_keep_the_last_few_and_only_its_own() {
        let _turn = one_at_a_time();
        let dir = folder("backup-keep");
        let _app = open_app(&dir);
        let place = dir.with_file_name(format!(
            "{}-keep",
            dir.file_name().and_then(|n| n.to_str()).unwrap_or("x")
        ));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(place.join("my photos")).expect("dir");
        let mut last = None;
        for (at, stamp) in [
            "2026-11-01-0900",
            "2026-11-08-0900",
            "2026-11-15-0900",
            "2026-11-22-0900",
        ]
        .iter()
        .enumerate()
        {
            let report = super::make_backup(&dir, &place, &format!("aerodash-{stamp}"), 2, false)
                .expect("made");
            assert_eq!(report.removed, usize::from(at >= 2), "{at}");
            assert!(report.clear_failed.is_none());
            last = Some(report);
        }
        let mut left: Vec<String> = std::fs::read_dir(&place)
            .expect("dir")
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "aerodash-2026-11-15-0900",
                "aerodash-2026-11-22-0900",
                "my photos"
            ]
        );
        // The message says what was cleared.
        let mut app = open_app(&folder("backup-keep-msg"));
        app.backup_plan.keep = 2;
        let _ = app.update(Message::BackedUp(last.ok_or_else(|| "none".to_owned())));
        assert!(
            app.message
                .contains("Cleared 1 older copy to keep the last 2"),
            "{}",
            app.message
        );
        let _ = std::fs::remove_dir_all(&place);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_welcome_asks_how_to_back_up_with_the_recommended_choices_and_can_be_declined() {
        use super::backups::{Every, Plan};
        let _turn = one_at_a_time();
        let dir = folder("backup-welcome");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.welcome = Some(super::WelcomeStep::Phrase);
        app.recovery_phrase = "one two three".to_owned();
        let _ = app.update(Message::WelcomeStored);
        assert_eq!(app.welcome, Some(super::WelcomeStep::Backup));
        assert_eq!(
            app.backup_plan,
            Plan {
                auto: true,
                every: Every::Weekly,
                keep: 5,
                sealed: false,
            }
        );
        drop(app.view());
        let _ = app.update(Message::PickBackupEvery(Every::Daily));
        let _ = app.update(Message::WelcomeBackupDone);
        assert_eq!(app.welcome, Some(super::WelcomeStep::Guide));
        assert_eq!(
            super::profile::load_profile(&dir).backup_plan.every,
            Every::Daily
        );
        drop(app.view());
        // Or by hand instead.
        app.welcome = Some(super::WelcomeStep::Phrase);
        let _ = app.update(Message::WelcomeStored);
        let _ = app.update(Message::BackupUseManualWelcome);
        assert!(!app.backup_plan.auto);
        assert_eq!(app.welcome, Some(super::WelcomeStep::Guide));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_status_controls_are_at_the_bottom_of_the_left_panel_and_settings_clears_the_tabs() {
        let _turn = one_at_a_time();
        let dir = folder("status-controls");
        let mut app = open_app(&dir);
        wide(&mut app);
        drop(app.view());
        // The three tabs show where the person is, until Settings is the thing open.
        let tab_on = |app: &App| {
            (
                app.screen == super::Screen::Notes && app.sheet != super::Sheet::Settings,
                app.sheet == super::Sheet::Settings,
            )
        };
        assert_eq!(tab_on(&app), (true, false), "Notes is the active tab");
        let _ = app.update(Message::ShowSettings);
        assert_eq!(
            tab_on(&app),
            (false, true),
            "with Settings open no tab is active"
        );
        drop(app.view());
        // A tab press leaves Settings and is active again.
        let _ = app.update(Message::ShowNotes);
        assert_eq!(tab_on(&app), (true, false));
        // The globe still opens its card, now from the left panel, and a hidden panel brings the
        // controls back to the top bar.
        let _ = app.update(Message::ToggleSyncPop);
        assert!(app.sync_open);
        drop(app.view());
        let _ = app.update(Message::ToggleSyncPop);
        app.show_list = false;
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_plus_in_the_message_box_is_a_menu_to_add_a_file_or_cite_a_note() {
        let _turn = one_at_a_time();
        let dir = folder("add-menu");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![summary("a", &[]), summary("b", &[])];
        let _ = app.update(Message::ShowChat);
        drop(app.view());
        assert!(!app.add_menu_open);
        // The plus opens a menu with two things in it, and pressing it again closes it.
        let _ = app.update(Message::ToggleAddMenu);
        assert!(app.add_menu_open && !app.cite_open);
        drop(app.view());
        let _ = app.update(Message::ToggleAddMenu);
        assert!(!app.add_menu_open);
        // Cite a note shows the notes in the same menu, with a way back to the two things.
        let _ = app.update(Message::ToggleAddMenu);
        let _ = app.update(Message::AddMenuCite);
        assert!(app.add_menu_open && app.cite_open);
        drop(app.view());
        let _ = app.update(Message::AddMenuBack);
        assert!(app.add_menu_open && !app.cite_open);
        let _ = app.update(Message::AddMenuCite);
        // Picking a note cites it and closes the menu.
        let _ = app.update(Message::PickChatCite("a".to_owned()));
        assert!(!app.add_menu_open && !app.cite_open);
        assert_eq!(app.chat_cite.as_ref().map(|(id, _)| id.as_str()), Some("a"));
        drop(app.view());
        // Add a file closes the menu and goes to the chooser.
        let _ = app.update(Message::ToggleAddMenu);
        let _ = app.update(Message::AddMenuFile);
        assert!(!app.add_menu_open && !app.cite_open);
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_right_panel_is_there_on_every_tab_and_a_pressed_task_opens_it_with_its_details() {
        use super::taskmeta::Priority;
        use super::{DueTo, Screen};
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("task-panel");
        add(&mut app, "call vet tomorrow !2");
        add(&mut app, "pay rent");
        let vet = app
            .tasks
            .iter()
            .find(|t| t.text.starts_with("call vet"))
            .map(|t| (t.note_id.clone(), t.line))
            .expect("task");
        // The room for a panel is the same on the three tabs.
        for screen in [Screen::Notes, Screen::Tasks, Screen::Chat] {
            app.screen = screen;
            assert!(app.context_room(), "{screen:?}");
            drop(app.view());
        }
        app.screen = Screen::Tasks;
        // With nothing picked the panel says where the tasks stand.
        app.task_pick = None;
        assert!(app.picked_task().is_none());
        drop(app.view());
        // A press on a row picks it and opens the panel, even if it was shut.
        app.show_context = false;
        let _ = app.update(Message::PickTaskRow {
            id: vet.0.clone(),
            line: vet.1,
        });
        assert!(app.show_context && app.picked_task().is_some());
        drop(app.view());
        // The words change in the panel, and the priority and day stay.
        let _ = app.update(Message::PanelTaskWords("ring the vet".to_owned()));
        let _ = app.update(Message::PanelTaskCommit);
        settle(&mut app);
        let task = app.picked_task().expect("still picked");
        assert_eq!(super::markdown::task_words(&task.text), "ring the vet");
        assert_eq!(task.priority, Some(Priority::Two));
        assert!(task.due.is_some());
        // A blank task is refused and changes nothing.
        let _ = app.update(Message::PanelTaskWords("  ".to_owned()));
        let _ = app.update(Message::PanelTaskCommit);
        assert!(app.message.contains("Write the task"), "{}", app.message);
        // Priority is set to what was pressed, not stepped.
        let _ = app.update(Message::SetTaskPriority {
            id: vet.0.clone(),
            line: vet.1,
            priority: Some(Priority::One),
        });
        settle(&mut app);
        assert_eq!(
            app.picked_task().and_then(|t| t.priority),
            Some(Priority::One)
        );
        let _ = app.update(Message::SetTaskPriority {
            id: vet.0.clone(),
            line: vet.1,
            priority: None,
        });
        settle(&mut app);
        assert_eq!(app.picked_task().and_then(|t| t.priority), None);
        // The day: today, next week, and none.
        for (to, want) in [
            (DueTo::Today, Some("2026-11-20")),
            (DueTo::NextWeek, Some("2026-11-23")),
            (DueTo::Clear, None),
        ] {
            let _ = app.update(Message::SetTaskDue {
                id: vet.0.clone(),
                line: vet.1,
                to,
            });
            settle(&mut app);
            let got = app
                .picked_task()
                .and_then(|t| t.due)
                .map(|d| d.date.to_string());
            assert_eq!(got.as_deref(), want, "{to:?}");
        }
        drop(app.view());
        // A subtask typed in the panel goes under the picked task.
        let _ = app.update(Message::SubtaskText("book the visit".to_owned()));
        let _ = app.update(Message::SubtaskAdd);
        settle(&mut app);
        let kids = app
            .tasks
            .iter()
            .filter(|t| t.parent == Some(vet.1) && t.note_id == vet.0)
            .count();
        assert_eq!(kids, 1);
        drop(app.view());
        // The arrow keys move the pick, and the panel follows it.
        let _ = app.update(Message::PickTask { down: true });
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_habit_opens_its_month_in_the_right_panel_and_not_inside_the_list() {
        let _turn = one_at_a_time();
        let (mut app, dir) = on_tasks("habit-panel");
        let _ = app.update(Message::ShowTaskMode(super::TaskMode::Habits));
        let _ = app.update(Message::HabitDraft("meditate".to_owned()));
        let _ = app.update(Message::HabitAdd);
        settle(&mut app);
        drop(app.view());
        app.show_context = false;
        let _ = app.update(Message::HabitOpen("meditate".to_owned()));
        assert!(app.show_context, "the month is in the panel, so it opens");
        assert_eq!(app.habit_open.as_deref(), Some("meditate"));
        drop(app.view());
        let _ = app.update(Message::HabitMonth(-1));
        drop(app.view());
        let _ = app.update(Message::HabitOpen("meditate".to_owned()));
        assert!(app.habit_open.is_none());
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_conversation_panel_holds_the_name_the_people_and_what_was_shared() {
        let _turn = one_at_a_time();
        let dir = folder("chat-panel");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.catalog = vec![summary("n1", &[])];
        app.chats = vec![
            ambient_cli::ConversationSummary {
                id: "one".to_owned(),
                label: "Key 12ab".to_owned(),
                other: String::new(),
                members: 2,
                started: true,
                others: vec!["aabbccdd11".to_owned()],
            },
            ambient_cli::ConversationSummary {
                id: "many".to_owned(),
                label: "Key 99".to_owned(),
                other: String::new(),
                members: 3,
                started: false,
                others: vec!["k1xxxxxxxx".to_owned(), "k2xxxxxxxx".to_owned()],
            },
        ];
        let _ = app.update(Message::ShowChat);
        // Nothing open: the panel says what it will hold.
        drop(app.view());
        assert!(app.context_room());
        for id in ["one", "many"] {
            app.chat_id = Some(id.to_owned());
            app.chat = vec![chat_line("see this", Some("n1"))];
            drop(app.view());
        }
        // The pencil opens the panel on the name field.
        app.show_context = false;
        let _ = app.update(Message::EditAlias);
        assert!(app.show_context);
        let _ = app.update(Message::AliasDraft(
            "many".to_owned(),
            "The crew".to_owned(),
        ));
        let chat = app.chats[1].clone();
        assert_eq!(app.chat_name(&chat), "The crew");
        // A narrow window has a Details button in place of the side panel, and it is a sheet.
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        let _ = app.update(Message::ShowChat);
        app.detail = true;
        app.show_context = false;
        drop(app.view());
        let _ = app.update(Message::ToggleContext);
        assert!(app.show_context);
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A line of chat for a test, with the note it cites.
    fn chat_line(text: &str, cite: Option<&str>) -> super::ChatBubble {
        super::ChatBubble {
            text: text.to_owned(),
            time: String::new(),
            day: String::new(),
            unix: None,
            mine: false,
            sender: "x".to_owned(),
            cite: cite.map(str::to_owned),
            id: String::new(),
            reactions: Vec::new(),
        }
    }

    #[test]
    fn each_tab_has_its_own_bar_over_the_page_and_focus_clears_it() {
        use super::{Screen, TaskMode};
        let _turn = one_at_a_time();
        let dir = folder("tab-bars");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.chats = vec![ambient_cli::ConversationSummary {
            id: "c".to_owned(),
            label: "Key 12ab".to_owned(),
            other: String::new(),
            members: 3,
            started: true,
            others: vec!["k1xxxxxxxx".to_owned()],
        }];
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        // Notes: the title, the tags, the links, and the focus button are in the bar, and the
        // page holds only the writing.
        drop(app.view());
        app.links_to = vec![("b".to_owned(), "Beta".to_owned())];
        drop(app.view());
        // The other states of the notes tab each have a bar that says what is open.
        for open in [
            Message::ToggleGraph,
            Message::ToggleDeleted,
            Message::ToggleHistory,
        ] {
            let _ = app.update(Message::ShowNotes);
            let _ = app.update(open);
            drop(app.view());
        }
        let _ = app.update(Message::ShowNotes);
        // Tasks: each view, and the habits.
        for mode in [TaskMode::List, TaskMode::Calendar, TaskMode::Habits] {
            let _ = app.update(Message::ShowTaskMode(mode));
            let _ = app.update(Message::ShowTasks);
            drop(app.view());
        }
        // Chat: with none open, then one.
        let _ = app.update(Message::ShowChat);
        app.chat_id = None;
        drop(app.view());
        app.chat_id = Some("c".to_owned());
        drop(app.view());
        let _ = app.update(Message::ToggleChatSearch);
        drop(app.view());
        // Settings and Invite are named too.
        let _ = app.update(Message::ShowSettings);
        drop(app.view());
        let _ = app.update(Message::ShowInvite);
        drop(app.view());
        // Focus clears the bar and keeps the page where it was in the tree.
        let _ = app.update(Message::ShowNotes);
        let _ = app.update(Message::ToggleFocus);
        assert!(app.focused());
        drop(app.view());
        let _ = app.update(Message::ToggleFocus);
        // With the left panel hidden the message is in the bar, and the saved mark and the globe
        // are in a pill at the lower left. With it shown, or on a narrow window, there is none.
        assert!(app.status_pill().is_none());
        app.show_list = false;
        app.message = "Saved".to_owned();
        assert!(app.status_pill().is_some());
        for screen in [Screen::Notes, Screen::Tasks, Screen::Chat] {
            app.screen = screen;
            drop(app.view());
        }
        // The globe opens its card from the pill as it does from the panel.
        let _ = app.update(Message::ToggleSyncPop);
        assert!(app.sync_open);
        drop(app.view());
        let _ = app.update(Message::ToggleSyncPop);
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        assert!(
            app.status_pill().is_none(),
            "a narrow window has its bottom bar"
        );
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 720.0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_deleted_note_is_listed_and_brought_back_as_it_read() {
        let _turn = one_at_a_time();
        let dir = folder("restore");
        let mut app = open_app(&dir);
        wide(&mut app);
        let (id, _) = write_snapshot(&dir, None, "Market", "buy oats").expect("note");
        let _ = write_snapshot(&dir, Some(&id), "Market", "buy oats and milk").expect("edit");
        let _ = write_snapshot(&dir, Some(&id), "", ambient_cli::DELETED_BODY).expect("delete");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::ToggleDeleted);
        assert!(app.deleted_open);
        assert_eq!(app.deleted.len(), 1);
        assert_eq!(
            (app.deleted[0].title.as_str(), app.deleted[0].body.as_str()),
            ("Market", "buy oats and milk"),
            "as it read just before"
        );
        drop(app.view());
        // The same screens at a narrow width, where it is the thing opened from the list.
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        drop(app.view());
        let _ = app.update(Message::BackToList);
        assert!(!app.deleted_open && !app.detail);
        let _ = app.update(Message::ToggleDeleted);
        assert!(app.deleted_open && app.detail);
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 760.0)));
        // Bringing it back writes its words again, and it is the open note.
        let note = app.deleted[0].clone();
        let result = write_snapshot(&dir, Some(&id), &note.title, &note.body);
        let _ = app.update(Message::Restored(result));
        assert_eq!(app.selected.as_deref(), Some(id.as_str()));
        assert_eq!(app.title_text, "Market");
        assert_eq!(app.body.text(), "buy oats and milk");
        assert!(!app.deleted_open && app.deleted.is_empty());
        assert!(app.catalog.iter().any(|item| item.id == id));
        // Nothing to bring back, and a note that is not there, change nothing.
        let _ = app.update(Message::ToggleDeleted);
        drop(app.view());
        let _ = app.update(Message::RestoreNote("nope".to_owned()));
        assert!(!app.saving);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_versions_of_a_note_are_listed_read_and_brought_back() {
        let _turn = one_at_a_time();
        let dir = folder("versions");
        let mut app = open_app(&dir);
        wide(&mut app);
        let (id, _) = write_snapshot(&dir, None, "Plan", "first words").expect("note");
        let _ = write_snapshot(&dir, Some(&id), "Plan", "second words").expect("edit");
        let _ = write_snapshot(&dir, Some(&id), "Plan", "third words").expect("edit");
        app.adopt_open_book(Notebook::open(&dir).expect("open"));
        let _ = app.update(Message::Select(id.clone()));
        assert_eq!(app.selected.as_deref(), Some(id.as_str()));
        // The panel on the right offers it, and the list is the three, newest first.
        drop(app.view());
        let _ = app.update(Message::ToggleHistory);
        assert!(app.history_open);
        let bodies: Vec<&str> = app.versions.iter().map(|item| item.body.as_str()).collect();
        assert_eq!(bodies, ["third words", "second words", "first words"]);
        drop(app.view());
        let _ = app.update(Message::Resized(iced::Size::new(420.0, 760.0)));
        drop(app.view());
        let _ = app.update(Message::Resized(iced::Size::new(1100.0, 760.0)));
        // Reading one is the older page, which is not the note and is not saved.
        let oldest = app.versions[2].version.clone();
        let _ = app.update(Message::ViewVersion(oldest));
        assert!(!app.history_open);
        assert_eq!(
            app.older.as_ref().map(|older| older.body.as_str()),
            Some("first words")
        );
        assert_eq!(app.body.text(), "third words", "the note is as it was");
        drop(app.view());
        // Bringing it back from there writes it again as a new snapshot, and it is the note.
        let _ = app.update(Message::RestoreOlder);
        assert!(app.saving, "the write is on its way");
        app.saving = false;
        let result = write_snapshot(&dir, Some(&id), "Plan", "first words");
        let _ = app.update(Message::Restored(result));
        assert_eq!(app.body.text(), "first words");
        assert!(app.older.is_none() && !app.history_open);
        // And nothing was lost: there are four, and the three before are still there.
        let _ = app.update(Message::ToggleHistory);
        assert_eq!(app.versions.len(), 4);
        assert!(app.versions[0].current);
        // Words that are not saved yet are not written over.
        let _ = app.update(Message::ToggleHistory);
        let _ = app.update(Message::BodyEdited(
            iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert('x')),
        ));
        assert!(app.editor_dirty());
        let _ = app.update(Message::ToggleHistory);
        let second = app.versions[2].version.clone();
        let _ = app.update(Message::RestoreVersion(second));
        assert!(!app.saving, "refused while there is unsaved typing");
        assert!(app.message.contains("saving"), "{}", app.message);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_and_replace_work_on_the_open_note_and_undo_in_one_step() {
        use iced::widget::text_editor;
        let _turn = one_at_a_time();
        let dir = folder("replace");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("Cats".to_owned()));
        let _ = app.update(Message::BodyEdited(text_editor::Action::Edit(
            text_editor::Edit::Paste(std::sync::Arc::new(
                "the cat sat\nThe CAT ran\nno dog".to_owned(),
            )),
        )));
        let _ = app.update(Message::FindOpen);
        let _ = app.update(Message::FindQuery("cat".to_owned()));
        let _ = app.update(Message::ReplaceToggle);
        assert!(app.replace_open);
        let _ = app.update(Message::ReplaceText("dog".to_owned()));
        drop(app.view());
        // One at a time: the first, then the next.
        app.body.place(text_editor::Cursor {
            position: text_editor::Position { line: 0, column: 0 },
            selection: None,
        });
        let _ = app.update(Message::ReplaceOne);
        assert_eq!(app.body.text(), "the dog sat\nThe CAT ran\nno dog");
        let _ = app.update(Message::ReplaceOne);
        assert_eq!(app.body.text(), "the dog sat\nThe dog ran\nno dog");
        let _ = app.update(Message::ReplaceOne);
        assert!(app.message.contains("Not in"), "{}", app.message);
        // All of them at once, and one undo takes them all back.
        let _ = app.update(Message::FindQuery("dog".to_owned()));
        let _ = app.update(Message::ReplaceText("cow".to_owned()));
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.body.text(), "the cow sat\nThe cow ran\nno cow");
        assert!(
            app.message.contains("Replaced 3 matches"),
            "{}",
            app.message
        );
        let _ = app.update(Message::Undo);
        assert_eq!(app.body.text(), "the dog sat\nThe dog ran\nno dog");
        // Nothing typed, nothing replaced.
        let _ = app.update(Message::FindQuery(String::new()));
        let _ = app.update(Message::ReplaceAll);
        assert_eq!(app.body.text(), "the dog sat\nThe dog ran\nno dog");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_can_be_limited_to_notes_changed_recently() {
        let _turn = one_at_a_time();
        let dir = folder("date-filter");
        let mut app = open_app(&dir);
        wide(&mut app);
        let now = super::clock::now_ms();
        let day = 86_400_000;
        let note = |id: &str, ago: Option<u64>| {
            let mut item = summary(id, &[]);
            item.modified = ago.map(|ago| now - ago);
            item
        };
        app.catalog = vec![
            note("today", Some(1_000)),
            note("lastweek", Some(5 * day)),
            note("lastyear", Some(300 * day)),
            note("ancient", Some(900 * day)),
            note("undated", None),
        ];
        app.refresh_shown();
        assert_eq!(app.notes.len(), 5);
        let shown = |app: &App| -> Vec<String> { app.notes.iter().map(|n| n.id.clone()).collect() };
        let _ = app.update(Message::PickDateFilter(super::DateFilter::Day));
        assert_eq!(shown(&app), ["today"]);
        let _ = app.update(Message::PickDateFilter(super::DateFilter::Week));
        assert_eq!(shown(&app), ["today", "lastweek"]);
        let _ = app.update(Message::PickDateFilter(super::DateFilter::Month));
        assert_eq!(shown(&app), ["today", "lastweek"]);
        let _ = app.update(Message::PickDateFilter(super::DateFilter::Year));
        assert_eq!(
            shown(&app),
            ["today", "lastweek", "lastyear"],
            "no date is out when a date is asked for"
        );
        let _ = app.update(Message::ToggleNoteSearch);
        drop(app.view());
        let _ = app.update(Message::PickDateFilter(super::DateFilter::Week));
        drop(app.view());
        // Closing the search puts every note back, so nothing is hidden by a filter nobody sees.
        let _ = app.update(Message::ToggleNoteSearch);
        assert_eq!(app.date_filter, super::DateFilter::Any);
        assert_eq!(app.notes.len(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_right_panel_is_one_panel_with_the_notes_facts_and_its_links() {
        let _turn = one_at_a_time();
        let dir = folder("note-settings");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("A note".to_owned()));
        // With no links the panel says how to make one. With some, they are listed in it.
        drop(app.view());
        app.links_to = vec![("b".to_owned(), "Beta".to_owned())];
        app.cached_backlinks = vec![("c".to_owned(), "Gamma".to_owned())];
        drop(app.view());
        // A press on the count of links opens the panel, which is the same panel.
        app.show_context = false;
        let _ = app.update(Message::ShowLinks);
        assert!(app.show_context);
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_row_shows_delete_under_the_pointer_and_asks_before_deleting() {
        let _turn = one_at_a_time();
        let dir = folder("row-delete");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("First".to_owned()));
        let _ = app.update(Message::Save);
        let id = app.selected.clone();
        let Some(id) = id else {
            // The save is a task in the window; nothing to delete in this harness.
            let _ = std::fs::remove_dir_all(&dir);
            return;
        };
        let _ = app.update(Message::RowHover(id.clone(), true));
        assert_eq!(app.hover_row.as_deref(), Some(id.as_str()));
        drop(app.view());
        let _ = app.update(Message::RowHover("other".to_owned(), false));
        assert_eq!(
            app.hover_row.as_deref(),
            Some(id.as_str()),
            "another row leaving changes nothing"
        );
        let _ = app.update(Message::RowHover(id.clone(), false));
        assert!(app.hover_row.is_none());
        let _ = app.update(Message::AskDeleteNote(id));
        assert!(app.confirm_delete, "it asks first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slide_eases_between_hidden_and_shown() {
        use super::Slide;
        assert!(Slide::settled(false).shown() < f32::EPSILON);
        assert!((Slide::settled(true).shown() - 1.0).abs() < f32::EPSILON);
        assert!(!Slide::settled(true).moving());
        let mut slide = Slide::settled(false);
        slide.set(true);
        assert!(slide.moving());
        let now = slide.shown();
        assert!((0.0..=1.0).contains(&now), "{now}");
        // Setting it to what it already is does not restart it.
        let before = slide.since;
        slide.set(true);
        assert_eq!(slide.since, before);
        slide.jump(false);
        assert!(slide.shown() < f32::EPSILON && !slide.moving());
    }

    #[test]
    fn a_word_is_added_to_the_dictionary_from_the_caret() {
        let _turn = one_at_a_time();
        let dir = folder("dictionary");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.body.load("a zzquuxword here");
        app.body.place_byte(5);
        let _ = app.update(Message::AddWord);
        assert!(app.my_words.contains("zzquuxword"), "{}", app.message);
        assert!(app.message.contains("zzquuxword"));
        assert_eq!(super::profile::load_words(&dir), ["zzquuxword"]);

        // Again says so, and does not write twice.
        let _ = app.update(Message::AddWord);
        assert!(app.message.contains("already"), "{}", app.message);
        assert_eq!(app.my_words.len(), 1);

        // Between words there is nothing to add.
        app.body.place_byte(1);
        let _ = app.update(Message::AddWord);
        assert!(app.message.contains("cursor"), "{}", app.message);
        assert_eq!(app.my_words.len(), 1);

        // A new session reads the file back.
        let (again, _) = App::at(dir.clone());
        assert!(again.my_words.contains("zzquuxword"));
        super::markdown::set_personal_words(&[]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `#RRGGBB` for a color.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn hex(color: iced::Color) -> String {
        let byte = |channel: f32| (channel * 255.0).round() as u8;
        format!(
            "#{:02X}{:02X}{:02X}",
            byte(color.r),
            byte(color.g),
            byte(color.b)
        )
    }

    #[test]
    fn design_tokens_match_the_window() {
        use super::profile::{Density, WriteSize, WriteWidth};
        // The accent is one answer for every thread, so nothing else may change it meanwhile.
        let _turn = one_at_a_time();
        super::accent::set(super::accent::Accent::Blue);
        let tokens = include_str!("../../../design/tokens/tokens.json");
        let has = |key: &str, value: String| {
            let line = format!("\"{key}\": {value}");
            assert!(tokens.contains(&line), "tokens.json has no `{line}`");
        };
        let quoted = |value: String| format!("\"{value}\"");
        for (name, dark) in [("dark", true), ("light", false)] {
            let ink = super::Ink::from_dark(dark);
            for (key, color) in [
                ("bg", ink.bg),
                ("text", ink.text),
                ("muted", ink.muted),
                ("accent", ink.accent),
                ("on_accent", ink.on_accent),
                ("surface", ink.surface),
                ("hairline", ink.hairline),
                ("field", ink.field),
            ] {
                // A color is the same name in both themes, so look in the theme's own block.
                let block = tokens
                    .split_once(&format!("\"{name}\": {{"))
                    .and_then(|(_, rest)| rest.split_once('}'))
                    .map_or("", |(inside, _)| inside);
                let line = format!("\"{key}\": \"{}\"", hex(color));
                assert!(block.contains(&line), "{name}: tokens.json has no `{line}`");
            }
        }
        for shade in super::GRAPH_SHADES {
            assert!(
                tokens.contains(&quoted(hex(shade))),
                "group color {}",
                hex(shade)
            );
        }
        has("overdue", quoted(hex(super::OVERDUE)));
        for each in super::accent::ALL {
            let (dark, light) = (each.color(true), each.color(false));
            has(
                each.key(),
                format!("[\"{}\", \"{}\"]", hex(dark), hex(light)),
            );
        }
        let px = |value: f32| format!("{value}");
        has("body_size_small", px(WriteSize::Small.px()));
        has("body_size_medium", px(WriteSize::Medium.px()));
        has("body_size_large", px(WriteSize::Large.px()));
        has("body_size_largest", px(WriteSize::Largest.px()));
        has(
            "leading_comfortable",
            format!("{}", Density::Comfortable.leading()),
        );
        has("leading_compact", format!("{}", Density::Compact.leading()));
        has("line_width_narrow", px(WriteWidth::Narrow.px()));
        has("line_width_medium", px(WriteWidth::Medium.px()));
        has("line_width_wide", px(WriteWidth::Wide.px()));
        has("bar_one_row_from", px(super::BAR_ONE_ROW));
        has("context_width", px(super::CONTEXT_WIDTH));
        has("fade_ms", super::FADE.as_millis().to_string());
        has("slide_ms", super::SLIDE.as_millis().to_string());
        // Sizes that depend on the window's width.
        let dir = folder("tokens");
        let mut app = open_app(&dir);
        let at = |app: &mut App, width: f32| {
            let _ = app.update(Message::Resized(iced::Size::new(width, 800.0)));
        };
        at(&mut app, 719.0);
        assert!(app.compact());
        at(&mut app, 720.0);
        assert!(!app.compact());
        has("compact_below", "720".to_owned());
        at(&mut app, 1019.0);
        assert!(!app.side_by_side_context());
        at(&mut app, 1020.0);
        assert!(app.side_by_side_context());
        has("context_beside_from", "1020".to_owned());
        at(&mut app, 1039.0);
        has("side_width_narrow", px(app.side_width()));
        at(&mut app, 1040.0);
        has("side_width_wide", px(app.side_width()));
        has("side_width_wide_from", "1040".to_owned());
        at(&mut app, 600.0);
        has("gutter_compact", px(app.gutter_x()));
        at(&mut app, 900.0);
        has("gutter_medium", px(app.gutter_x()));
        at(&mut app, 1400.0);
        has("gutter_wide", px(app.gutter_x()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_accent_is_chosen_in_settings_and_changes_the_colors_drawn_and_is_kept() {
        use super::accent::{self, Accent};
        let _turn = one_at_a_time();
        let dir = folder("accent");
        let mut app = open_app(&dir);
        wide(&mut app);
        accent::set(Accent::Blue);
        assert_eq!(super::Ink::from_dark(true).accent, Accent::Blue.color(true));
        let _ = app.update(Message::PickAccent(Accent::Green));
        assert_eq!(app.accent, Accent::Green);
        assert_eq!(
            super::Ink::from_dark(true).accent,
            Accent::Green.color(true)
        );
        assert_eq!(
            super::Ink::from_dark(false).accent,
            Accent::Green.color(false)
        );
        assert_ne!(super::Ink::from_dark(true).accent, Accent::Blue.color(true));
        // The settings draw with it, and the icons drawn in the accent are new ones.
        let _ = app.update(Message::ShowSettings);
        drop(app.view());
        // It is kept, and read back by a new window on the same folder.
        assert_eq!(super::profile::load_profile(&dir).accent, Accent::Green);
        accent::set(Accent::Blue);
        let (again, _) = App::at(dir.clone());
        assert_eq!(again.accent, Accent::Green, "the profile says so");
        accent::set(Accent::Blue);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tab_change_fades_the_page_in_unless_motion_is_off() {
        let _turn = one_at_a_time();
        let dir = folder("fade");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.motion = super::profile::Motion::On;
        let _ = app.update(Message::ShowNotes);
        app.fade = None;
        let _ = app.update(Message::ShowTasks);
        assert!(app.veil().is_some(), "a new tab fades in");
        assert!(
            app.veil().is_some_and(|alpha| alpha <= 0.8),
            "from less than all"
        );
        drop(app.view());
        // The same tab again does not.
        app.fade = None;
        let _ = app.update(Message::ShowTasks);
        assert!(app.veil().is_none());
        // It is over after its time, and costs no redraws then.
        let _ = app.update(Message::ShowChat);
        app.fade = Instant::now().checked_sub(Duration::from_millis(400));
        assert!(app.veil().is_none());
        // With motion off, nothing moves: no fade, and a slide is already in place.
        let _ = app.update(Message::PickMotion(super::profile::Motion::Off));
        let _ = app.update(Message::ShowNotes);
        assert!(app.veil().is_none());
        let _ = app.update(Message::FocusBar);
        assert!(!app.slide_bar.moving(), "the bar jumps");
        // Left to the system, it follows what the computer asks.
        let _ = app.update(Message::PickMotion(super::profile::Motion::System));
        app.system_still = true;
        assert!(!app.animates());
        app.system_still = false;
        assert!(app.animates());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_arrow_keys_step_through_the_notes_as_the_list_shows_them() {
        let _turn = one_at_a_time();
        let dir = folder("arrow-notes");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowNotes);
        let mut notes = Vec::new();
        for title in ["Bravo", "Alpha", "Charlie"] {
            notes = write_snapshot(&dir, None, title, "words").expect("write").1;
        }
        let _ = app.update(Message::Applied(Ok(notes)));
        let order = app.visible_note_ids();
        assert_eq!(order.len(), 3, "each note once: {order:?}");
        // With none selected, down goes to the first, then on, and stops at the end.
        let _ = app.update(Message::NudgeTask { up: false });
        assert_eq!(app.selected.as_ref(), order.first());
        let _ = app.update(Message::NudgeTask { up: false });
        assert_eq!(app.selected.as_ref(), order.get(1));
        let _ = app.update(Message::NudgeTask { up: true });
        assert_eq!(app.selected.as_ref(), order.first());
        let _ = app.update(Message::NudgeTask { up: true });
        assert_eq!(app.selected.as_ref(), order.first(), "stops at the top");
        // A pinned note leads, and is not listed twice.
        let last = order.last().cloned().expect("a note");
        app.pinned = vec![last.clone()];
        let pinned = app.visible_note_ids();
        assert_eq!(pinned.first(), Some(&last));
        assert_eq!(pinned.len(), 3);
        // Over a sheet the keys are left alone.
        let _ = app.update(Message::ShowSettings);
        let before = app.selected.clone();
        let _ = app.update(Message::NudgeTask { up: false });
        assert_eq!(app.selected, before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_palette_reaches_the_actions_the_buttons_do() {
        let _turn = one_at_a_time();
        let dir = folder("palette-reach");
        let mut app = open_app(&dir);
        wide(&mut app);
        for (typed, label) in [
            ("overdue", "Tasks overdue"),
            ("habits", "Habits"),
            ("search notes", "Search notes"),
            ("hide the list", "Show or hide the list"),
            ("back up", "Back up now"),
            ("invite", "Invite someone"),
            ("undo", "Undo"),
            ("done tasks", "Clear done tasks"),
        ] {
            app.palette = Some(typed.to_owned());
            let rows = app.palette_rows();
            assert!(
                rows.iter().any(|row| row.label == label),
                "{typed}: {:?}",
                rows.iter().map(|row| row.label.clone()).collect::<Vec<_>>()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stepping_from_nothing_goes_to_the_first_and_stops_at_each_end() {
        let ids: Vec<String> = ["x", "y"].iter().map(|id| (*id).to_owned()).collect();
        assert_eq!(super::step_from(&ids, None, true).as_deref(), Some("x"));
        assert_eq!(
            super::step_from(&ids, Some(&"x".to_owned()), true).as_deref(),
            Some("y")
        );
        assert_eq!(super::step_from(&ids, Some(&"y".to_owned()), true), None);
        assert_eq!(super::step_from(&ids, Some(&"x".to_owned()), false), None);
        assert_eq!(super::step_from(&[], None, true), None);
    }

    #[test]
    fn the_personal_words_are_added_found_and_removed_from_settings() {
        let _turn = one_at_a_time();
        let dir = folder("dictionary-settings");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowSettings);
        // A word typed in the box, in any case, is kept as lowercase letters.
        let _ = app.update(Message::WordsNew("  Zzquuxone ".to_owned()));
        let _ = app.update(Message::WordsAdd);
        assert!(app.my_words.contains("zzquuxone"), "{}", app.message);
        assert!(app.words_new.is_empty(), "the box is cleared");
        assert_eq!(super::profile::load_words(&dir), ["zzquuxone"]);
        // What is not a word is refused, and says why.
        for bad in ["ab", "cafe1", "caf\u{e9}s", "two words", ""] {
            let _ = app.update(Message::WordsNew(bad.to_owned()));
            let _ = app.update(Message::WordsAdd);
            assert!(
                app.message.contains("three or more"),
                "{bad}: {}",
                app.message
            );
        }
        assert_eq!(app.my_words.len(), 1);
        // While it is in the list the spellchecker lets it be, and once removed it does not.
        let _ = app.update(Message::WordsNew("zzquuxtwo".to_owned()));
        let _ = app.update(Message::WordsAdd);
        assert!(super::markdown::misspellings("a zzquuxone here").is_empty());
        let _ = app.update(Message::WordRemove("zzquuxone".to_owned()));
        assert!(super::markdown::misspellings("a zzquuxone here").contains("zzquuxone"));
        assert_eq!(super::profile::load_words(&dir), ["zzquuxtwo"]);
        super::markdown::set_personal_words(&[]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_accented_word_is_never_judged() {
        // The spellchecker only judges plain English letters, so a word with an accent is not
        // underlined and the personal dictionary has no need to hold one.
        assert!(
            super::markdown::misspellings("a caf\u{e9} and a r\u{e9}sum\u{e9} here").is_empty()
        );
    }

    #[test]
    fn the_dictionary_file_ignores_what_is_not_a_word() {
        let dir = folder("dictionary-file");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(
            dir.join("dictionary"),
            "good\nNo\nab\nhas space\n123\nfine'ish\n\n",
        )
        .expect("write");
        assert_eq!(super::profile::load_words(&dir), ["good", "fine'ish"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn erasing_the_notebook_erases_the_dictionary_too() {
        let _turn = one_at_a_time();
        let dir = folder("wipe-dictionary");
        let mut app = open_app(&dir);
        wide(&mut app);
        app.body.load("a zzquuxwipe here");
        app.body.place_byte(5);
        let _ = app.update(Message::AddWord);
        assert!(dir.join("dictionary").is_file());
        assert!(app.my_words.contains("zzquuxwipe"));

        let _ = app.update(Message::WipeDraft("delete".to_owned()));
        let _ = app.update(Message::ConfirmWipe);
        assert!(!dir.join("dictionary").exists(), "the file is gone");
        assert!(app.my_words.is_empty(), "and so are the words in memory");
        // A word added to the next notebook does not bring the old one back.
        assert!(super::profile::load_words(&dir).is_empty());
        super::markdown::set_personal_words(&[]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_copies_the_folder_remembers_when_and_can_be_opened() {
        let _turn = one_at_a_time();
        let dir = folder("backup-flow");
        let mut app = open_app(&dir);
        let id = Notebook::open(&dir)
            .expect("open")
            .add("Plan", "buy oats")
            .expect("add");
        let place = folder("backup-flow-usb");
        let _ = app.update(Message::BackupTo(place.display().to_string()));

        let _ = app.update(Message::BackUp);
        assert!(app.backup_busy, "it is working");
        assert_eq!(app.message, "Backing up.");
        // A second press while it works does nothing.
        let _ = app.update(Message::BackUp);
        assert!(app.backup_busy);

        // What the worker thread does, and its answer.
        let report = super::profile::backup_folder(&app.dir, &place, "aerodash-test", false)
            .expect("the copy");
        let _ = app.update(Message::BackedUp(Ok(report.clone())));
        assert!(!app.backup_busy);
        assert!(app.backup_at > 0, "the time is remembered");
        assert!(app.message.contains("Backed up") && app.message.contains("aerodash-test"));
        let saved = super::profile::load_profile(&dir);
        assert_eq!(saved.backup_at, app.backup_at, "and kept for next time");
        assert_eq!(saved.backup_to, place.display().to_string());

        // The copy is a whole notebook.
        let copy = Notebook::open(&report.path).expect("the copy opens");
        assert_eq!(copy.show(&id).expect("the note").heads[0].body, "buy oats");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&place);
    }

    #[test]
    fn a_failed_backup_says_why_and_changes_nothing_else() {
        let _turn = one_at_a_time();
        let dir = folder("backup-fail");
        let mut app = open_app(&dir);
        let _ = app.update(Message::BackupTo(dir.join("inside").display().to_string()));
        let _ = app.update(Message::BackUp);
        assert!(app.backup_busy);
        let refused = super::profile::backup_folder(&app.dir, &dir.join("inside"), "copy", false);
        let _ = app.update(Message::BackedUp(refused));
        assert!(!app.backup_busy, "it can be tried again");
        assert!(app.message.contains("outside"), "{}", app.message);
        assert_eq!(app.backup_at, 0, "no backup is claimed");
        assert!(
            !dir.join("inside").exists(),
            "nothing was left in the notebook"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_typed_a_moment_ago_is_saved_before_the_copy_is_made() {
        let _turn = one_at_a_time();
        let dir = folder("backup-dirty");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::TitleChanged("Not saved yet".to_owned()));
        assert!(app.editor_dirty());
        let _ = app.update(Message::BackUp);
        assert!(!app.backup_busy, "the copy waits for the save");
        assert!(app.message.contains("Saving"), "{}", app.message);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_backup_card_draws_with_and_without_a_passphrase() {
        let _turn = one_at_a_time();
        let dir = folder("backup-card");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::ShowSettings);
        assert!(!ambient_cli::folder_key_is_wrapped(&dir));
        drop(app.view());
        ambient_cli::set_folder_unlock(&dir, "correct horse").expect("lock");
        assert!(ambient_cli::folder_key_is_wrapped(&dir));
        drop(app.view());
        // And after a copy, and while one is running.
        let _ = app.update(Message::BackedUp(Err("no".to_owned())));
        app.backup_at = 1_700_000_000_000;
        drop(app.view());
        app.backup_busy = true;
        drop(app.view());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(super::size_label(0), "0 bytes");
        assert_eq!(super::size_label(812), "812 bytes");
        assert_eq!(super::size_label(1024), "1 KB");
        assert_eq!(super::size_label(340 * 1024), "340 KB");
        assert_eq!(super::size_label(3 * 1024 * 1024 + 450_000), "3.4 MB");
        assert_eq!(super::size_label(1_300_000_000), "1.2 GB");
    }

    #[test]
    fn a_typed_place_can_start_with_the_home_folder() {
        use std::path::PathBuf;
        let home = Some(PathBuf::from("/Users/me"));
        let expand = |typed: &str| super::profile::expand_home_in(typed, home.clone());
        assert_eq!(expand("/media/usb"), PathBuf::from("/media/usb"));
        assert_eq!(expand("backups"), PathBuf::from("backups"));
        assert_eq!(expand("~/Backups"), PathBuf::from("/Users/me/Backups"));
        assert_eq!(expand("~"), PathBuf::from("/Users/me"));
        assert_eq!(expand("~other/x"), PathBuf::from("~other/x"));
        // With no home folder a `~` is left as it was typed.
        assert_eq!(
            super::profile::expand_home_in("~/x", None),
            PathBuf::from("~/x")
        );
        assert_eq!(
            super::profile::backup_dir_in(home),
            PathBuf::from("/Users/me/Aerodash backups")
        );
        assert_eq!(
            super::profile::backup_dir_in(None),
            PathBuf::from("Aerodash backups")
        );
    }

    /// Type `text` the way a person does: one key at a time through `update`, with the pause that
    /// follows a key allowed to fire now and then. After every key the page must hold exactly what
    /// was typed and the caret must sit just after it.
    fn type_through(app: &mut App, text: &str, wake_every: usize) {
        let mut typed = String::new();
        for (index, ch) in text.chars().enumerate() {
            let action = if ch == '\n' {
                iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Enter)
            } else {
                iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(ch))
            };
            let _ = app.update(Message::BodyEdited(action));
            typed.push(ch);
            if wake_every > 0 && index % wake_every == wake_every - 1 {
                let _ = app.update(Message::Woke(super::Wake::Pause(app.pause_token)));
                settle(app);
            }
            let shown = app.body.text();
            assert_eq!(
                shown, typed,
                "after {index} keys, the page lost or moved a character"
            );
            assert_eq!(
                app.body.caret_byte(),
                typed.len(),
                "after {index} keys ({:?}), the caret is not just after what was typed",
                &typed[typed.len().saturating_sub(12)..]
            );
        }
    }

    #[test]
    fn fast_typing_keeps_every_character_and_the_caret_at_the_end() {
        let _turn = one_at_a_time();
        let dir = folder("typing");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::NewNote);
        let passage = "The **quick** brown fox jumpd over ==the== lazy dog, and ~~then~~ it did not.\n\
A second paragraph with a [link](https://example.com/a) in it, and a # that is not a heading.\n\
Some code and *an em* and __strong__ words. Done.\n- last, a list item with no Enter after it";
        type_through(&mut app, passage, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn typing_while_saves_come_back_keeps_every_character() {
        let _turn = one_at_a_time();
        let dir = folder("typing-saves");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::NewNote);
        let passage = "A line of words typed with a pause that fires every few keys, so a save is \
always on its way back while the next letters arrive. **Bold ones** too, and a misspeling.";
        type_through(&mut app, passage, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_nothing_took_is_typed_and_a_shortcut_is_not() {
        use iced::keyboard::key::Named;
        use iced::keyboard::{Key, Modifiers};
        let plain = Modifiers::empty();
        let letter =
            |text: &str| super::ignored_key(&Key::Character(text.into()), Some(text), plain);
        assert_eq!(letter("a"), Some(super::Typed::Text("a".to_owned())));
        assert_eq!(letter("é"), Some(super::Typed::Text("é".to_owned())));
        assert_eq!(
            super::ignored_key(&Key::Named(Named::Space), None, plain),
            Some(super::Typed::Text(" ".to_owned()))
        );
        assert_eq!(
            super::ignored_key(&Key::Named(Named::Enter), Some("\r"), plain),
            Some(super::Typed::Enter)
        );
        assert_eq!(
            super::ignored_key(&Key::Named(Named::Backspace), None, plain),
            Some(super::Typed::Backspace)
        );
        assert_eq!(
            super::ignored_key(&Key::Named(Named::Delete), None, plain),
            Some(super::Typed::Delete)
        );
        // A key that types nothing, and a key with a shortcut modifier, are left alone.
        assert_eq!(
            super::ignored_key(&Key::Named(Named::ArrowLeft), None, plain),
            None
        );
        assert_eq!(
            super::ignored_key(&Key::Named(Named::F5), None, plain),
            None
        );
        assert_eq!(
            super::ignored_key(&Key::Named(Named::Shift), None, plain),
            None
        );
        for held in [Modifiers::CTRL, Modifiers::LOGO, Modifiers::ALT] {
            assert_eq!(
                super::ignored_key(&Key::Character("b".into()), Some("b"), held),
                None
            );
        }
        // A control character in the text is not typed.
        assert_eq!(
            super::ignored_key(&Key::Character("x".into()), Some("\u{7}"), plain),
            None
        );
    }

    #[test]
    fn a_key_the_editor_dropped_is_typed_into_the_page_in_order() {
        let _turn = one_at_a_time();
        let dir = folder("dropped-keys");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::NewNote);
        for typed in [
            super::Typed::Text("hello".to_owned()),
            super::Typed::Text(" ".to_owned()),
            super::Typed::Text("wor".to_owned()),
            super::Typed::Backspace,
            super::Typed::Text("rld".to_owned()),
            super::Typed::Enter,
            super::Typed::Text("next".to_owned()),
        ] {
            let _ = app.update(Message::TypedIgnored(typed));
        }
        assert_eq!(app.body.text(), "hello world\nnext");
        assert_eq!(app.body.caret_byte(), app.body.text().len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_key_is_not_typed_when_something_else_is_up() {
        let _turn = one_at_a_time();
        let dir = folder("dropped-keys-guard");
        let mut app = open_app(&dir);
        wide(&mut app);
        let _ = app.update(Message::NewNote);
        let typed = || super::Typed::Text("x".to_owned());
        // The settings page, another tab, and the delete question each have their own keys.
        let _ = app.update(Message::ShowSettings);
        let _ = app.update(Message::TypedIgnored(typed()));
        let _ = app.update(Message::ShowTasks);
        let _ = app.update(Message::TypedIgnored(typed()));
        let _ = app.update(Message::ShowNotes);
        app.confirm_delete = true;
        let _ = app.update(Message::TypedIgnored(typed()));
        app.confirm_delete = false;
        assert_eq!(
            app.body.text(),
            "",
            "a key was typed into a page that was not up"
        );
        // And with the page up, it is.
        let _ = app.update(Message::TypedIgnored(typed()));
        assert_eq!(app.body.text(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
