//! Local names and appearance. Not a record. Not sealed. Not sent.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Appearance {
    Dark,
    Light,
    System,
}

impl Appearance {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "light" => Self::Light,
            "system" => Self::System,
            _ => Self::Dark,
        }
    }
}

/// The typeface the writing is set in.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum WriteFont {
    #[default]
    Sans,
    Serif,
}

/// How big the writing is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum WriteSize {
    Small,
    #[default]
    Medium,
    Large,
    Largest,
}

/// How wide a line of the writing is allowed to be.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum WriteWidth {
    Narrow,
    #[default]
    Medium,
    Wide,
}

/// How much room there is between lines.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Density {
    #[default]
    Comfortable,
    Compact,
}

/// Whether the window moves things: panels sliding, a page fading in. `System` follows the
/// computer's own option for less motion.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Motion {
    #[default]
    System,
    On,
    Off,
}

impl Motion {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "on" => Self::On,
            "off" => Self::Off,
            _ => Self::System,
        }
    }
}

/// How the writing page looks. A choice about this window, kept with the other settings.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Writing {
    pub font: WriteFont,
    pub size: WriteSize,
    pub width: WriteWidth,
    pub density: Density,
}

impl WriteSize {
    /// The size of body text, in pixels. Medium is what it always was.
    pub(super) fn px(self) -> f32 {
        match self {
            Self::Small => 15.0,
            Self::Medium => 17.0,
            Self::Large => 19.0,
            Self::Largest => 22.0,
        }
    }
}

impl WriteWidth {
    /// The most a line may be, in pixels.
    pub(super) fn px(self) -> f32 {
        match self {
            Self::Narrow => 600.0,
            Self::Medium => 720.0,
            Self::Wide => 900.0,
        }
    }
}

impl Density {
    /// The line height, as a multiple of the text size.
    pub(super) fn leading(self) -> f32 {
        match self {
            Self::Comfortable => 1.45,
            Self::Compact => 1.3,
        }
    }
}

impl Writing {
    fn store(self) -> String {
        format!(
            "write_font={}\nwrite_size={}\nwrite_width={}\nwrite_density={}\n",
            match self.font {
                WriteFont::Sans => "sans",
                WriteFont::Serif => "serif",
            },
            match self.size {
                WriteSize::Small => "small",
                WriteSize::Medium => "medium",
                WriteSize::Large => "large",
                WriteSize::Largest => "largest",
            },
            match self.width {
                WriteWidth::Narrow => "narrow",
                WriteWidth::Medium => "medium",
                WriteWidth::Wide => "wide",
            },
            match self.density {
                Density::Comfortable => "comfortable",
                Density::Compact => "compact",
            },
        )
    }

    /// One `key=value` line, if it is one of these. What is not understood is left as the default.
    fn read(&mut self, key: &str, value: &str) {
        match key {
            "write_font" => {
                self.font = if value == "serif" {
                    WriteFont::Serif
                } else {
                    WriteFont::Sans
                };
            }
            "write_size" => {
                self.size = match value {
                    "small" => WriteSize::Small,
                    "large" => WriteSize::Large,
                    "largest" => WriteSize::Largest,
                    _ => WriteSize::Medium,
                };
            }
            "write_width" => {
                self.width = match value {
                    "narrow" => WriteWidth::Narrow,
                    "wide" => WriteWidth::Wide,
                    _ => WriteWidth::Medium,
                };
            }
            "write_density" => {
                self.density = if value == "compact" {
                    Density::Compact
                } else {
                    Density::Comfortable
                };
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[allow(clippy::struct_excessive_bools)]
pub(super) struct Profile {
    pub device: String,
    pub name: String,
    /// One line offered with the name. Empty until they type one.
    pub line: String,
    pub appearance: Appearance,
    /// False only for a folder that has not finished the first welcome.
    /// Older profiles have no line for this, and those count as finished.
    pub seen: bool,
    /// Where the last backup went, or where the next one will. Empty until one is made.
    pub backup_to: String,
    /// When the last backup finished, in unix milliseconds. Zero when there has not been one.
    pub backup_at: u64,
    /// Times read `3:42 PM` when true and `15:42` when false.
    pub hour12: bool,
    /// Weeks begin on Monday when true and Sunday when false.
    pub week_monday: bool,
    /// The time zone the person lives in, by name, or empty until one is known. Where a trip is
    /// noticed from.
    pub home_zone: String,
    /// How the writing page looks.
    pub writing: Writing,
    /// Whether things in the window move.
    pub motion: Motion,
    /// The color the window is accented in.
    pub accent: crate::accent::Accent,
    /// Whether the Tasks tab hides the tasks that are done.
    pub hide_done: bool,
    /// Whether, how often, and how many copies of the backup the program makes by itself.
    pub backup_plan: crate::backups::Plan,
    /// Why the last automatic backup could not be made, in a sentence. Empty when nothing is wrong.
    /// It stays until the person decides what to do, and the program makes no more until then.
    pub backup_problem: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            device: String::new(),
            name: String::new(),
            line: String::new(),
            appearance: Appearance::Dark,
            seen: true,
            backup_to: String::new(),
            backup_at: 0,
            hour12: true,
            week_monday: false,
            home_zone: String::new(),
            writing: Writing::default(),
            motion: Motion::System,
            accent: crate::accent::Accent::Blue,
            hide_done: false,
            backup_plan: crate::backups::Plan::BY_HAND,
            backup_problem: String::new(),
        }
    }
}

pub(super) fn load_profile(dir: &Path) -> Profile {
    let Ok(text) = fs::read_to_string(dir.join("profile")) else {
        return Profile::default();
    };
    parse_profile(&text)
}

pub(super) fn store_profile(dir: &Path, profile: &Profile) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|_| "could not write settings".to_owned())?;
    let text = format!(
        "v1\ndevice={}\nname={}\nline={}\ntheme={}\nseen={}\nbackup={}\nbackup_at={}\nclock={}\nweek={}\nhome_zone={}\nbackup_auto={}\nbackup_every={}\nbackup_keep={}\nbackup_sealed={}\nbackup_problem={}\nmotion={}\naccent={}\nhide_done={}\n{}",
        one_line(&profile.device),
        one_line(&profile.name),
        one_line(&profile.line),
        profile.appearance.as_str(),
        if profile.seen { "yes" } else { "no" },
        one_line(&profile.backup_to),
        profile.backup_at,
        if profile.hour12 { "12" } else { "24" },
        if profile.week_monday { "mon" } else { "sun" },
        one_line(&profile.home_zone),
        if profile.backup_plan.auto {
            "yes"
        } else {
            "no"
        },
        profile.backup_plan.every.as_str(),
        profile.backup_plan.keep,
        if profile.backup_plan.sealed {
            "yes"
        } else {
            "no"
        },
        one_line(&profile.backup_problem),
        profile.motion.as_str(),
        profile.accent.key(),
        if profile.hide_done { "yes" } else { "no" },
        profile.writing.store(),
    );
    fs::write(dir.join("profile"), text).map_err(|_| "could not write settings".to_owned())
}

