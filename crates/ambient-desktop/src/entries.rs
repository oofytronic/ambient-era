//! Reference entries: sections of a note that other notes can show.
//!
//! A note marked as a reference list (the hidden line `%%ambient-entries%%`) is read as entries.
//! An entry is a heading. Right under the heading, lines of `key: value` are its fields, and the
//! text after them, up to the next heading, is what it says:
//!
//! ```text
//! ## Maya Chen
//! aliases: Maya, Chen
//! role: lantern-keeper
//!
//! She keeps the harbor light, and the secret that it is not a light.
//! ```
//!
//! The `aliases` field is the words in other notes that stand for the entry. Nothing here is
//! about characters: a list of places, of terms, of recipes, or of anything is the same shape.
//! The format is plain Markdown, so it reads well anywhere, and the window edits it with a form.
//! This module reads and writes that text and knows nothing about the window.

use std::collections::BTreeSet;

/// One entry of a reference list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    /// The id of the note that holds the list.
    pub list: String,
    /// The heading's words.
    pub name: String,
    /// The line of the heading in the note's writing, counting from 0.
    pub line: usize,
    /// The words in other notes that stand for it, in the order written.
    pub aliases: Vec<String>,
    /// The other fields, in the order written.
    pub fields: Vec<(String, String)>,
    /// What it says, from after the fields to the next heading.
    pub body: String,
}

impl Entry {
    /// The single words that bring this entry up in the writing, lowercase: the heading when it
    /// is one word, and each alias that is one word. A name of several words is not matched in
    /// the prose, since it would also match its parts; it can still be an alias in pieces.
    pub(crate) fn words(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for each in std::iter::once(&self.name).chain(self.aliases.iter()) {
            let each = each.trim();
            if !each.is_empty()
                && !each.contains(char::is_whitespace)
                && each
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '\'' || c == '-')
            {
                let lower = each.to_lowercase();
                if !out.contains(&lower) {
                    out.push(lower);
                }
            }
        }
        out
    }
}

/// The level of a heading line and its words, or `None` if the line is not a heading.
fn heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let words = line.get(hashes..)?.strip_prefix(' ')?.trim();
    (!words.is_empty()).then_some((hashes, words))
}

/// A `key: value` field line: a short key of letters, digits, spaces, `-` and `_`.
fn field(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    let ok = !key.is_empty()
        && key.chars().count() <= 24
        && key.chars().next().is_some_and(char::is_alphabetic)
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_');
    ok.then_some((key, value.trim()))
}

fn is_aliases(key: &str) -> bool {
    key.eq_ignore_ascii_case("aliases")
}

/// The entries of a note's writing, in order. `list` is the note's id.
pub(crate) fn parse(prose: &str, list: &str) -> Vec<Entry> {
    let lines: Vec<&str> = prose.lines().collect();
    // Which lines are headings: not those inside a fenced block of code.
    let mut in_code = false;
    let heads: Vec<Option<&str>> = lines
        .iter()
        .map(|line| {
            if line.trim_start().starts_with("```") {
                in_code = !in_code;
                return None;
            }
            if in_code {
                return None;
            }
            heading(line).map(|(_, name)| name)
        })
        .collect();
    let is_head = |at: usize| heads.get(at).copied().flatten().is_some();
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let Some(name) = heads.get(at).copied().flatten() else {
            at += 1;
            continue;
        };
        let start = at;
        at += 1;
        let mut aliases: Vec<String> = Vec::new();
        let mut fields: Vec<(String, String)> = Vec::new();
        while let Some(&next) = lines.get(at) {
            let Some((key, value)) = field(next).filter(|_| !is_head(at)) else {
                break;
            };
            if is_aliases(key) {
                aliases.extend(
                    value
                        .split(',')
                        .map(str::trim)
                        .filter(|word| !word.is_empty())
                        .map(str::to_owned),
                );
            } else {
                fields.push((key.to_owned(), value.to_owned()));
            }
            at += 1;
        }
        let mut body: Vec<&str> = Vec::new();
        while let Some(&next) = lines.get(at) {
            if is_head(at) {
                break;
            }
            body.push(next);
            at += 1;
        }
        out.push(Entry {
            list: list.to_owned(),
            name: name.to_owned(),
            line: start,
            aliases,
            fields,
            body: body.join("\n").trim().to_owned(),
        });
    }
    out
}

/// The entry a line of the note is in: the last heading at or above it.
pub(crate) fn entry_at_line(entries: &[Entry], line: usize) -> Option<&Entry> {
    entries.iter().rev().find(|entry| entry.line <= line)
}

