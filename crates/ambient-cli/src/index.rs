//! SQLCipher FTS5 index for the native client.
//!
//! The sealed notes log stays the source of truth. This file is a projection.
//! It is not uploaded. The protocol store crate does not link SQLCipher.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use rusqlite::{Connection, params};

use crate::notes::CliError;

/// What the index holds for one note: the row it is in, and a digest of the text put there.
#[derive(Clone, Copy)]
struct Entry {
    row: i64,
    digest: u64,
}

struct Held {
    path: PathBuf,
    stamp: u64,
    conn: Connection,
    /// By note id. A change to the notes touches the rows of the notes that differ, not all of them.
    entries: HashMap<String, Entry>,
    next_row: i64,
}

fn held() -> &'static Mutex<Option<Held>> {
    static HELD: OnceLock<Mutex<Option<Held>>> = OnceLock::new();
    HELD.get_or_init(|| Mutex::new(None))
}

/// Note ids whose indexed text matches `query` as FTS5 tokens.
///
/// The database stays open for this process. The key derivation runs once
/// per folder, not on every keystroke. The rows are rewritten only when they change.
///
/// # Errors
///
/// Returns [`CliError`] when the database cannot be opened or the query cannot run.
pub(crate) fn match_ids(
    dir: &Path,
    key: &[u8; 32],
    rows: &[(String, String, String)],
    query: &str,
    stamp: u64,
) -> Result<Vec<String>, CliError> {
    let Some(match_query) = fts_query(query) else {
        return Err(CliError::message("query has no words"));
    };
    let path = dir.join("search.db");
    {
        let mut guard = held().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(open) = guard.as_mut()
            && open.path == path
        {
            if open.stamp != stamp {
                // Same index, newer notes: change the rows that differ. If that cannot be done,
                // the index is written again from the notes.
                if sync_rows(open, rows).is_err() {
                    let (entries, next_row) = rebuild(&open.conn, rows)?;
                    open.entries = entries;
                    open.next_row = next_row;
                }
                open.stamp = stamp;
            }
            return query_ids(&open.conn, &match_query);
        }
    }
    let conn = open_db(&path, key)?;
    let (entries, next_row) = rebuild(&conn, rows)?;
    let ids = query_ids(&conn, &match_query)?;
    *held().lock().unwrap_or_else(PoisonError::into_inner) = Some(Held {
        path,
        stamp,
        conn,
        entries,
        next_row,
    });
    Ok(ids)
}

fn digest_of(title: &str, body: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    title.hash(&mut hasher);
    body.hash(&mut hasher);
    hasher.finish()
}

/// Bring the open index to `rows` by removing the notes that are gone and writing again only the
/// ones that are new or whose text changed. One transaction, so a failure leaves nothing half done.
fn sync_rows(open: &mut Held, rows: &[(String, String, String)]) -> Result<(), CliError> {
    let fail = || CliError::message("could not update search index");
    let wanted: HashMap<&str, u64> = rows
        .iter()
        .map(|(id, title, body)| (id.as_str(), digest_of(title, body)))
        .collect();
    let gone: Vec<(String, i64)> = open
        .entries
        .iter()
        .filter(|(id, entry)| wanted.get(id.as_str()).is_none_or(|d| *d != entry.digest))
        .map(|(id, entry)| (id.clone(), entry.row))
        .collect();
    let fresh: Vec<&(String, String, String)> = rows
        .iter()
        .filter(|(id, _, _)| {
            open.entries
                .get(id)
                .is_none_or(|entry| wanted.get(id.as_str()) != Some(&entry.digest))
        })
        .collect();
    if gone.is_empty() && fresh.is_empty() {
        return Ok(());
    }
    open.conn.execute_batch("BEGIN").map_err(|_| fail())?;
    let mut next_row = open.next_row;
    let mut written: Vec<(String, Entry)> = Vec::with_capacity(fresh.len());
    let done = (|| {
        let mut remove = open
            .conn
            .prepare("DELETE FROM notes_fts WHERE rowid = ?1")?;
        for (_, row) in &gone {
            remove.execute(params![row])?;
        }
        let mut insert = open
            .conn
            .prepare("INSERT INTO notes_fts (rowid, id, title, body) VALUES (?1, ?2, ?3, ?4)")?;
        for (id, title, body) in fresh {
            next_row = next_row.saturating_add(1);
            insert.execute(params![next_row, id, title, body])?;
            written.push((
                id.clone(),
                Entry {
                    row: next_row,
                    digest: digest_of(title, body),
                },
            ));
        }
        Ok::<(), rusqlite::Error>(())
    })();
    if done
        .and_then(|()| open.conn.execute_batch("COMMIT"))
        .is_err()
    {
        let _ = open.conn.execute_batch("ROLLBACK");
        return Err(fail());
    }
    for (id, _) in gone {
        open.entries.remove(&id);
    }
    open.entries.extend(written);
    open.next_row = next_row;
    Ok(())
}