pub(super) fn load_names(dir: &Path) -> Vec<(String, String)> {
    let Ok(text) = fs::read_to_string(dir.join("names")) else {
        return Vec::new();
    };
    parse_names(&text)
}

pub(super) fn store_names(dir: &Path, names: &[(String, String)]) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (id, name) in names {
        if id.is_empty() || name.is_empty() {
            continue;
        }
        text.push_str(&one_line(id));
        text.push('\t');
        text.push_str(&one_line(name));
        text.push('\n');
    }
    fs::write(dir.join("names"), text).map_err(|_| "could not write names".to_owned())
}

/// Words this person told the spellchecker are fine. One per line, lowercase letters. Not
/// sealed and not sent. It is a list of words, not notes, and it stays on this computer.
pub(super) fn load_words(dir: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(dir.join("dictionary")) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|word| {
            word.len() >= 3
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'\'')
        })
        .map(str::to_owned)
        .collect()
}

/// A word as the dictionary keeps it: lowercase, letters and apostrophes, three or more. `None`
/// for anything else, such as a word with a digit, a space, or an accent (those are never checked).
pub(super) fn clean_word(typed: &str) -> Option<String> {
    let word = typed.trim().trim_matches('\'').to_ascii_lowercase();
    (word.len() >= 3
        && typed.trim().is_ascii()
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'\''))
    .then_some(word)
}

pub(super) fn store_words(dir: &Path, words: &[String]) -> Result<(), String> {
    let mut text = String::new();
    for word in words {
        text.push_str(word);
        text.push('\n');
    }
    fs::write(dir.join("dictionary"), text)
        .map_err(|_| "could not write your dictionary".to_owned())
}

/// The order the notes of each group were put in by hand: a group's key, then its note ids.
/// Not sealed and not sent, so it stays on this computer. Ids are random, but a group's name is
/// a word from the notes, so this file is plain text beside the sealed log like `names`.
pub(super) fn load_order(dir: &Path) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut found = std::collections::BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("order")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let Some((key, ids)) = line.split_once('\t') else {
            continue;
        };
        let ids: Vec<String> = ids
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect();
        if !key.is_empty() && !ids.is_empty() {
            found.insert(key.to_owned(), ids);
        }
    }
    found
}

pub(super) fn store_order(
    dir: &Path,
    order: &std::collections::BTreeMap<String, Vec<String>>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (key, ids) in order {
        if key.is_empty() || ids.is_empty() {
            continue;
        }
        text.push_str(&one_line(key));
        text.push('\t');
        text.push_str(&ids.join(","));
        text.push('\n');
    }
    fs::write(dir.join("order"), text).map_err(|_| "could not write the order".to_owned())
}

/// What a book is made with, kept between exports: who wrote it, the size it is printed at, and
/// how the words are set. Not sealed and not sent. It is what was last chosen on this computer.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BookSettings {
    pub author: String,
    /// A size by its key, as `export::trim` names it.
    pub trim: String,
    /// The size of the text, in points.
    pub size: f32,
    pub justify: bool,
    pub heads: bool,
    pub bleed: bool,
}

impl Default for BookSettings {
    fn default() -> Self {
        Self {
            author: String::new(),
            trim: "trade".to_owned(),
            size: 10.5,
            justify: true,
            heads: true,
            bleed: false,
        }
    }
}

pub(super) fn load_book(dir: &Path) -> BookSettings {
    let mut found = BookSettings::default();
    let Ok(text) = fs::read_to_string(dir.join("book")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key {
            "author" => found.author = value.chars().take(120).collect(),
            "trim" => value.clone_into(&mut found.trim),
            "size" => {
                if let Ok(size) = value.parse::<f32>() {
                    found.size = size.clamp(8.0, 16.0);
                }
            }
            "justify" => found.justify = value == "yes",
            "heads" => found.heads = value == "yes",
            "bleed" => found.bleed = value == "yes",
            _ => {}
        }
    }
    found
}

pub(super) fn store_book(dir: &Path, settings: &BookSettings) -> Result<(), String> {
    let yes = |on: bool| if on { "yes" } else { "no" };
    let text = format!(
        "v1\nauthor={}\ntrim={}\nsize={}\njustify={}\nheads={}\nbleed={}\n",
        one_line(&settings.author),
        one_line(&settings.trim),
        settings.size,
        yes(settings.justify),
        yes(settings.heads),
        yes(settings.bleed),
    );
    fs::write(dir.join("book"), text).map_err(|_| "could not write the book settings".to_owned())
}

/// How many words each group is meant to come to: a group's key, then the number. Not sealed and
/// not sent, so it stays on this computer, like the order set by hand.
pub(super) fn load_targets(dir: &Path) -> std::collections::BTreeMap<String, usize> {
    let mut found = std::collections::BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("targets")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let Some((key, words)) = line.split_once('\t') else {
            continue;
        };
        if let Ok(words) = words.trim().parse::<usize>()
            && !key.is_empty()
            && words > 0
        {
            found.insert(key.to_owned(), words);
        }
    }
    found
}

pub(super) fn store_targets(
    dir: &Path,
    targets: &std::collections::BTreeMap<String, usize>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (key, words) in targets {
        if key.is_empty() || *words == 0 {
            continue;
        }
        text.push_str(&one_line(key));
        text.push('\t');
        text.push_str(&words.to_string());
        text.push('\n');
    }
    fs::write(dir.join("targets"), text).map_err(|_| "could not write the targets".to_owned())
}

/// The names given to versions of notes: a version's id, then its name. Not sealed and not sent,
/// so they stay on this computer.
pub(super) fn load_version_names(dir: &Path) -> std::collections::BTreeMap<String, String> {
    let mut found = std::collections::BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("version_names")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        if let Some((id, name)) = line.split_once('\t')
            && !id.is_empty()
            && !name.trim().is_empty()
        {
            found.insert(id.to_owned(), name.trim().to_owned());
        }
    }
    found
}

pub(super) fn store_version_names(
    dir: &Path,
    names: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (id, name) in names {
        if id.is_empty() || name.trim().is_empty() {
            continue;
        }
        text.push_str(&one_line(id));
        text.push('\t');
        text.push_str(&one_line(name));
        text.push('\n');
    }
    fs::write(dir.join("version_names"), text)
        .map_err(|_| "could not write the version names".to_owned())
}

