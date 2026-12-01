//! Backups made for the person: when one is due, which old copies to let go of, and what to
//! say about where the copies go.
//!
//! Making the copy is `profile::backup_folder`, which is careful: it works in a partial folder,
//! checks the key file and the log against the originals, and never touches a copy that is
//! already there. This only decides when to ask for one, and what to clear away after. Nothing
//! here reads a clock or a disk except `prune`, which looks at one folder.

use std::path::Path;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// How often an automatic backup is made.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Every {
    Off,
    Daily,
    Weekly,
    Monthly,
}

impl Every {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "off" => Self::Off,
            "daily" => Self::Daily,
            "monthly" => Self::Monthly,
            _ => Self::Weekly,
        }
    }

    /// How long between two, in milliseconds. `None` for off. A month is thirty days.
    pub(crate) fn period_ms(self) -> Option<u64> {
        match self {
            Self::Off => None,
            Self::Daily => Some(DAY_MS),
            Self::Weekly => Some(7 * DAY_MS),
            Self::Monthly => Some(30 * DAY_MS),
        }
    }
}

/// What the person asked for. Where the copies go and when the last one was are kept beside it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Plan {
    /// Made by the program, while it is open.
    pub auto: bool,
    pub every: Every,
    /// How many copies to keep in the place, the newest. Never less than one.
    pub keep: u32,
    /// A sealed copy holds only a recovery file, which the recovery phrase opens, and leaves out
    /// the key file and the attachments. It is safe to leave in a folder that syncs to a cloud.
    pub sealed: bool,
}

impl Plan {
    /// What a new notebook is offered: automatic, weekly, the last five.
    pub(crate) const RECOMMENDED: Self = Self {
        auto: true,
        every: Every::Weekly,
        keep: 5,
        sealed: false,
    };

    /// What a notebook that has not chosen has: by hand, as it always was.
    pub(crate) const BY_HAND: Self = Self {
        auto: false,
        every: Every::Weekly,
        keep: 5,
        sealed: false,
    };

    /// Whether the program makes them, which needs both automatic and a rhythm.
    pub(crate) fn scheduled(self) -> bool {
        self.auto && self.every != Every::Off
    }
}

/// The number of copies kept, held to what makes sense: at least one, and not past a hundred.
pub(crate) fn clamp_keep(keep: u32) -> u32 {
    keep.clamp(1, 99)
}

/// Whether a backup is due. Never done: as soon as there is something to keep. Done: when the
/// rhythm has gone by since. Not scheduled: never.
pub(crate) fn due(plan: Plan, last_ms: u64, now_ms: u64, has_notes: bool) -> bool {
    let Some(period) = plan.every.period_ms().filter(|_| plan.auto) else {
        return false;
    };
    if last_ms == 0 {
        return has_notes;
    }
    now_ms.saturating_sub(last_ms) >= period
}

