//! Notes, devices, and conversations on one machine.
//!
//! `init`, `add`, `edit`, `list`, `search`, and `show` talk to a directory.
//! The directory holds `key` (mode 0600) and `notes` (wire events sealed with
//! ChaCha20-Poly1305). A paired device does not hold the root. This is not the
//! OS keystore, and it does not claim forward secrecy.
//!
//! The desktop window calls the functions below. It does not seal events or
//! speak the relay JSON itself.

use std::path::Path;

mod draft;
mod fileblob;
mod host;
mod index;
mod keys;
mod notes;
mod session;
mod sync;

pub use draft::{Draft, Shortcut, shortcut};
pub use host::{
    BareHost, Host, MacHost, TimeZone, UnixHost, host, is_png, loopback_store_dir, set_host,
    system_host,
};
pub use notes::{CliError, run};
pub use session::{
    DELETED_BODY, DeletedNote, DeviceLine, NoteMeta, NoteSnap, NoteSummary, NoteVersion, Notebook,
    ShownHead, ShownNote, clean_link, clean_one_line, clean_ref, join_meta, join_note_meta,
    join_note_tags, note_is_deleted, random_name, split_note_meta, split_note_tags,
};

pub use sync::{INTRODUCTION, NetMode, NetSetting, check_relay_url};

/// Loopback relay the window starts. Cleartext. Not a public deployment.
pub const LOOPBACK_URL: &str = "ws://127.0.0.1:8787";

/// Bind `127.0.0.1:8787` and serve in the background.
///
/// # Errors
///
/// Returns [`CliError`] when that address is already taken.
pub fn start_loopback_relay() -> Result<(), CliError> {
    sync::start_loopback()
}

/// Ask the relay this process started to stop. The port frees after the accept loop notices.
///
/// # Errors
///
/// Returns [`CliError`] when this process did not bind the relay.
pub fn stop_loopback_relay() -> Result<(), CliError> {
    sync::stop_loopback()
}

/// True when this process bound the loopback relay and has not stopped it.
#[must_use]
pub fn loopback_is_ours() -> bool {
    sync::relay_is_ours()
}

/// True when a local event has not been sealed to another member, or the recovery copy is behind.
///
/// # Errors
///
/// Returns [`CliError`] when the folder cannot be opened.
pub fn has_unsent(dir: &Path) -> Result<bool, CliError> {
    sync::has_unsent(dir)
}

/// Create a paired folder and return the device offer. The folder does not hold the root.
///
/// # Errors
///
/// Returns [`CliError`] when the folder already has a key, or the offer cannot be encoded.
pub fn device_offer(dir: &Path, label: &str) -> Result<String, CliError> {
    sync::device(dir, label)
}

/// Push and pull sealed events through `url`.
///
/// # Errors
///
/// Returns [`CliError`] when the relay cannot be reached or a log cannot be written.
pub fn sync_folder(dir: &Path, url: &str) -> Result<String, CliError> {
    sync::sync(dir, url)
}

/// Push and pull through the relay this folder remembers.
///
/// This computer is the default. A pinned relay is tried before its backup.
/// The introduction list is tried when that mode is selected. A failure to
/// reach one relay tries the next. The note log is not touched by a failure.
///
/// # Errors
///
/// Returns [`CliError`] when no relay answers, or a log cannot be written.
pub fn sync_notebook(dir: &Path) -> Result<String, CliError> {
    sync::sync_auto(dir)
}

/// Full sync, except one conversation the window is already pulling.
///
/// `skip` is that conversation's Space id. `None` syncs every mailbox.
/// The note log is still read. Passing a missing id syncs everything.
///
/// # Errors
///
/// Returns [`CliError`] when no relay answers, or a log cannot be written.
pub fn sync_notebook_except(dir: &Path, skip: Option<&str>) -> Result<String, CliError> {
    sync::sync_auto_except(dir, skip)
}

/// Push and pull one conversation through the relay this folder remembers.
///
/// The note log is not read. A failure to reach the relay does not write it.
///
/// # Errors
///
/// Returns [`CliError`] when that conversation does not exist, no relay answers, or the chat log cannot be written.
pub fn sync_conversation(dir: &Path, id: &str) -> Result<String, CliError> {
    sync::sync_chat_auto(dir, id)
}