/// How far this computer has read each conversation. Not sealed. Not sent.
pub(super) fn load_seen(dir: &Path) -> Vec<(String, usize)> {
    let Ok(text) = fs::read_to_string(dir.join("seen")) else {
        return Vec::new();
    };
    parse_seen(&text)
}

pub(super) fn store_seen(dir: &Path, rows: &[(String, usize)]) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (id, count) in rows {
        if id.is_empty() {
            continue;
        }
        text.push_str(&one_line(id));
        text.push('\t');
        text.push_str(&count.to_string());
        text.push('\n');
    }
    fs::write(dir.join("seen"), text).map_err(|_| "could not write seen".to_owned())
}

/// Groups folded in the list. Not sealed. Not sent. A group's name is a word from the notes.
pub(super) fn load_folds(dir: &Path) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let Ok(text) = fs::read_to_string(dir.join("folds")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let line = line.trim();
        if !line.is_empty() {
            found.insert(line.to_owned());
        }
    }
    found
}

pub(super) fn store_folds(
    dir: &Path,
    folded: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for key in folded {
        text.push_str(&one_line(key));
        text.push('\n');
    }
    fs::write(dir.join("folds"), text).map_err(|_| "could not write the folds".to_owned())
}

/// Where the window was and how big, so it comes back the same. Not sealed. Not sent. A
/// notebook folder keeps its own, so two notebooks can have two windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WindowPlace {
    pub width: f32,
    pub height: f32,
    /// The top left corner, when it was known. A window system that does not say gives none.
    pub at: Option<(f32, f32)>,
}

impl WindowPlace {
    /// The smallest and largest a restored window may be. A saved size outside them is a mistake.
    const LEAST: (f32, f32) = (480.0, 360.0);
    const MOST: (f32, f32) = (8000.0, 6000.0);
    /// A corner outside this is probably on a screen that is no longer there.
    const FAR: f32 = 6000.0;

    /// Whether this is fit to open a window at.
    fn sane(self) -> bool {
        (Self::LEAST.0..=Self::MOST.0).contains(&self.width)
            && (Self::LEAST.1..=Self::MOST.1).contains(&self.height)
    }
}

pub(super) fn load_window(dir: &Path) -> Option<WindowPlace> {
    let text = fs::read_to_string(dir.join("window")).ok()?;
    parse_window(&text)
}

fn parse_window(text: &str) -> Option<WindowPlace> {
    let mut size = None;
    let mut at = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("size=") {
            let (width, height) = value.trim().split_once('x')?;
            size = Some((width.parse::<f32>().ok()?, height.parse::<f32>().ok()?));
        } else if let Some(value) = line.strip_prefix("at=") {
            let (x, y) = value.trim().split_once(',')?;
            let corner = (x.parse::<f32>().ok()?, y.parse::<f32>().ok()?);
            // A corner is kept only if it is on a screen that could be there.
            if corner.0 >= 0.0
                && corner.1 >= 0.0
                && corner.0 <= WindowPlace::FAR
                && corner.1 <= WindowPlace::FAR
            {
                at = Some(corner);
            }
        }
    }
    let (width, height) = size?;
    let place = WindowPlace { width, height, at };
    place.sane().then_some(place)
}

pub(super) fn store_window(dir: &Path, place: WindowPlace) -> Result<(), String> {
    use std::fmt::Write as _;
    let mut text = format!(
        "v1\nsize={}x{}\n",
        place.width.round(),
        place.height.round()
    );
    if let Some((x, y)) = place.at {
        let _ = writeln!(text, "at={},{}", x.round(), y.round());
    }
    fs::write(dir.join("window"), text).map_err(|_| "could not remember the window".to_owned())
}

/// The notes held at the top of the list, in the order they were pinned. Not sealed. Not sent:
/// a pin is a bookmark on this computer, not a fact about the note.
pub(super) fn load_pinned(dir: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(dir.join("pinned")) else {
        return Vec::new();
    };
    text.lines()
        .skip(1)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn store_pinned(dir: &Path, pinned: &[String]) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for id in pinned {
        text.push_str(&one_line(id));
        text.push('\n');
    }
    fs::write(dir.join("pinned"), text).map_err(|_| "could not write the pins".to_owned())
}

/// The facts about a note the settings panel does not show. Not sealed. Not sent. It is a choice
/// about this window and applies to every note.
pub(super) fn load_hidden_props(dir: &Path) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let Ok(text) = fs::read_to_string(dir.join("props")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let line = line.trim();
        if !line.is_empty() {
            found.insert(line.to_owned());
        }
    }
    found
}

pub(super) fn store_hidden_props(
    dir: &Path,
    hidden: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for key in hidden {
        text.push_str(&one_line(key));
        text.push('\n');
    }
    fs::write(dir.join("props"), text).map_err(|_| "could not write the panel choices".to_owned())
}

/// The habit check-ins: a habit's name, and for each day it was done how many times. Not sealed.
/// Not sent. A second computer shows the same habits, from the note, with no history.
pub(super) fn load_habit_log(
    dir: &Path,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, u32>> {
    let mut found = std::collections::BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("habitlog")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let Some((key, days)) = line.split_once('\t') else {
            continue;
        };
        let mut counts = std::collections::BTreeMap::new();
        for pair in days.split(',') {
            if let Some((day, count)) = pair.split_once('=')
                && let Ok(count) = count.trim().parse::<u32>()
                && count > 0
            {
                counts.insert(day.trim().to_owned(), count);
            }
        }
        if !key.is_empty() && !counts.is_empty() {
            found.insert(key.to_owned(), counts);
        }
    }
    found
}

pub(super) fn store_habit_log(
    dir: &Path,
    log: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, u32>>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (key, counts) in log {
        if key.is_empty() || counts.is_empty() {
            continue;
        }
        let days: Vec<String> = counts
            .iter()
            .map(|(day, count)| format!("{day}={count}"))
            .collect();
        text.push_str(&one_line(key));
        text.push('\t');
        text.push_str(&days.join(","));
        text.push('\n');
    }
    fs::write(dir.join("habitlog"), text).map_err(|_| "could not write the check-ins".to_owned())
}

/// The note that was open, and the line the caret was on. Not sealed. Not sent.
pub(super) fn load_place(dir: &Path) -> Option<(String, usize)> {
    let text = fs::read_to_string(dir.join("place")).ok()?;
    let line = text.lines().nth(1)?;
    let (id, at) = line.split_once('\t')?;
    let at = at.trim().parse().ok()?;
    if id.is_empty() {
        None
    } else {
        Some((id.to_owned(), at))
    }
}