/// The writing with the fields of the entry whose heading is at `line` replaced by these. The
/// aliases go first. A field with no key is dropped, and a blank line is kept between the fields
/// and what the entry says, so the next field line is not read as one.
pub(crate) fn set_fields(
    prose: &str,
    line: usize,
    aliases: &[String],
    fields: &[(String, String)],
) -> Option<String> {
    let lines: Vec<&str> = prose.lines().collect();
    heading(lines.get(line)?)?;
    let mut end = line + 1;
    while lines.get(end).is_some_and(|next| field(next).is_some()) {
        end += 1;
    }
    let mut block: Vec<String> = Vec::new();
    let aliases: Vec<&str> = aliases
        .iter()
        .map(|word| word.trim())
        .filter(|word| !word.is_empty())
        .collect();
    if !aliases.is_empty() {
        block.push(format!("aliases: {}", aliases.join(", ")));
    }
    for (key, value) in fields {
        let key = key.trim();
        if !key.is_empty() && field(&format!("{key}: x")).is_some() && !is_aliases(key) {
            block.push(format!(
                "{key}: {}",
                value.split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
    }
    let mut out: Vec<String> = lines
        .get(..=line)?
        .iter()
        .map(|each| (*each).to_owned())
        .collect();
    let after = lines.get(end..).unwrap_or(&[]);
    let needs_gap = !block.is_empty()
        && after
            .first()
            .is_some_and(|next| !next.trim().is_empty() && heading(next).is_none());
    out.extend(block);
    if needs_gap {
        out.push(String::new());
    }
    out.extend(after.iter().map(|each| (*each).to_owned()));
    let mut text = out.join("\n");
    if prose.ends_with('\n') && !text.ends_with('\n') {
        text.push('\n');
    }
    Some(text)
}

/// The writing with a new entry on the end, and the line of its heading. The name is one line.
pub(crate) fn add(prose: &str, name: &str) -> Option<(String, usize)> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return None;
    }
    let mut text = prose.trim_end().to_owned();
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    let line = text.lines().count();
    text.push_str("## ");
    text.push_str(&name);
    text.push('\n');
    Some((text, line))
}

/// The writing with the entry at `line` renamed.
pub(crate) fn rename(prose: &str, line: usize, name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let lines: Vec<&str> = prose.lines().collect();
    let (level, _) = heading(lines.get(line)?)?;
    if name.is_empty() {
        return None;
    }
    let mut out: Vec<String> = lines.iter().map(|each| (*each).to_owned()).collect();
    *out.get_mut(line)? = format!("{} {name}", "#".repeat(level));
    let mut text = out.join("\n");
    if prose.ends_with('\n') {
        text.push('\n');
    }
    Some(text)
}

/// Whether a list applies to a note, by the groups they are in. A list with no group applies to
/// every note. One with groups applies to the notes in those groups and in the groups inside them.
pub(crate) fn applies(list_tags: &[String], note_tags: &[String]) -> bool {
    list_tags.is_empty()
        || list_tags
            .iter()
            .any(|tag| super::in_group(note_tags, &super::group_key(&super::tag_path(tag))))
}

/// The words of every entry given, as one set for the editor to look words up in.
pub(crate) fn word_set<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> BTreeSet<String> {
    entries.into_iter().flat_map(Entry::words).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "Some words first.\n\n## Maya Chen\naliases: Maya, Chen, The Keeper\nrole: lantern-keeper\nage: 34\n\nShe keeps the light.\nAnd a secret.\n\n### Harbor\nA place.\n\n```\n# not a heading\n```\n## Tom\n";

    #[test]
    fn a_heading_with_fields_and_words_is_an_entry() {
        let found = parse(LIST, "list");
        assert_eq!(found.len(), 3);
        let maya = &found[0];
        assert_eq!((maya.name.as_str(), maya.line), ("Maya Chen", 2));
        assert_eq!(maya.aliases, ["Maya", "Chen", "The Keeper"]);
        assert_eq!(
            maya.fields,
            [
                ("role".to_owned(), "lantern-keeper".to_owned()),
                ("age".to_owned(), "34".to_owned())
            ]
        );
        assert_eq!(maya.body, "She keeps the light.\nAnd a secret.");
        assert_eq!(found[1].name, "Harbor");
        assert_eq!(found[1].body, "A place.\n\n```\n# not a heading\n```");
        assert!(found[2].body.is_empty() && found[2].fields.is_empty());
    }

    #[test]
    fn only_single_words_bring_an_entry_up_in_the_writing() {
        let found = parse(LIST, "list");
        assert_eq!(
            found[0].words(),
            ["maya", "chen"],
            "a name of two words is not matched whole"
        );
        assert_eq!(found[2].words(), ["tom"]);
        let set = word_set(&found);
        assert!(set.contains("harbor") && set.contains("maya"));
    }

    #[test]
    fn the_fields_are_rewritten_in_place_and_the_rest_is_kept() {
        let out = set_fields(
            LIST,
            2,
            &["Maya".to_owned(), "M".to_owned()],
            &[("role".to_owned(), "keeper".to_owned())],
        )
        .expect("a heading");
        let again = parse(&out, "list");
        assert_eq!(again[0].aliases, ["Maya", "M"]);
        assert_eq!(again[0].fields, [("role".to_owned(), "keeper".to_owned())]);
        assert_eq!(again[0].body, "She keeps the light.\nAnd a secret.");
        assert_eq!(again.len(), 3);
        // No fields leaves the heading and the body, with the line after it kept apart.
        let bare = set_fields(LIST, 2, &[], &[]).expect("a heading");
        assert!(parse(&bare, "list")[0].fields.is_empty());
        assert!(bare.contains("## Maya Chen\n\nShe keeps"), "{bare}");
        // A line that is not a heading is not an entry.
        assert!(set_fields(LIST, 0, &[], &[]).is_none());
    }

    #[test]
    fn an_entry_can_be_added_and_renamed() {
        let (text, line) = add("One\n", "New  place").expect("a name");
        assert_eq!(parse(&text, "l")[0].name, "New place");
        assert_eq!(line, 2);
        let renamed = rename(&text, line, "Old place").expect("renamed");
        assert_eq!(parse(&renamed, "l")[0].name, "Old place");
        assert!(add("x", "  ").is_none());
        assert_eq!(
            entry_at_line(&parse(LIST, "l"), 7).map(|e| e.name.as_str()),
            Some("Maya Chen")
        );
    }

    #[test]
    fn a_list_with_groups_applies_to_the_notes_in_them() {
        let tags = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert!(applies(&[], &tags(&["Anything"])));
        assert!(applies(&tags(&["Book"]), &tags(&["Book/Part 1"])));
        assert!(!applies(&tags(&["Book"]), &tags(&["Shopping"])));
        assert!(!applies(&tags(&["Book"]), &[]));
    }
}