/// `aerodash-2026-11-28-1405`, or the same with `-2` after it when the name was taken. The name
/// a backup is given. Only a folder with a name like it is ever cleared away.
pub(crate) fn is_backup_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("aerodash-") else {
        return false;
    };
    let mut parts = rest.split('-');
    let digits = |part: Option<&str>, want: usize| {
        part.is_some_and(|p| p.len() == want && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let shape = digits(parts.next(), 4)
        && digits(parts.next(), 2)
        && digits(parts.next(), 2)
        && digits(parts.next(), 4);
    let extra = parts.next();
    let tail_ok = extra.is_none_or(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    shape && tail_ok && parts.next().is_none()
}

/// Of these names, the ones to let go of so that `keep` remain: the oldest backups. Names that
/// are not a backup's are never in it, and nothing is let go of if there are not more than
/// `keep`. A backup's name sorts by when it was made.
pub(crate) fn to_remove(names: &[String], keep: u32) -> Vec<String> {
    let mut ours: Vec<&String> = names.iter().filter(|name| is_backup_name(name)).collect();
    ours.sort();
    let keep = usize::try_from(clamp_keep(keep)).unwrap_or(1);
    let extra = ours.len().saturating_sub(keep);
    ours.into_iter().take(extra).cloned().collect()
}

/// Clear away the oldest backups in `root` so that `keep` remain. Returns how many went. Only a
/// real folder with a backup's name is touched. A link is not followed and a file is left.
///
/// # Errors
///
/// A short sentence, when the folder could not be read or an old copy could not be removed.
pub(crate) fn prune(root: &Path, keep: u32) -> Result<usize, String> {
    let entries =
        std::fs::read_dir(root).map_err(|_| "Could not look at the backup folder.".to_owned())?;
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir()
            && !kind.is_symlink()
            && let Some(name) = entry.file_name().to_str()
        {
            names.push(name.to_owned());
        }
    }
    let mut removed = 0;
    for name in to_remove(&names, keep) {
        std::fs::remove_dir_all(root.join(&name))
            .map_err(|_| "Could not remove an old copy. It may be in use.".to_owned())?;
        removed += 1;
    }
    Ok(removed)
}

/// Names that show a folder is copied to someone else's computers.
const SYNCED: [&str; 13] = [
    "dropbox",
    "google drive",
    "googledrive",
    "onedrive",
    "icloud",
    "nextcloud",
    "owncloud",
    "pcloud",
    "mega",
    "box sync",
    "sync.com",
    "seafile",
    "syncthing",
];

/// What to say about a place the copies go, so the person can do the safest thing. Empty when
/// there is nothing to add.
pub(crate) fn place_advice(path: &str) -> Vec<&'static str> {
    let lower = path.to_lowercase();
    let mut advice = Vec::new();
    if SYNCED.iter().any(|name| lower.contains(name)) {
        advice.push(
            "This looks like a folder that is copied to someone else's computers. A backup holds the key file. Lock the key file with a passphrase first, or choose a place that stays with you.",
        );
    }
    let removable = ["/media/", "/mnt/", "/run/media/", "/volumes/"]
        .iter()
        .any(|start| lower.starts_with(start));
    if !removable {
        advice.push(
            "A copy on this computer's own disk is lost with it. A USB drive or another disk keeps it safe from that. Keep one copy unplugged.",
        );
    }
    advice
}

#[cfg(test)]
mod tests {
    use super::{Every, Plan, clamp_keep, due, is_backup_name, place_advice, prune, to_remove};

    const DAY: u64 = 24 * 60 * 60 * 1000;

    #[test]
    fn a_new_notebook_is_offered_weekly_and_the_last_five_and_an_old_one_is_by_hand() {
        let recommended = std::hint::black_box(Plan::RECOMMENDED);
        assert!(recommended.auto);
        assert_eq!(recommended.every, Every::Weekly);
        assert_eq!(recommended.keep, 5);
        assert!(recommended.scheduled());
        let by_hand = std::hint::black_box(Plan::BY_HAND);
        assert!(!by_hand.auto && !by_hand.scheduled());
        // Automatic with the rhythm off is not scheduled either.
        let off = Plan {
            every: Every::Off,
            ..Plan::RECOMMENDED
        };
        assert!(!off.scheduled());
        for every in [Every::Off, Every::Daily, Every::Weekly, Every::Monthly] {
            assert_eq!(Every::parse(every.as_str()), every);
        }
        assert_eq!(Every::parse("sometimes"), Every::Weekly);
        assert_eq!((clamp_keep(0), clamp_keep(5), clamp_keep(500)), (1, 5, 99));
    }

    #[test]
    fn a_backup_is_due_when_the_rhythm_has_gone_by_and_only_when_automatic() {
        let weekly = Plan::RECOMMENDED;
        let now = 100 * DAY;
        assert!(
            !due(weekly, now - 6 * DAY, now, true),
            "six days is not a week"
        );
        assert!(due(weekly, now - 7 * DAY, now, true));
        assert!(due(
            Plan {
                every: Every::Daily,
                ..weekly
            },
            now - DAY,
            now,
            true
        ));
        assert!(!due(
            Plan {
                every: Every::Monthly,
                ..weekly
            },
            now - 29 * DAY,
            now,
            true
        ));
        assert!(due(
            Plan {
                every: Every::Monthly,
                ..weekly
            },
            now - 30 * DAY,
            now,
            true
        ));
        // Never done: when there is something to keep, and not before.
        assert!(due(weekly, 0, now, true));
        assert!(
            !due(weekly, 0, now, false),
            "an empty notebook has nothing to keep"
        );
        // By hand, or off, it is never due. A clock that went backwards is not a reason.
        assert!(!due(Plan::BY_HAND, 0, now, true));
        assert!(!due(
            Plan {
                every: Every::Off,
                ..weekly
            },
            0,
            now,
            true
        ));
        assert!(!due(weekly, now + DAY, now, true));
    }