pub(super) fn store_place(dir: &Path, id: &str, line: usize) -> Result<(), String> {
    let text = format!("v1\n{}\t{line}\n", one_line(id));
    fs::write(dir.join("place"), text).map_err(|_| "could not write the place".to_owned())
}

/// The day a task was checked, on this computer. Key is the note id, a tab, and the task's words.
pub(super) fn load_done_on(dir: &Path) -> std::collections::BTreeMap<String, String> {
    let mut found = std::collections::BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("done")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let mut parts = line.splitn(3, '\t');
        let Some(day) = parts.next() else { continue };
        let Some(id) = parts.next() else { continue };
        let Some(words) = parts.next() else { continue };
        if !day.is_empty() && !id.is_empty() {
            found.insert(format!("{id}\t{words}"), day.to_owned());
        }
    }
    found
}

pub(super) fn store_done_on(
    dir: &Path,
    rows: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (key, day) in rows {
        let Some((id, words)) = key.split_once('\t') else {
            continue;
        };
        text.push_str(&one_line(day));
        text.push('\t');
        text.push_str(&one_line(id));
        text.push('\t');
        text.push_str(&one_line(words));
        text.push('\n');
    }
    fs::write(dir.join("done"), text).map_err(|_| "could not write done".to_owned())
}

/// An unsent line, per conversation. Not the log, and not sent.
pub(super) fn load_drafts(dir: &Path) -> std::collections::BTreeMap<String, String> {
    let mut found = std::collections::BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("drafts")) else {
        return found;
    };
    for line in text.lines().skip(1) {
        let Some((id, body)) = line.split_once('\t') else {
            continue;
        };
        if !id.is_empty() && !body.is_empty() {
            found.insert(id.to_owned(), unescape_draft(body));
        }
    }
    found
}

pub(super) fn store_drafts(
    dir: &Path,
    drafts: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let mut text = String::from("v1\n");
    for (id, body) in drafts {
        if id.is_empty() || body.trim().is_empty() {
            continue;
        }
        text.push_str(&one_line(id));
        text.push('\t');
        text.push_str(&escape_draft(body));
        text.push('\n');
    }
    fs::write(dir.join("drafts"), text).map_err(|_| "could not write drafts".to_owned())
}