/// Query the open index when `stamp` still matches. `None` means the caller must rebuild.
pub(crate) fn match_fresh(
    dir: &Path,
    stamp: u64,
    query: &str,
) -> Option<Result<Vec<String>, CliError>> {
    let match_query = fts_query(query)?;
    let path = dir.join("search.db");
    let guard = held().lock().unwrap_or_else(PoisonError::into_inner);
    let open = guard.as_ref()?;
    if open.path != path || open.stamp != stamp {
        return None;
    }
    Some(query_ids(&open.conn, &match_query))
}

/// Write the whole index from `rows`, and say where each note went.
fn rebuild(
    conn: &Connection,
    rows: &[(String, String, String)],
) -> Result<(HashMap<String, Entry>, i64), CliError> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(id UNINDEXED, title, body, tokenize = 'unicode61');",
    )
    .map_err(|_| CliError::message("could not build search index"))?;
    // One transaction for the whole rebuild. Each insert used to commit on its own, and every
    // commit is a flush to disk, so a thousand notes meant a thousand flushes.
    conn.execute_batch("BEGIN; DELETE FROM notes_fts;")
        .map_err(|_| CliError::message("could not build search index"))?;
    let mut entries = HashMap::with_capacity(rows.len());
    let mut next_row = 0_i64;
    let filled = (|| {
        let mut insert =
            conn.prepare("INSERT INTO notes_fts (rowid, id, title, body) VALUES (?1, ?2, ?3, ?4)")?;
        for (id, title, body) in rows {
            next_row = next_row.saturating_add(1);
            insert.execute(params![next_row, id, title, body])?;
            entries.insert(
                id.clone(),
                Entry {
                    row: next_row,
                    digest: digest_of(title, body),
                },
            );
        }
        Ok::<(), rusqlite::Error>(())
    })();
    if filled.and_then(|()| conn.execute_batch("COMMIT")).is_err() {
        let _ = conn.execute_batch("ROLLBACK");
        return Err(CliError::message("could not build search index"));
    }
    Ok((entries, next_row))
}

fn query_ids(conn: &Connection, match_query: &str) -> Result<Vec<String>, CliError> {
    let mut select = conn
        .prepare("SELECT id FROM notes_fts WHERE notes_fts MATCH ?1")
        .map_err(|_| CliError::message("could not search notes"))?;
    let ids = select
        .query_map(params![match_query], |row| row.get(0))
        .map_err(|_| CliError::message("could not search notes"))?;
    let mut out = Vec::new();
    for id in ids {
        out.push(id.map_err(|_| CliError::message("could not search notes"))?);
    }
    Ok(out)
}

fn open_db(path: &Path, key: &[u8; 32]) -> Result<Connection, CliError> {
    match try_open(path, key) {
        Ok(conn) => Ok(conn),
        Err(err) if path.exists() => {
            std::fs::remove_file(path).map_err(|_| err)?;
            try_open(path, key)
        }
        Err(err) => Err(err),
    }
}