/// The folder's relay choice. Missing file means this computer.
///
/// # Errors
///
/// Returns [`CliError`] when the file cannot be read.
pub fn net_setting(dir: &Path) -> Result<NetSetting, CliError> {
    sync::read_setting(dir)
}

/// Remember how this folder reaches a relay. An address off this computer has to be `wss`.
///
/// # Errors
///
/// Returns [`CliError`] when the address is refused or the file cannot be written.
pub fn set_net_setting(dir: &Path, setting: &NetSetting) -> Result<(), CliError> {
    sync::write_setting(dir, setting)
}

/// This folder's contact card. Not a device offer. Do not pass it to [`Notebook::pair_device`].
///
/// # Errors
///
/// Returns [`CliError`] when the card cannot be read or written.
pub fn contact_card(dir: &Path) -> Result<String, CliError> {
    sync::card(dir)
}

/// A shareable link for this folder's contact card.
///
/// The link is `ambient://contact/` followed by the same base64url the card uses.
/// Scanning a QR of this link, or pasting the link, starts a conversation the same way the raw card does.
///
/// # Errors
///
/// Returns [`CliError`] when the card cannot be read.
pub fn contact_link(dir: &Path) -> Result<String, CliError> {
    let (name, line) = profile_claim(dir);
    sync::link(dir, &name, &line)
}

/// This folder's contact signing key, hex. The same key that signs the name on the link.
///
/// # Errors
///
/// Returns [`CliError`] when the card cannot be read.
pub fn contact_key(dir: &Path) -> Result<String, CliError> {
    sync::signing_hex(dir)
}

/// A name and one line carried on a contact link, when the signature matches that card.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OfferedCard {
    /// Signing key, hex.
    pub key: String,
    /// The name they offer. Empty is not returned.
    pub name: String,
    /// One line. Empty when they left it blank.
    pub line: String,
}

/// The signed name on a contact link. `None` when the link has none, or the signature does not match.
#[must_use]
pub fn offered_card(text: &str) -> Option<OfferedCard> {
    sync::offered(text)
}

fn profile_claim(dir: &Path) -> (String, String) {
    let Ok(text) = std::fs::read_to_string(dir.join("profile")) else {
        return (String::new(), String::new());
    };
    let mut name = String::new();
    let mut line = String::new();
    for row in text.lines() {
        if let Some(value) = row.strip_prefix("name=") {
            value.trim().clone_into(&mut name);
        } else if let Some(value) = row.strip_prefix("line=") {
            value.trim().clone_into(&mut line);
        }
    }
    (name, line)
}

/// Open a conversation with the other person's card. Returns the Space id.
///
/// A folder may hold more than one conversation. Each one has its own contact key.
///
/// # Errors
///
/// Returns [`CliError`] when the card is this device, that invite was already used, or the log cannot be written.
pub fn start_conversation(dir: &Path, card: &str) -> Result<String, CliError> {
    sync::talk(dir, card)
}

/// Append one chat message to the only conversation. It stays local until [`sync_folder`].
///
/// # Errors
///
/// Returns [`CliError`] when there is not exactly one conversation or the message is too long.
pub fn send_chat(dir: &Path, text: &str) -> Result<(), CliError> {
    sync::say(dir, text)
}

/// Append one chat message to the conversation `id`.
///
/// # Errors
///
/// Returns [`CliError`] when that conversation does not exist or the message is too long.
pub fn send_chat_in(dir: &Path, id: &str, text: &str) -> Result<(), CliError> {
    sync::say_in(dir, id, text)
}

/// Append one chat message that cites a note.
///
/// `cite` is the note id, or `None`. The text is still a copy. The citation
/// grants no key and no later edits.
///
/// # Errors
///
/// Returns [`CliError`] when that conversation does not exist, the message is
/// too long, or `cite` is not a note id.
pub fn send_chat_citing(
    dir: &Path,
    id: &str,
    text: &str,
    cite: Option<&str>,
) -> Result<(), CliError> {
    sync::say_citing(dir, id, text, cite)
}