fn escape_draft(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' | '\t' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_draft(text: &str) -> String {
    let mut out = String::new();
    let mut slash = false;
    for ch in text.chars() {
        if slash {
            out.push(if ch == 'n' { '\n' } else { ch });
            slash = false;
        } else if ch == '\\' {
            slash = true;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Whether the system asks for less motion. When the host cannot tell, it does not.
pub(super) fn system_reduces_motion() -> bool {
    ambient_cli::host().reduces_motion().unwrap_or(false)
}

/// Whether the system is set to dark. When the host cannot tell, dark.
pub(super) fn system_is_dark() -> bool {
    ambient_cli::host().prefers_dark().unwrap_or(true)
}

pub(super) fn export_notes(
    dir: &Path,
    notes: &[(String, String, String)],
) -> Result<PathBuf, String> {
    let dest = dir.join("export");
    fs::create_dir_all(&dest).map_err(|_| "could not write the export".to_owned())?;
    let mut used = std::collections::BTreeSet::new();
    for (id, title, body) in notes {
        let mut name = file_name(title);
        if name.is_empty() {
            name = id.chars().take(8).collect();
        }
        if !used.insert(name.clone()) {
            let short: String = id.chars().take(8).collect();
            name = format!("{name}-{short}");
        }
        let path = dest.join(format!("{name}.md"));
        let mut text = String::new();
        if !title.is_empty() {
            text.push_str("# ");
            text.push_str(title);
            text.push_str("\n\n");
        }
        text.push_str(body);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        fs::write(path, text).map_err(|_| "could not write the export".to_owned())?;
    }
    Ok(dest)
}

/// What a backup made.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct BackupReport {
    /// The folder the copy is in.
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
    /// How many older copies were cleared away to keep to the number asked for.
    pub removed: usize,
    /// Something went wrong clearing them. The copy itself was made.
    pub clear_failed: Option<String>,
}

/// A place to put copies when none has been chosen: a folder named `Aerodash backups` in the home
/// folder.
pub(super) fn default_backup_dir() -> PathBuf {
    backup_dir_in(ambient_cli::host().home_dir())
}

pub(super) fn backup_dir_in(home: Option<PathBuf>) -> PathBuf {
    home.map_or_else(
        || PathBuf::from("Aerodash backups"),
        |home| home.join("Aerodash backups"),
    )
}

/// A typed place, with a leading `~/` turned into the home folder.
pub(super) fn expand_home(typed: &str) -> PathBuf {
    expand_home_in(typed, ambient_cli::host().home_dir())
}

pub(super) fn expand_home_in(typed: &str, home: Option<PathBuf>) -> PathBuf {
    match (typed.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        (None, Some(home)) if typed == "~" => home,
        _ => PathBuf::from(typed),
    }
}

/// What a copy of the folder leaves out. `export` holds readable Markdown that a person made on
/// purpose, and putting it in a copy would defeat a passphrase on the key file. The search index
/// is rebuilt from the log. A lock or a write in progress means nothing in a copy.
fn left_out(at_top: bool, name: &str) -> bool {
    let temporary = std::path::Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lock") || ext.eq_ignore_ascii_case("part"));
    temporary || (at_top && (name == "export" || name.starts_with("search.db")))
}

/// Copy the notebook folder into `dest_root/name`.
///
/// The copy is made in `name.partial` and renamed when it is whole, so a copy that was cut short
/// never looks finished. A name that is taken gets `-2`, `-3`, and so on, and nothing already
/// there is touched. A symbolic link is not followed. The key file and the notes log are compared
/// with the originals, byte for byte, before the copy is called done.
///
/// A full copy holds the key file, and whoever has it can read the notes unless the key file is
/// wrapped. It also holds a recovery file when this notebook holds the root. A sealed copy holds
/// only the recovery file: the identity and the notes, sealed to a key made from the recovery
/// phrase, so it is unreadable without the phrase and safe in a folder that syncs to a cloud. It
/// has no attachments, since those are stored as they were added.
pub(super) fn backup_folder(
    src: &Path,
    dest_root: &Path,
    name: &str,
    sealed: bool,
) -> Result<BackupReport, String> {
    if !src.is_dir() {
        return Err("This notebook has no folder to copy.".to_owned());
    }
    if dest_root.as_os_str().is_empty() {
        return Err("Type where to put the copy.".to_owned());
    }
    let from = fs::canonicalize(src).map_err(|_| "Could not read this folder.".to_owned())?;
    // Where the copy would go, worked out before anything is made. A refused place leaves nothing
    // behind, least of all a folder inside the notebook.
    let wanted = resolved(dest_root).ok_or_else(|| "Could not read that folder.".to_owned())?;
    if wanted.starts_with(&from) {
        return Err("Choose a place outside the notebook folder.".to_owned());
    }
    fs::create_dir_all(dest_root).map_err(|_| "Could not make that folder.".to_owned())?;
    let root = fs::canonicalize(dest_root).map_err(|_| "Could not read that folder.".to_owned())?;
    if root.starts_with(&from) {
        return Err("Choose a place outside the notebook folder.".to_owned());
    }
    let mut finished = root.join(name);
    let mut taken = 2_u32;
    while finished.exists() {
        if taken > 999 {
            return Err("Too many copies with that name.".to_owned());
        }
        finished = root.join(format!("{name}-{taken}"));
        taken = taken.saturating_add(1);
    }
    let mut partial_name = finished.as_os_str().to_owned();
    partial_name.push(".partial");
    let partial = PathBuf::from(partial_name);
    if partial.exists() {
        fs::remove_dir_all(&partial)
            .map_err(|_| "Could not clear an unfinished copy.".to_owned())?;
    }
    make_private_dir(&partial)?;
    let mut files = 0_usize;
    let mut bytes = 0_u64;
    let made = if sealed {
        sealed_copy(&from, &partial, &mut files, &mut bytes)
    } else {
        copy_tree(&from, &partial, true, &mut files, &mut bytes).inspect(|()| {
            // A full copy carries a recovery file too, when this notebook holds the root. A
            // notebook that does not (a paired device) simply has none.
            if ambient_cli::write_recovery_file(&from, &partial.join("recovery")).is_ok() {
                files = files.saturating_add(1);
                bytes = bytes.saturating_add(
                    fs::metadata(partial.join("recovery")).map_or(0, |meta| meta.len()),
                );
            }
        })
    };
    let checked = made.and_then(|()| {
        if sealed {
            Ok(())
        } else {
            check_essentials(&from, &partial)
        }
    });
    if let Err(err) = checked {
        let _ = fs::remove_dir_all(&partial);
        return Err(err);
    }
    if fs::rename(&partial, &finished).is_err() {
        let _ = fs::remove_dir_all(&partial);
        return Err("Could not finish the copy.".to_owned());
    }
    Ok(BackupReport {
        path: finished,
        files,
        bytes,
        removed: 0,
        clear_failed: None,
    })
}

/// A sealed copy: the recovery file and a note saying what it is. Nothing else, so there is no key
/// file and no readable bytes in it.
fn sealed_copy(from: &Path, to: &Path, files: &mut usize, bytes: &mut u64) -> Result<(), String> {
    let held = ambient_cli::write_recovery_file(from, &to.join("recovery")).map_err(|err| {
        if err.to_string().contains("holds the root") {
            "A sealed copy can only be made by the window that holds the root. Use a full copy here."
                .to_owned()
        } else {
            "Could not make the recovery file.".to_owned()
        }
    })?;
    let note = format!(
        "This is a sealed copy of an Aerodash notebook: {held} events, locked with the recovery phrase.\n\nIt cannot be read without the 24 words. To restore it, open Settings, then Recovery, on any computer, type the 24 words, and choose this folder.\n\nIt holds no pictures or files that were added to notes, and no chats. A full copy holds those.\n"
    );
    fs::write(to.join("README.txt"), note).map_err(|_| "Could not make the copy.".to_owned())?;
    *files = files.saturating_add(2);
    *bytes = bytes.saturating_add(fs::metadata(to.join("recovery")).map_or(0, |meta| meta.len()));
    Ok(())
}

/// The real path of a place that may not exist yet: the nearest part that does exist, resolved,
/// and the rest added on. `None` for a path with `..` in the part that does not exist.
fn resolved(path: &Path) -> Option<PathBuf> {
    let mut at = if path.is_relative() {
        std::env::current_dir().ok()?.join(path)
    } else {
        path.to_path_buf()
    };
    let mut tail = Vec::new();
    loop {
        if let Ok(mut real) = fs::canonicalize(&at) {
            for part in tail.iter().rev() {
                real.push(part);
            }
            return Some(real);
        }
        tail.push(at.file_name()?.to_owned());
        at = at.parent()?.to_path_buf();
    }
}

/// A folder only its owner can open. The copy holds the key file.
fn make_private_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|_| "Could not make the copy.".to_owned())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn copy_tree(
    from: &Path,
    to: &Path,
    at_top: bool,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), String> {
    let cut = || "Could not copy everything.".to_owned();
    for entry in fs::read_dir(from).map_err(|_| cut())? {
        let entry = entry.map_err(|_| cut())?;
        let kind = entry.file_type().map_err(|_| cut())?;
        let name = entry.file_name();
        if kind.is_symlink() || left_out(at_top, &name.to_string_lossy()) {
            continue;
        }
        let target = to.join(&name);
        if kind.is_dir() {
            make_private_dir(&target)?;
            copy_tree(&entry.path(), &target, false, files, bytes)?;
        } else if kind.is_file() {
            let copied = fs::copy(entry.path(), &target).map_err(|_| cut())?;
            let landed = fs::metadata(&target).map_err(|_| cut())?.len();
            if landed != copied {
                return Err("A file was cut short while copying.".to_owned());
            }
            *files = files.saturating_add(1);
            *bytes = bytes.saturating_add(copied);
        }
    }
    Ok(())
}

/// The key file and the notes log are the two files a copy is useless without. Each is read back
/// and compared with the original. The copy is flushed to disk too, so pulling a drive out right
/// after does not leave half of it.
fn check_essentials(from: &Path, to: &Path) -> Result<(), String> {
    for name in ["key", "notes"] {
        let original = from.join(name);
        if !original.exists() {
            continue;
        }
        let mine = fs::read(&original).map_err(|_| "Could not check the copy.".to_owned())?;
        let theirs = fs::read(to.join(name)).map_err(|_| "Could not check the copy.".to_owned())?;
        if mine != theirs {
            return Err("The notes changed while copying. Try again.".to_owned());
        }
        fs::File::open(to.join(name))
            .and_then(|file| file.sync_all())
            .map_err(|_| "Could not save the copy to disk.".to_owned())?;
    }
    Ok(())
}

pub(super) fn wipe_folder(dir: &Path) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|_| "could not open the folder".to_owned())? {
        let path = entry
            .map_err(|_| "could not open the folder".to_owned())?
            .path();
        if path.is_dir() {
            fs::remove_dir_all(path).map_err(|_| "could not erase the folder".to_owned())?;
        } else {
            fs::remove_file(path).map_err(|_| "could not erase the folder".to_owned())?;
        }
    }
    Ok(())
}

