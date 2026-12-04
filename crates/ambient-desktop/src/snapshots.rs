//! Names for the versions of a note, and a version set beside the note as it is now.
//!
//! A note already keeps every version. A name is a label on one of them, so that "before the
//! rewrite" can be found again. Names are kept on this computer, like the order of notes set by
//! hand: they are not sealed, not sent, and not part of the note. The comparison reads two
//! versions and changes neither.

use iced::widget::{column, container, row, space, text, text_input};
use iced::{Element, Fill, Length, Theme};

use super::{
    App, Message, field_style, ghost_label, ghost_label_owned, hairline, ink_of, serif, vscroll,
};
use crate::diff::{self, Mark};

impl App {
    /// The name given to a version, or nothing.
    pub(super) fn version_name(&self, version: &str) -> Option<&str> {
        self.version_names
            .get(version)
            .map(String::as_str)
            .filter(|name| !name.is_empty())
    }

    /// Start giving a version a name, with the one it has to begin with.
    pub(super) fn start_naming(&mut self, version: &str) {
        let have = self.version_name(version).unwrap_or_default().to_owned();
        self.version_naming = Some((version.to_owned(), have));
    }

    /// Keep what was typed as the version's name. Nothing typed takes the name away.
    pub(super) fn finish_naming(&mut self) {
        let Some((version, draft)) = self.version_naming.take() else {
            return;
        };
        let name = draft.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            self.version_names.remove(&version);
        } else {
            self.version_names.insert(version, name);
        }
        if let Err(err) = super::profile::store_version_names(&self.dir, &self.version_names) {
            self.say(&err);
        }
    }

    /// What the buttons of a version row are: read it, compare it, name it, and bring it back.
    pub(super) fn naming_row(&self, version: &str) -> Option<Element<'_, Message>> {
        let (on, draft) = self.version_naming.as_ref()?;
        if on != version {
            return None;
        }
        Some(
            row![
                text_input("A name, like before the rewrite", draft)
                    .id(iced::widget::Id::new("version-name"))
                    .on_input(Message::NameVersionDraft)
                    .on_submit(Message::NameVersionDone)
                    .padding([6, 8])
                    .size(13)
                    .style(field_style),
                ghost_label("Keep", Message::NameVersionDone),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center)
            .into(),
        )
    }

    /// The version being compared with the note as it is now, side by side.
    pub(super) fn compare_pane(&self, version: &str) -> Element<'_, Message> {
        let ink = self.ink();
        let back = ghost_label("Back to the versions", Message::CompareVersion(None));
        let (Some(old), Some(now)) = (
            self.versions.iter().find(|item| item.version == version),
            self.versions.iter().find(|item| item.current),
        ) else {
            return column![
                back,
                text("That version is not there any more.")
                    .size(14)
                    .color(ink.muted)
            ]
            .spacing(14)
            .into();
        };
        let words = |body: &str| ambient_cli::split_note_meta(body).0;
        let label = |item: &ambient_cli::NoteVersion| {
            let when = item.unix_ms.map_or_else(String::new, |at| {
                let found = super::clock::when(Some(at), &self.zone, super::clock::now_ms());
                format!("{} {}", found.day, found.time)
            });
            match self.version_name(&item.version) {
                Some(name) => format!("{name} · {when}"),
                None => when,
            }
        };
        let head = row![text("Compare").font(serif()).size(26).width(Fill), back]
            .spacing(12)
            .align_y(iced::Alignment::Center);
        let Some(rows) = diff::side_by_side(&words(&old.body), &words(&now.body)) else {
            return column![
                head,
                text("This note is too long to compare line by line.")
                    .size(14)
                    .color(ink.muted)
            ]
            .spacing(14)
            .into();
        };
        let differ = diff::changed(&rows);
        let said = if differ == 0 {
            "The words are the same.".to_owned()
        } else {
            format!(
                "{differ} {} differ.",
                if differ == 1 { "line" } else { "lines" }
            )
        };
        let side = |words: &str, mark: Mark, on_left: bool| -> Element<'_, Message> {
            let shown = if words.is_empty() { " " } else { words };
            container(text(shown.to_owned()).size(14))
                .width(Length::FillPortion(1))
                .padding([2, 8])
                .style(move |theme: &Theme| container::Style {
                    background: tint(theme, mark, on_left),
                    ..Default::default()
                })
                .into()
        };
        let mut lines = column![].spacing(0).width(Fill);
        for item in &rows {
            lines = lines.push(row![
                side(item.left.as_deref().unwrap_or(""), item.mark, true),
                side(item.right.as_deref().unwrap_or(""), item.mark, false),
            ]);
        }
        let titles = row![
            text(label(old))
                .size(13)
                .color(ink.muted)
                .width(Length::FillPortion(1)),
            text(format!(
                "Now · {}",
                label(now).split(" · ").last().unwrap_or("")
            ))
            .size(13)
            .color(ink.muted)
            .width(Length::FillPortion(1)),
        ];
        column![
            head,
            text(said).size(13).color(ink.muted),
            titles,
            hairline(),
            vscroll(lines).height(Fill).width(Fill),
            space().height(2),
        ]
        .spacing(8)
        .into()
    }

    /// The buttons that go with a version row besides Read and Restore.
    pub(super) fn version_extra(&self, item: &ambient_cli::NoteVersion) -> Element<'_, Message> {
        let name = if self.version_name(&item.version).is_some() {
            "Rename"
        } else {
            "Name"
        };
        let mut extra = row![ghost_label(
            name,
            Message::NameVersionStart(item.version.clone())
        )]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        if !item.current {
            extra = extra.push(ghost_label_owned(
                "Compare".to_owned(),
                Message::CompareVersion(Some(item.version.clone())),
            ));
        }
        extra.into()
    }

    /// The name of a version as a small label above its title.
    pub(super) fn version_badge(&self, version: &str) -> Option<Element<'_, Message>> {
        let name = self.version_name(version)?;
        Some(
            container(text(name.to_owned()).size(12))
                .padding([1, 8])
                .style(|theme: &Theme| {
                    let ink = ink_of(theme);
                    container::Style {
                        background: Some(iced::Background::Color(ink.accent)),
                        text_color: Some(ink.on_accent),
                        border: iced::Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .into(),
        )
    }
}

/// The wash behind one side of a row: red for what was taken out, green for what was put in.
fn tint(theme: &Theme, mark: Mark, on_left: bool) -> Option<iced::Background> {
    let ink = ink_of(theme);
    let (red, green) = (
        iced::Color::from_rgb8(0xB8, 0x4E, 0x3E),
        iced::Color::from_rgb8(0x3F, 0x9B, 0x5E),
    );
    let (colour, empty) = match (mark, on_left) {
        (Mark::Same, _) => return None,
        (Mark::Removed | Mark::Changed, true) => (red, false),
        (Mark::Added | Mark::Changed, false) => (green, false),
        (Mark::Removed, false) | (Mark::Added, true) => (ink.surface, true),
    };
    let alpha = if empty { 0.6 } else { 0.22 };
    Some(iced::Background::Color(iced::Color { a: alpha, ..colour }))
}