fn try_open(path: &Path, key: &[u8; 32]) -> Result<Connection, CliError> {
    let conn =
        Connection::open(path).map_err(|_| CliError::message("could not open search index"))?;
    let pragma = format!("PRAGMA key = \"x'{}'\";", hex_key(key));
    conn.execute_batch(&pragma)
        .map_err(|_| CliError::message("could not open search index"))?;
    conn.execute_batch("SELECT count(*) FROM sqlite_master;")
        .map_err(|_| CliError::message("could not open search index"))?;
    Ok(conn)
}

fn hex_key(key: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in key {
        out.push(hex_nibble(byte >> 4));
        out.push(hex_nibble(byte & 0x0f));
    }
    out
}

fn hex_nibble(nibble: u8) -> char {
    match nibble {
        0..=9 => char::from(b'0' + nibble),
        _ => char::from(b'a' + nibble.saturating_sub(10)),
    }
}

/// Quote each word so FTS5 cannot treat the user's text as an operator.
fn fts_query(raw: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut word = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            word.push(ch);
        } else if !word.is_empty() {
            parts.push(format!("\"{word}\""));
            word.clear();
        }
    }
    if !word.is_empty() {
        parts.push(format!("\"{word}\""));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" AND "))
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, open_db, query_ids, rebuild, sync_rows};

    fn row(id: &str, title: &str, body: &str) -> (String, String, String) {
        (id.to_owned(), title.to_owned(), body.to_owned())
    }

    fn ids(open: &Held, word: &str) -> Vec<String> {
        let mut found = query_ids(&open.conn, word).expect("search");
        found.sort();
        found
    }

    /// Its own database, so no other test's search can take the index from under it.
    #[test]
    fn a_change_to_the_notes_updates_only_the_notes_that_changed() {
        let dir = std::env::temp_dir().join(format!("ambient-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("search.db");
        let conn = open_db(&path, &[7_u8; 32]).expect("open");
        let mut rows = vec![
            row("a", "Apple", "red fruit"),
            row("b", "Bravo", "green leaf"),
            row("c", "Charlie", "red car"),
        ];
        let (entries, next_row) = rebuild(&conn, &rows).expect("rebuild");
        let mut open = Held {
            path,
            stamp: 1,
            conn,
            entries,
            next_row,
        };
        assert_eq!(ids(&open, "red"), ["a", "c"]);
        let (row_a, row_b, row_c) = (
            open.entries["a"].row,
            open.entries["b"].row,
            open.entries["c"].row,
        );

        // One note changes, one goes, one arrives.
        rows[1] = row("b", "Bravo", "red leaf now");
        rows.remove(0);
        rows.push(row("d", "Delta", "blue and red"));
        sync_rows(&mut open, &rows).expect("sync");
        assert_eq!(ids(&open, "red"), ["b", "c", "d"]);
        assert!(ids(&open, "fruit").is_empty(), "a is gone");
        assert!(ids(&open, "green").is_empty(), "b's old words are gone");
        // The note that did not change was not written again: it has the row it had.
        assert_eq!(open.entries["c"].row, row_c);
        assert!(
            open.entries["b"].row > row_c,
            "the changed one was written anew"
        );
        assert!(open.entries["d"].row > open.entries["b"].row);
        assert!(!open.entries.contains_key("a"));
        let _ = (row_a, row_b);

        // The same text again changes nothing at all, and a note can change back.
        let before = open.next_row;
        sync_rows(&mut open, &rows).expect("sync");
        assert_eq!(open.next_row, before, "nothing was written");
        rows[0] = row("b", "Bravo", "green leaf");
        sync_rows(&mut open, &rows).expect("sync");
        assert_eq!(ids(&open, "red"), ["c", "d"]);
        assert_eq!(ids(&open, "green"), ["b"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