fn parse_profile(text: &str) -> Profile {
    let mut profile = Profile::default();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("device=") {
            value.trim().clone_into(&mut profile.device);
        } else if let Some(value) = line.strip_prefix("name=") {
            value.trim().clone_into(&mut profile.name);
        } else if let Some(value) = line.strip_prefix("line=") {
            value.trim().clone_into(&mut profile.line);
        } else if let Some(value) = line.strip_prefix("theme=") {
            profile.appearance = Appearance::parse(value.trim());
        } else if let Some(value) = line.strip_prefix("seen=") {
            profile.seen = value.trim() != "no";
        } else if let Some(value) = line.strip_prefix("backup=") {
            value.trim().clone_into(&mut profile.backup_to);
        } else if let Some(value) = line.strip_prefix("backup_at=") {
            profile.backup_at = value.trim().parse().unwrap_or(0);
        } else if let Some(value) = line.strip_prefix("clock=") {
            profile.hour12 = value.trim() != "24";
        } else if let Some(value) = line.strip_prefix("week=") {
            profile.week_monday = value.trim() == "mon";
        } else if let Some(value) = line.strip_prefix("home_zone=") {
            value.trim().clone_into(&mut profile.home_zone);
        } else if let Some(value) = line.strip_prefix("backup_auto=") {
            profile.backup_plan.auto = value.trim() == "yes";
        } else if let Some(value) = line.strip_prefix("backup_every=") {
            profile.backup_plan.every = crate::backups::Every::parse(value.trim());
        } else if let Some(value) = line.strip_prefix("backup_sealed=") {
            profile.backup_plan.sealed = value.trim() == "yes";
        } else if let Some(value) = line.strip_prefix("backup_keep=") {
            profile.backup_plan.keep =
                crate::backups::clamp_keep(value.trim().parse().unwrap_or(5));
        } else if let Some(value) = line.strip_prefix("accent=") {
            profile.accent = crate::accent::Accent::parse(value.trim());
        } else if let Some(value) = line.strip_prefix("hide_done=") {
            profile.hide_done = value.trim() == "yes";
        } else if let Some(value) = line.strip_prefix("motion=") {
            profile.motion = Motion::parse(value.trim());
        } else if let Some(value) = line.strip_prefix("backup_problem=") {
            value.trim().clone_into(&mut profile.backup_problem);
        } else if let Some((key, value)) = line.split_once('=') {
            profile.writing.read(key.trim(), value.trim());
        }
    }
    profile
}

fn parse_seen(text: &str) -> Vec<(String, usize)> {
    let mut rows = Vec::new();
    for line in text.lines() {
        if line == "v1" || line.is_empty() {
            continue;
        }
        let Some((id, count)) = line.split_once('\t') else {
            continue;
        };
        let id = id.trim();
        let Ok(count) = count.trim().parse::<usize>() else {
            continue;
        };
        if id.is_empty() {
            continue;
        }
        rows.push((id.to_owned(), count));
    }
    rows
}

fn parse_names(text: &str) -> Vec<(String, String)> {
    let mut names = Vec::new();
    for line in text.lines() {
        if line == "v1" || line.is_empty() {
            continue;
        }
        let Some((id, name)) = line.split_once('\t') else {
            continue;
        };
        let id = id.trim();
        let name = name.trim();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        names.push((id.to_owned(), name.to_owned()));
    }
    names
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r', '\t'], " ").trim().to_owned()
}