/// Message texts in the only conversation. Empty when there is none.
///
/// # Errors
///
/// Returns [`CliError`] when there is more than one conversation or the log cannot be opened.
pub fn chat_lines(dir: &Path) -> Result<Vec<String>, CliError> {
    let text = sync::hear(dir)?;
    Ok(text
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// One conversation. `id` is the Space id. `label` is a short local name for the other key, not a global user id. `other` is the start of that key, so a rename can keep it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConversationSummary {
    /// Hex Space id.
    pub id: String,
    /// Short label for the other member. A group is "{n} people".
    pub label: String,
    /// First bytes of the other member's key, hex. Empty when unknown.
    pub other: String,
    /// How many member keys the conversation has now.
    pub members: usize,
    /// True when this folder's card for the conversation started it.
    pub started: bool,
    /// Signing keys of the other members, hex, sorted. Not names.
    pub others: Vec<String>,
}

/// Conversations in this folder, in storage order.
///
/// # Errors
///
/// Returns [`CliError`] when a chat log cannot be opened.
pub fn list_conversations(dir: &Path) -> Result<Vec<ConversationSummary>, CliError> {
    Ok(sync::conversations(dir)?
        .into_iter()
        .map(|chat| ConversationSummary {
            id: chat.id,
            label: chat.label,
            other: chat.other,
            members: chat.members,
            started: chat.started,
            others: chat.others,
        })
        .collect())
}

/// Add a person to one conversation. The starter's folder signs it.
///
/// `card` is their contact link or the raw card. The bytes stay here until the next sync.
///
/// # Errors
///
/// Returns [`CliError`] when this folder did not start the conversation, the person is blocked,
/// the conversation is full, or the card is rejected.
pub fn add_member_in(dir: &Path, id: &str, card: &str) -> Result<(), CliError> {
    sync::add_member_in(dir, id, card)
}

/// Remove a person from one conversation. The starter's folder signs it.
///
/// `key` is their signing key in hex, or a contact link. They keep what was already sealed to them.
///
/// # Errors
///
/// Returns [`CliError`] when this folder did not start the conversation, the person is not in it,
/// or the log cannot be written.
pub fn remove_member_in(dir: &Path, id: &str, key: &str) -> Result<(), CliError> {
    sync::remove_member_in(dir, id, key)
}

/// Remember a signing key this computer will not invite. The file stays here and is not sent.
///
/// `key` is their signing key in hex, or a contact link. Conversations they are already in stay.
///
/// # Errors
///
/// Returns [`CliError`] when the key is rejected or the file cannot be written.
pub fn block_key(dir: &Path, key: &str) -> Result<(), CliError> {
    sync::block_key(dir, key)
}

/// One chat message for the window, oldest first.
///
/// `unix_ms` is the envelope's advisory clock. It is not the order of the log.
/// The vec is already in reading order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatMessage {
    /// Message text. A copy, not a grant.
    pub text: String,
    /// Advisory unix milliseconds. `None` when the event did not set one.
    pub unix_ms: Option<u64>,
    /// True when this folder's contact card for that conversation signed it.
    pub mine: bool,
    /// Signing key that sent it, hex. A local name is not stored here.
    pub sender: String,
    /// Note id this message cites, hex. Empty when the message cites nothing.
    pub cite: Option<String>,
    /// Id of the `msg.put` event, hex. A reaction names a message by this.
    pub id: String,
    /// Reactions on this message, in the order each was first given.
    pub reactions: Vec<Reaction>,
}

/// One kind of reaction on a message: the mark, how many people gave it, and whether this
/// folder's contact card is one of them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reaction {
    /// The mark: a short word or symbol, at most 8 characters.
    pub mark: String,
    /// How many people have given it.
    pub count: usize,
    /// Whether this folder's contact card is one of them.
    pub mine: bool,
}

/// The text of the hidden message that puts a reaction on a message or takes it off, to be sent
/// like any message. The window sends it through its own queue.
///
/// # Errors
///
/// Returns [`CliError`] when `message` is not an event id or the mark is not allowed, as for
/// [`react_in`].
pub fn reaction_message(message: &str, mark: &str, on: bool) -> Result<String, CliError> {
    sync::reaction_text(message, mark, on)
}