    #[test]
    fn only_a_name_a_backup_is_given_is_a_backup_and_only_the_oldest_go() {
        for yes in [
            "aerodash-2026-11-28-1405",
            "aerodash-2026-11-28-1405-2",
            "aerodash-1999-01-01-0000-17",
        ] {
            assert!(is_backup_name(yes), "{yes}");
        }
        for no in [
            "aerodash-2026-11-28-1405.partial",
            "aerodash-2026-11-28",
            "aerodash-2026-11-28-1405-",
            "aerodash-2026-11-28-1405-x",
            "aerodash-2026-11-28-1405-2-3",
            "aerodash-latest",
            "Aerodash backups",
            "photos",
            "my-aerodash-2026-11-28-1405",
            "",
        ] {
            assert!(!is_backup_name(no), "{no}");
        }
        let names: Vec<String> = [
            "aerodash-2026-11-28-1405-2",
            "aerodash-2026-11-28-1405",
            "aerodash-2026-11-20-0900",
            "aerodash-2026-12-01-0800",
            "photos",
            "aerodash-2026-11-28-1405.partial",
        ]
        .iter()
        .map(|n| (*n).to_owned())
        .collect();
        assert_eq!(
            to_remove(&names, 2),
            ["aerodash-2026-11-20-0900", "aerodash-2026-11-28-1405"]
        );
        assert!(
            to_remove(&names, 4).is_empty(),
            "four are kept, and the rest are not ours"
        );
        assert!(to_remove(&names, 99).is_empty());
        // One is the least that is ever kept, whatever is asked.
        assert_eq!(to_remove(&names, 0).len(), 3);
    }

    #[test]
    fn pruning_clears_the_oldest_folders_and_touches_nothing_else() {
        let root = std::env::temp_dir().join(format!("ambient-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for name in [
            "aerodash-2026-11-01-0900",
            "aerodash-2026-11-08-0900",
            "aerodash-2026-11-15-0900",
            "aerodash-2026-11-22-0900",
            "aerodash-2026-11-29-0900.partial",
            "photos",
        ] {
            std::fs::create_dir_all(root.join(name)).expect("dir");
            std::fs::write(root.join(name).join("a"), b"x").expect("file");
        }
        // A file with a backup's name is not a folder, and is left.
        std::fs::write(root.join("aerodash-2026-10-01-0900"), b"a file").expect("file");
        assert_eq!(prune(&root, 2).expect("pruned"), 2);
        assert!(!root.join("aerodash-2026-11-01-0900").exists());
        assert!(!root.join("aerodash-2026-11-08-0900").exists());
        assert!(root.join("aerodash-2026-11-15-0900").is_dir());
        assert!(root.join("aerodash-2026-11-22-0900").is_dir());
        assert!(
            root.join("aerodash-2026-11-29-0900.partial").is_dir(),
            "an unfinished copy is not counted"
        );
        assert!(root.join("photos").is_dir());
        assert!(root.join("aerodash-2026-10-01-0900").is_file());
        assert_eq!(prune(&root, 2).expect("again"), 0, "nothing more to do");
        assert!(prune(&root.join("missing"), 2).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn advice_says_what_is_risky_about_a_place() {
        assert!(
            place_advice("/home/me/Dropbox/backups")
                .iter()
                .any(|a| a.contains("someone else's computers"))
        );
        assert!(
            place_advice("/home/me/Google Drive/b")
                .iter()
                .any(|a| a.contains("someone else's computers"))
        );
        assert!(
            place_advice("/home/me/Aerodash backups")
                .iter()
                .any(|a| a.contains("own disk"))
        );
        // A drive that is plugged in is the good place, and has nothing to say.
        assert!(place_advice("/run/media/me/USB/backups").is_empty());
        assert!(place_advice("/media/me/disk").is_empty());
        assert!(place_advice("/Volumes/Backup").is_empty());
        // A synced folder on a plugged-in drive still has the one to say.
        assert_eq!(place_advice("/media/me/Dropbox").len(), 1);
    }
}