fn file_name(title: &str) -> String {
    let mut out = String::new();
    for char in title.chars() {
        if char.is_ascii_alphanumeric() || char == '-' || char == ' ' {
            out.push(if char == ' ' { '-' } else { char });
        }
    }
    out.trim_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_backup_plan_and_a_problem_are_kept_and_an_old_profile_is_by_hand() {
        use super::{Profile, load_profile, parse_profile, store_profile};
        use crate::backups::{Every, Plan};
        let chosen = Plan {
            auto: true,
            every: Every::Daily,
            keep: 10,
            sealed: false,
        };
        let profile = Profile {
            backup_plan: chosen,
            backup_problem: "The drive is not there.".to_owned(),
            ..Profile::default()
        };
        let dir = std::env::temp_dir().join(format!("ambient-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        store_profile(&dir, &profile).expect("stored");
        let back = load_profile(&dir);
        assert_eq!(back.backup_plan, chosen);
        assert_eq!(back.backup_problem, "The drive is not there.");
        let _ = std::fs::remove_dir_all(&dir);
        // A profile from before has none of it, and it is by hand, as it was. A bad number is held.
        assert_eq!(parse_profile("v1\nname=x\n").backup_plan, Plan::BY_HAND);
        assert_eq!(parse_profile("backup_keep=0\n").backup_plan.keep, 1);
        assert_eq!(parse_profile("backup_keep=500\n").backup_plan.keep, 99);
        assert_eq!(parse_profile("backup_keep=many\n").backup_plan.keep, 5);
        assert!(parse_profile("backup_problem=\n").backup_problem.is_empty());
    }

    #[test]
    fn hide_done_is_kept_and_an_older_profile_shows_done_tasks() {
        use super::{Profile, load_profile, parse_profile, store_profile};
        let chosen = Profile {
            hide_done: true,
            ..Profile::default()
        };
        let dir = std::env::temp_dir().join(format!("ambient-hide-done-{}", std::process::id()));
        store_profile(&dir, &chosen).expect("store");
        assert!(load_profile(&dir).hide_done);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            !parse_profile(
                "v1
"
            )
            .hide_done
        );
    }

    #[test]
    fn the_motion_choice_is_kept_and_anything_else_follows_the_system() {
        use super::{Motion, Profile, load_profile, parse_profile, store_profile};
        let mut chosen = Profile::default();
        assert_eq!(chosen.motion, Motion::System);
        chosen.motion = Motion::Off;
        let dir = std::env::temp_dir().join(format!("ambient-motion-{}", std::process::id()));
        store_profile(&dir, &chosen).expect("store");
        assert_eq!(load_profile(&dir).motion, Motion::Off);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(parse_profile("v1\nmotion=on\n").motion, Motion::On);
        assert_eq!(parse_profile("v1\nmotion=banana\n").motion, Motion::System);
        assert_eq!(parse_profile("v1\n").motion, Motion::System);
    }

    #[test]
    fn the_writing_settings_are_kept_and_what_is_not_understood_is_the_default() {
        use super::{Density, Profile, WriteFont, WriteSize, WriteWidth, Writing, parse_profile};
        let chosen = Writing {
            font: WriteFont::Serif,
            size: WriteSize::Largest,
            width: WriteWidth::Wide,
            density: Density::Compact,
        };
        let profile = Profile {
            writing: chosen,
            ..Profile::default()
        };
        let dir = std::env::temp_dir().join(format!("ambient-writing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        super::store_profile(&dir, &profile).expect("stored");
        assert_eq!(super::load_profile(&dir).writing, chosen);
        let _ = std::fs::remove_dir_all(&dir);
        // An older profile has none of it, and a nonsense value is the usual look.
        assert_eq!(parse_profile("v1\nname=x\n").writing, Writing::default());
        let odd = parse_profile(
            "write_font=comic\nwrite_size=huge\nwrite_width=\nwrite_density=squashed\n",
        );
        assert_eq!(odd.writing, Writing::default());
        assert!(
            (WriteSize::Medium.px() - 17.0).abs() < f32::EPSILON,
            "medium is what it always was"
        );
        assert!((WriteWidth::Medium.px() - 720.0).abs() < f32::EPSILON);
        assert!((Density::Comfortable.leading() - 1.45).abs() < f32::EPSILON);
    }

    #[test]
    fn a_window_is_remembered_only_if_it_makes_sense() {
        use super::{WindowPlace, load_window, parse_window, store_window};
        let place = parse_window("v1\nsize=1100x700\nat=40,60\n").expect("a place");
        assert_eq!(
            place,
            WindowPlace {
                width: 1100.0,
                height: 700.0,
                at: Some((40.0, 60.0))
            }
        );
        // No corner is fine. A corner that is off any screen is dropped, and the size kept.
        assert_eq!(parse_window("size=900x600\n").expect("size").at, None);
        assert_eq!(
            parse_window("size=900x600\nat=-3000,20\n")
                .expect("size")
                .at,
            None
        );
        assert_eq!(
            parse_window("size=900x600\nat=99999,20\n")
                .expect("size")
                .at,
            None
        );
        // A size that is nothing, or enormous, or not a size, is not a window.
        for bad in [
            "size=10x10\n",
            "size=900000x600\n",
            "size=axb\n",
            "at=1,2\n",
            "",
            "size=900\n",
        ] {
            assert!(parse_window(bad).is_none(), "{bad:?}");
        }
        let dir = std::env::temp_dir().join(format!("ambient-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        assert!(load_window(&dir).is_none(), "none kept yet");
        store_window(&dir, place).expect("stored");
        assert_eq!(load_window(&dir), Some(place));
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::{Appearance, backup_folder, left_out, parse_names, parse_profile, parse_seen};

    #[test]
    fn time_settings_default_to_a_twelve_hour_clock_and_are_kept() {
        let older = parse_profile("v1\ndevice=laptop\n");
        assert!(
            older.hour12,
            "twelve hour unless the person chose otherwise"
        );
        assert!(!older.week_monday);
        assert!(older.home_zone.is_empty());
        let chosen = parse_profile("v1\nclock=24\nweek=mon\nhome_zone=America/Los_Angeles\n");
        assert!(!chosen.hour12 && chosen.week_monday);
        assert_eq!(chosen.home_zone, "America/Los_Angeles");
        assert!(parse_profile("v1\nclock=12\n").hour12);
        assert!(
            parse_profile("v1\nclock=garbage\n").hour12,
            "unreadable means the default"
        );
        assert!(!parse_profile("v1\nweek=garbage\n").week_monday);
    }

    #[test]
    fn profile_round_trip() {
        let parsed = parse_profile("v1\ndevice=laptop\nname=Ada\ntheme=system\n");
        assert_eq!(parsed.device, "laptop");
        assert_eq!(parsed.name, "Ada");
        assert_eq!(parsed.appearance, Appearance::System);
        assert!(parsed.seen);
    }

    #[test]
    fn a_missing_seen_line_counts_as_finished() {
        let parsed = parse_profile("v1\ndevice=laptop\nname=Ada\ntheme=dark\n");
        assert!(parsed.seen);
    }

    #[test]
    fn seen_no_is_an_unfinished_welcome() {
        let parsed = parse_profile("v1\nseen=no\n");
        assert!(!parsed.seen);
        assert!(parse_profile("v1\nseen=yes\n").seen);
    }

    #[test]
    fn seen_counts_skip_a_broken_line() {
        let rows = parse_seen("v1\nabc\t3\nnope\n\ndef\t0\n");
        assert_eq!(rows, vec![("abc".to_owned(), 3), ("def".to_owned(), 0)]);
    }

    #[test]
    fn names_skip_a_broken_line() {
        let names = parse_names("v1\nabc\tClinic\nnope\n\ndef\tHome\n");
        assert_eq!(
            names,
            vec![
                ("abc".to_owned(), "Clinic".to_owned()),
                ("def".to_owned(), "Home".to_owned())
            ]
        );
    }

    #[test]
    fn the_backup_place_and_time_are_remembered_and_older_profiles_have_none() {
        let parsed = parse_profile("v1\nbackup=/media/usb\nbackup_at=1700000000000\n");
        assert_eq!(parsed.backup_to, "/media/usb");
        assert_eq!(parsed.backup_at, 1_700_000_000_000);
        let older = parse_profile("v1\ndevice=laptop\nname=Ada\ntheme=dark\n");
        assert_eq!(older.backup_to, "");
        assert_eq!(older.backup_at, 0);
        assert_eq!(parse_profile("v1\nbackup_at=soon\n").backup_at, 0);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aerodash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        dir
    }

    fn put(dir: &std::path::Path, name: &str, bytes: &[u8]) {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent");
        }
        std::fs::write(path, bytes).expect("write");
    }

    fn folder_with_notes(root: &std::path::Path) -> std::path::PathBuf {
        let src = root.join("notebook");
        put(&src, "key", b"AMBK-key-bytes");
        put(&src, "notes", b"sealed-notes-bytes");
        put(&src, "names", b"v1\n");
        put(&src, "conversations/abc/log", b"sealed-chat");
        put(&src, "files/photo.png", &[7_u8; 5000]);
        // What a copy must leave out.
        put(&src, "export/Plan.md", b"# readable, no lock");
        put(&src, "search.db", b"index");
        put(&src, "search.db-journal", b"index");
        put(&src, "notes.lock", b"");
        put(&src, "notes.part", b"half a write");
        put(&src, "conversations/abc/log.lock", b"");
        src
    }

    #[test]
    fn a_backup_copies_what_is_needed_and_leaves_out_what_is_not() {
        let root = scratch("backup-copy");
        let src = folder_with_notes(&root);
        let dest = root.join("usb");
        let report = backup_folder(&src, &dest, "aerodash-2026-11-20-1200", false).expect("backup");
        assert!(
            report
                .path
                .starts_with(std::fs::canonicalize(&dest).expect("dest"))
        );
        // Everything a restore needs.
        for name in [
            "key",
            "notes",
            "names",
            "conversations/abc/log",
            "files/photo.png",
        ] {
            let was = std::fs::read(src.join(name)).expect("source");
            let now = std::fs::read(report.path.join(name)).expect("copy");
            assert_eq!(was, now, "{name}");
        }
        // And nothing it should not have.
        for name in [
            "export",
            "search.db",
            "search.db-journal",
            "notes.lock",
            "notes.part",
            "conversations/abc/log.lock",
        ] {
            assert!(!report.path.join(name).exists(), "{name} was copied");
        }
        assert_eq!(report.files, 5);
        assert_eq!(
            report.bytes,
            u64::try_from(14 + 18 + 3 + 11 + 5000).expect("small")
        );
        // The unfinished folder is gone, so only the finished copy is there.
        let names: Vec<_> = std::fs::read_dir(&dest)
            .expect("dest")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["aerodash-2026-11-20-1200"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_backup_can_be_opened_as_a_notebook() {
        let root = scratch("backup-open");
        let src = root.join("notebook");
        let book = ambient_cli::Notebook::create(&src).expect("create");
        let id = book.add("Plan", "buy oats").expect("add");
        let report = backup_folder(&src, &root.join("usb"), "copy", false).expect("backup");
        let copy = ambient_cli::Notebook::open(&report.path).expect("open the copy");
        let shown = copy.show(&id).expect("the note is in the copy");
        assert_eq!(shown.heads[0].body, "buy oats");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_backup_refuses_a_place_inside_the_notebook_and_a_missing_one() {
        let root = scratch("backup-refuse");
        let src = folder_with_notes(&root);
        let inside = src.join("backups");
        let refused = backup_folder(&src, &inside, "copy", false).expect_err("inside the notebook");
        assert!(refused.contains("outside"), "{refused}");
        assert!(
            !src.join("backups").exists(),
            "a refused place left a folder in the notebook"
        );
        // The same when the place is deeper than one level and none of it exists yet.
        let deep = src.join("a").join("b");
        assert!(backup_folder(&src, &deep, "copy", false).is_err());
        assert!(!src.join("a").exists());
        assert!(backup_folder(&src, std::path::Path::new(""), "copy", false).is_err());
        assert!(backup_folder(&root.join("missing"), &root.join("usb"), "copy", false).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_backup_never_overwrites_an_earlier_one() {
        let root = scratch("backup-twice");
        let src = folder_with_notes(&root);
        let dest = root.join("usb");
        let first = backup_folder(&src, &dest, "same", false).expect("first");
        put(&first.path, "marker", b"keep me");
        let second = backup_folder(&src, &dest, "same", false).expect("second");
        let third = backup_folder(&src, &dest, "same", false).expect("third");
        assert_ne!(first.path, second.path);
        assert_ne!(second.path, third.path);
        assert!(second.path.ends_with("same-2") && third.path.ends_with("same-3"));
        assert_eq!(
            std::fs::read(first.path.join("marker")).expect("marker"),
            b"keep me"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_backup_is_private_and_does_not_follow_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("backup-private");
        let src = folder_with_notes(&root);
        put(&root, "outside-secret", b"not part of the notebook");
        std::os::unix::fs::symlink(root.join("outside-secret"), src.join("link")).expect("link");
        let report = backup_folder(&src, &root.join("usb"), "copy", false).expect("backup");
        assert!(!report.path.join("link").exists(), "a link was followed");
        let mode = std::fs::metadata(&report.path)
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o077,
            0,
            "the copy folder is open to others: {mode:o}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_a_copy_leaves_out_is_only_that() {
        assert!(left_out(true, "export"));
        assert!(left_out(true, "search.db"));
        assert!(left_out(true, "search.db-wal"));
        assert!(left_out(false, "log.lock"));
        assert!(left_out(false, "notes.part"));
        // A folder named export deeper down is a user's, and is kept.
        assert!(!left_out(false, "export"));
        assert!(!left_out(true, "notes"));
        assert!(!left_out(true, "key"));
        assert!(!left_out(true, "dictionary"));
    }

    #[test]
    fn a_sealed_copy_holds_only_a_recovery_file_and_restores_with_the_phrase() {
        use ambient_cli::Notebook;
        let root = std::env::temp_dir().join(format!("ambient-sealed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let notebook = root.join("notebook");
        Notebook::create(&notebook).expect("create");
        Notebook::open(&notebook)
            .expect("open")
            .add("Market", "buy milk")
            .expect("add");
        // A sealed copy is two files, and neither is the key file or the notes log.
        let sealed = backup_folder(&notebook, &root.join("cloud"), "sealed", true).expect("sealed");
        let mut names: Vec<String> = std::fs::read_dir(&sealed.path)
            .expect("read")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(names, ["README.txt", "recovery"]);
        let recovery = std::fs::read(sealed.path.join("recovery")).expect("read");
        assert!(!recovery.windows(6).any(|window| window == b"Market"));
        // A full copy has the key file, the notes, and a recovery file too.
        let full = backup_folder(&notebook, &root.join("usb"), "full", false).expect("full");
        for name in ["key", "notes", "recovery"] {
            assert!(full.path.join(name).exists(), "{name}");
        }
        // The phrase and the sealed copy restore it, with a new device.
        let phrase = ambient_cli::recovery_phrase(&notebook).expect("phrase");
        let restored = root.join("restored");
        ambient_cli::restore_folder(&restored, &phrase, &sealed.path).expect("restore");
        let book = Notebook::open(&restored).expect("open");
        assert!(
            book.list()
                .expect("list")
                .iter()
                .any(|note| note.title == "Market")
        );
        // A paired device does not hold the root, so it cannot make a sealed copy and its full
        // copy simply has no recovery file.
        let device = root.join("device");
        let offer = ambient_cli::device_offer(&device, "other").expect("offer");
        Notebook::open(&notebook)
            .expect("open")
            .pair_device(&offer, "other")
            .expect("pair");
        assert!(backup_folder(&device, &root.join("cloud"), "refused", true).is_err());
        let plain = backup_folder(&device, &root.join("usb"), "device", false).expect("full");
        assert!(!plain.path.join("recovery").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