/// Put a reaction on a message, or take yours off. A reaction is a hidden message in the
/// conversation (see ADR-0009), so it syncs like any other and shows nowhere as a message.
///
/// # Errors
///
/// Returns [`CliError`] when the conversation does not exist, `message` is not an event id, or the
/// mark is empty, longer than 8 characters, or has a space or a `%` in it.
pub fn react_in(dir: &Path, id: &str, message: &str, mark: &str, on: bool) -> Result<(), CliError> {
    let text = sync::reaction_text(message, mark, on)?;
    sync::say_in(dir, id, &text)
}

/// Message texts in one conversation, oldest first.
///
/// A message that contains a newline is split across strings. The window uses
/// [`chat_messages_in`] so one message stays one bubble.
///
/// # Errors
///
/// Returns [`CliError`] when that conversation does not exist.
pub fn chat_lines_in(dir: &Path, id: &str) -> Result<Vec<String>, CliError> {
    let text = sync::hear_in(dir, id)?;
    Ok(text
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Messages in one conversation, oldest first.
///
/// # Errors
///
/// Returns [`CliError`] when that conversation does not exist.
pub fn chat_messages_in(dir: &Path, id: &str) -> Result<Vec<ChatMessage>, CliError> {
    sync::messages_in(dir, id)
}

/// Changes when a conversation log changes. Stats only. `None` if a log cannot be stated.
#[must_use]
pub fn conversation_generation(dir: &Path) -> Option<u64> {
    sync::conversation_generation(dir)
}

/// Wrap the key file with a passphrase. The passphrase is not the root and not a passkey.
///
/// # Errors
///
/// Returns [`CliError`] when the passphrase is shorter than 8 characters, or the folder is locked
/// in this process.
pub fn set_folder_unlock(dir: &Path, passphrase: &str) -> Result<(), CliError> {
    keys::set_unlock(dir, passphrase)
}

/// Whether the key file in this folder is wrapped with a passphrase.
///
/// A copy of the folder holds the key file. When it is not wrapped, anyone who gets the copy can
/// read the notes.
#[must_use]
pub fn folder_key_is_wrapped(dir: &Path) -> bool {
    keys::is_wrapped(dir)
}

/// Unlock a wrapped key file for this process. The unwrapped root is not written back to disk.
///
/// # Errors
///
/// Returns [`CliError`] when the passphrase is wrong or this folder is not wrapped.
pub fn unlock_folder(dir: &Path, passphrase: &str) -> Result<(), CliError> {
    keys::unlock(dir, passphrase)
}

/// The recovery phrase for this notebook. Only the root folder has one.
///
/// # Errors
///
/// Returns [`CliError`] when this folder does not hold the root or the phrase cannot be encoded.
pub fn recovery_phrase(dir: &Path) -> Result<String, CliError> {
    let local = keys::open(dir)?;
    let Some(_identity) = &local.identity else {
        return Err(CliError::message(
            "only the root folder has a recovery phrase",
        ));
    };
    // The root is not stored in Identity; we need to re-read it.
    // For v0.1 we re-derive from the key file.
    let bytes =
        std::fs::read(&local.key_path).map_err(|_| CliError::message("missing key file"))?;
    if bytes.get(4) != Some(&1) {
        return Err(CliError::message("paired device has no recovery phrase"));
    }
    let root = keys::copy32_pub(&bytes, 5)?;
    keys::recovery_phrase(&root)
}

/// Restore a new folder from the recovery phrase and a recovery file.
///
/// `source` is a recovery file, or a folder that holds one called `recovery`, such as a backup.
/// The new folder gets a new device key. Nothing is made if the file does not open with this
/// phrase.
///
/// # Errors
///
/// Returns [`CliError`] when the phrase is bad, there is no recovery file, or none of it opens.
pub fn restore_folder(dir: &Path, phrase: &str, source: &Path) -> Result<(), CliError> {
    sync::restore(dir, phrase, source)
}

/// Write a recovery file for the notebook in `dir` to `dest`, whole or not at all, and say how
/// many events it holds. The events are sealed to a key made from the recovery phrase, so the file
/// is unreadable without the phrase. Only a notebook that holds the root can make one.
///
/// # Errors
///
/// Returns [`CliError`] when the notebook does not hold the root, has nothing yet, or the file
/// cannot be written.
pub fn write_recovery_file(dir: &Path, dest: &Path) -> Result<usize, CliError> {
    sync::write_recovery_file(dir, dest)
}
