//! Push and pull sealed events through a relay.
//!
//! The notes window calls the wrappers in the crate root. It does not seal here.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use ambient_events::{encode_unsigned, sign_wire, verify};
use ambient_identity::{
    decode_pair_offer_text, device_from_seeds, encode_pair_offer, pair_offer_text,
};
use ambient_spaces::{
    ChatLine, GenesisMember, MAX_MEMBERS, conversation_genesis_payload, member_add_payload,
    member_remove_payload, msg_put_citing, open_blob, project_conversation, seal_blob,
};
use ambient_store::{StoreError, log_stamp, read_log, write_log, write_log_if};
use ambient_transport::{Request, Response, decode_response, encode_request};
use tungstenite::Message;

use sha2::{Digest, Sha256};

use crate::keys::{self, Local};
use crate::notes::CliError;
use crate::session::Notebook;
use crate::session::{WRITE_TRIES, pause_before_retry};

pub(crate) fn start_loopback() -> Result<(), CliError> {
    let dir = loopback_store();
    ambient_relay::Relay::open(&dir)
        .map_err(|_| CliError::message("could not open the relay store"))?;
    let listener = std::net::TcpListener::bind("127.0.0.1:8787")
        .map_err(|_| CliError::message("relay already running on 127.0.0.1:8787"))?;
    let generation = RELAY_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    RELAY_OURS.store(true, std::sync::atomic::Ordering::SeqCst);
    std::thread::spawn(move || {
        let _ = ambient_relay::serve_until(&listener, &RELAY_GEN, generation, &dir);
        if RELAY_GEN.load(std::sync::atomic::Ordering::SeqCst) == generation {
            RELAY_OURS.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    });
    Ok(())
}

pub(crate) fn stop_loopback() -> Result<(), CliError> {
    if !RELAY_OURS.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(CliError::message("this window did not start the relay"));
    }
    RELAY_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    RELAY_OURS.store(false, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

pub(crate) fn relay_is_ours() -> bool {
    RELAY_OURS.load(std::sync::atomic::Ordering::SeqCst)
}

/// Mail for the relay this window starts. Not a notebook, and not a public relay. Where it goes
/// is the host's data folder, so each platform keeps it where that platform keeps such things.
fn loopback_store() -> PathBuf {
    crate::host::loopback_store_dir(crate::host::host())
}

/// Relays shipped with the app, tried in order. Empty until a real one exists.
/// Do not put a placeholder address here.
pub const INTRODUCTION: &[&str] = &[];

/// How this folder reaches another device. Stored in the folder. Not a log event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetMode {
    /// The relay on this computer. Cleartext. Not a public server.
    ThisComputer,
    /// [`INTRODUCTION`], remembering the one that answered.
    List,
    /// One pinned relay, then an optional backup.
    Pin,
}

/// The folder's relay choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetSetting {
    /// Which list to try.
    pub mode: NetMode,
    /// Used when [`NetMode::Pin`]. Empty otherwise.
    pub pin: String,
    /// Tried after `pin` when that one does not answer. Empty if unset.
    pub backup: String,
    /// The list relay that answered last time. Not shown as an address to type.
    pub choice: String,
}

impl NetSetting {
    fn this_computer() -> Self {
        Self {
            mode: NetMode::ThisComputer,
            pin: String::new(),
            backup: String::new(),
            choice: String::new(),
        }
    }
}

pub(crate) fn read_setting(dir: &Path) -> Result<NetSetting, CliError> {
    let path = dir.join("relays");
    if !path.is_file() {
        return Ok(NetSetting::this_computer());
    }
    let text =
        fs::read_to_string(path).map_err(|_| CliError::message("could not read relay setting"))?;
    Ok(parse_setting(&text))
}

fn parse_setting(text: &str) -> NetSetting {
    let mut setting = NetSetting::this_computer();
    for line in text.lines() {
        let mut parts = line.splitn(2, ' ');
        let key = parts.next().unwrap_or("");
        let value = parts.next().unwrap_or("").trim();
        match key {
            "mode" => {
                setting.mode = match value {
                    "list" => NetMode::List,
                    "pin" => NetMode::Pin,
                    _ => NetMode::ThisComputer,
                }
            }
            "choice" => value.clone_into(&mut setting.choice),
            "pin" => value.clone_into(&mut setting.pin),
            "backup" => value.clone_into(&mut setting.backup),
            _ => {}
        }
    }
    setting
}

pub(crate) fn write_setting(dir: &Path, setting: &NetSetting) -> Result<(), CliError> {
    let mut next = read_setting(dir)?;
    next.mode = setting.mode;
    setting.pin.trim().clone_into(&mut next.pin);
    setting.backup.trim().clone_into(&mut next.backup);
    setting.choice.trim().clone_into(&mut next.choice);
    if !next.choice.is_empty() && check_relay_url(&next.choice).is_err() {
        next.choice.clear();
    }
    if next.mode == NetMode::Pin {
        if next.pin.is_empty() {
            return Err(CliError::message("a pinned relay needs an address"));
        }
        check_relay_url(&next.pin)?;
        if !next.backup.is_empty() {
            check_relay_url(&next.backup)?;
        }
    }
    let mut body = String::new();
    let mode = match next.mode {
        NetMode::ThisComputer => "this",
        NetMode::List => "list",
        NetMode::Pin => "pin",
    };
    body.push_str("mode ");
    body.push_str(mode);
    body.push('\n');
    body.push_str("choice ");
    body.push_str(next.choice.trim());
    body.push('\n');
    body.push_str("pin ");
    body.push_str(&next.pin);
    body.push('\n');
    body.push_str("backup ");
    body.push_str(&next.backup);
    body.push('\n');
    fs::write(dir.join("relays"), body)
        .map_err(|_| CliError::message("could not write relay setting"))
}

/// A `ws://` address is only allowed for this computer. Anything else is `wss://`.
///
/// # Errors
///
/// Returns [`CliError`] when the address is not a relay URL this client will dial.
pub fn check_relay_url(url: &str) -> Result<(), CliError> {
    let url = url.trim();
    let (secure, rest) = if let Some(rest) = url.strip_prefix("wss://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("ws://") {
        (false, rest)
    } else {
        return Err(CliError::message(
            "a relay address has to start with ws:// or wss://",
        ));
    };
    if rest.is_empty() || rest.contains(' ') || rest.contains('@') {
        return Err(CliError::message("relay address is not usable"));
    }
    if !secure && !loopback_host(host_of(rest)) {
        return Err(CliError::message("a relay off this computer has to be wss"));
    }
    Ok(())
}

fn host_of(rest: &str) -> &str {
    let authority = rest.split('/').next().unwrap_or("");
    if let Some(host) = authority.strip_prefix('[') {
        return host.split(']').next().unwrap_or("");
    }
    authority.split(':').next().unwrap_or("")
}

fn loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn candidates(setting: &NetSetting) -> Vec<String> {
    match setting.mode {
        NetMode::ThisComputer => vec![crate::LOOPBACK_URL.to_owned()],
        NetMode::Pin => {
            let mut urls = Vec::new();
            push_url(&mut urls, &setting.pin);
            push_url(&mut urls, &setting.backup);
            urls
        }
        NetMode::List => {
            let mut urls = Vec::new();
            push_url(&mut urls, &setting.choice);
            for url in INTRODUCTION {
                push_url(&mut urls, url);
            }
            urls
        }
    }
}

fn push_url(urls: &mut Vec<String>, url: &str) {
    let url = url.trim();
    if url.is_empty() || urls.iter().any(|have| have == url) {
        return;
    }
    urls.push(url.to_owned());
}

pub(crate) fn sync_auto(dir: &Path) -> Result<String, CliError> {
    sync_auto_except(dir, None)
}

/// Same as [`sync_auto`], but leave one conversation to the chat pull.
///
/// The notes log and every other mailbox still move. The skipped conversation
/// is the one on screen, so a full sync does not rewrite it out from under
/// the faster pull.
pub(crate) fn sync_auto_except(dir: &Path, skip: Option<&str>) -> Result<String, CliError> {
    let setting = read_setting(dir)?;
    let urls = candidates(&setting);
    if urls.is_empty() {
        return Err(CliError::message("no relay answered"));
    }
    let mut last = CliError::message("no relay answered");
    for url in &urls {
        match sync_except(dir, url, skip) {
            Ok(text) => {
                if setting.mode == NetMode::List {
                    let mut remembered = read_setting(dir)?;
                    remembered.choice.clone_from(url);
                    let path = dir.join("relays");
                    if path.is_file() {
                        write_setting(dir, &remembered)?;
                    }
                }
                return Ok(text);
            }
            Err(err) if transport_failure(&err) => last = err,
            Err(err) => return Err(err),
        }
    }
    Err(last)
}

/// Push and pull one conversation. The note log is not read.
pub(crate) fn sync_chat(dir: &Path, url: &str, id: &str) -> Result<String, CliError> {
    check_relay_url(url)?;
    let local = keys::open(dir)?;
    let mut slots = load_slots(dir, &local.store_key)?;
    let Some(slot) = slots
        .iter_mut()
        .find(|slot| slot.space_id().as_deref() == Some(id))
    else {
        return Err(CliError::message("no such conversation"));
    };
    let name = hex_id(&slot.card.mailbox);
    let legacy = slot.cursor_path.clone();
    slot.cursor = read_cursor_for(dir, url, &name, &legacy)?;
    slot.cursor_path = state_dir(dir, url).join(name);
    let mut requests = Vec::new();
    let mut pushed = read_pushed_for(dir, url)?;
    let before = slot.wires.len();
    let members = chat_members(&slot.wires)?;
    queue_pushes(
        &slot.card.mailbox,
        &slot.wires,
        &members,
        &mut pushed,
        &mut requests,
    )?;
    let push_count = requests.len();
    requests.push(encode_request(&Request::Get {
        mailbox: slot.card.mailbox,
        since: slot.cursor,
        limit: 200,
    }));
    let replies = exchange(url, &requests)?;
    if replies.len() < push_count.saturating_add(1) {
        return Err(CliError::message("relay reply missing"));
    }
    for reply in replies.get(..push_count).unwrap_or(&[]) {
        match decode_response(reply) {
            Some(Response::Ok { .. }) => {}
            Some(Response::Err { code }) => return Err(CliError::message(code)),
            _ => return Err(CliError::message("relay reply rejected")),
        }
    }
    let reply = replies
        .get(push_count)
        .ok_or_else(|| CliError::message("relay reply missing"))?;
    let mut got = Vec::new();
    for item in blobs_from(reply)? {
        slot.cursor = item.cursor;
        if let Ok(plain) = open_blob(
            slot.card.encryption_secret(),
            &slot.card.mailbox,
            &item.blob,
        ) {
            got.push(plain);
        }
    }
    accept_chat(&mut slot.wires, &got);
    slot.arrived = got;
    if slot.wires.len() != before {
        if let Some(parent) = slot.log_path.parent() {
            fs::create_dir_all(parent).map_err(|_| CliError::message("could not write chats"))?;
        }
        write_slot(slot, &local.store_key)?;
    }
    let state = state_dir(dir, url);
    fs::create_dir_all(&state).map_err(|_| CliError::message("could not write cursor"))?;
    write_cursor(&slot.cursor_path, slot.cursor)?;
    write_pushed_for(dir, url, &pushed)?;
    let chats_in = slot.wires.len().saturating_sub(before);
    if push_count == 0 && chats_in == 0 {
        return Ok("Nothing new.".to_owned());
    }
    Ok(format!("{push_count} sent, {chats_in} messages in"))
}

pub(crate) fn sync_chat_auto(dir: &Path, id: &str) -> Result<String, CliError> {
    let setting = read_setting(dir)?;
    let urls = candidates(&setting);
    if urls.is_empty() {
        return Err(CliError::message("no relay answered"));
    }
    let mut last = CliError::message("no relay answered");
    for url in &urls {
        match sync_chat(dir, url, id) {
            Ok(text) => return Ok(text),
            Err(err) if transport_failure(&err) => last = err,
            Err(err) => return Err(err),
        }
    }
    Err(last)
}

fn transport_failure(err: &CliError) -> bool {
    matches!(
        err.to_string().as_str(),
        "no relay answered"
            | "relay unreachable"
            | "relay write failed"
            | "relay read failed"
            | "relay reply missing"
            | "relay reply rejected"
            | "unavailable"
            | "too_large"
            | "bad_request"
            | "rate_limited"
    )
}

fn state_dir(dir: &Path, url: &str) -> PathBuf {
    use std::fmt::Write as _;
    let digest = Sha256::digest(url.as_bytes());
    let mut name = String::with_capacity(64);
    for byte in digest {
        let _ = write!(name, "{byte:02x}");
    }
    dir.join("relay-state").join(name)
}

fn read_pushed_for(dir: &Path, url: &str) -> Result<PushSet, CliError> {
    let fresh = state_dir(dir, url).join("pushed");
    if fresh.is_file() {
        return read_pushed(&fresh);
    }
    if url == crate::LOOPBACK_URL {
        return read_pushed(&dir.join("pushed"));
    }
    Ok(BTreeSet::new())
}

fn write_pushed_for(dir: &Path, url: &str, pushed: &PushSet) -> Result<(), CliError> {
    let state = state_dir(dir, url);
    fs::create_dir_all(&state).map_err(|_| CliError::message("could not write push list"))?;
    write_pushed(&state.join("pushed"), pushed)
}

fn read_files_pushed(dir: &Path, url: &str) -> Result<PushSet, CliError> {
    read_pushed(&state_dir(dir, url).join("file-pushed"))
}

fn write_files_pushed(dir: &Path, url: &str, pushed: &PushSet) -> Result<(), CliError> {
    let state = state_dir(dir, url);
    fs::create_dir_all(&state).map_err(|_| CliError::message("could not write push list"))?;
    write_pushed(&state.join("file-pushed"), pushed)
}

fn read_cursor_for(dir: &Path, url: &str, name: &str, legacy: &Path) -> Result<u64, CliError> {
    let path = state_dir(dir, url).join(name);
    if path.is_file() {
        return read_cursor(&path);
    }
    if url == crate::LOOPBACK_URL && legacy.is_file() {
        return read_cursor(legacy);
    }
    Ok(0)
}

pub(crate) fn has_unsent(dir: &Path) -> Result<bool, CliError> {
    let pushed = match target_url(dir)? {
        Some(url) => read_pushed_for(dir, &url)?,
        None => BTreeSet::new(),
    };
    unsent_against(dir, &pushed)
}

fn target_url(dir: &Path) -> Result<Option<String>, CliError> {
    Ok(candidates(&read_setting(dir)?).into_iter().next())
}

fn unsent_against(dir: &Path, pushed: &PushSet) -> Result<bool, CliError> {
    let local = keys::open(dir)?;
    let notes = read_wires(&local.notes_path, &local.store_key)?;
    if !notes.is_empty() {
        let recipients = Notebook::open(dir)?.recipients()?;
        if missing_push(&local.device.mailbox, &notes, &recipients, pushed)? {
            return Ok(true);
        }
    }
    for slot in load_slots(dir, &local.store_key)? {
        let members = chat_members(&slot.wires)?;
        if missing_push(&slot.card.mailbox, &slot.wires, &members, pushed)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn missing_push(
    own_mailbox: &[u8; 32],
    wires: &[Vec<u8>],
    members: &[ambient_spaces::MemberInfo],
    pushed: &PushSet,
) -> Result<bool, CliError> {
    for wire in wires {
        let event = verify(wire).map_err(|_| CliError::message("notes log rejected"))?;
        for member in members {
            if member.mailbox == *own_mailbox {
                continue;
            }
            if !pushed.contains(&(member.mailbox, event.id.0)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

static RELAY_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RELAY_OURS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn device(dir: &Path, label: &str) -> Result<String, CliError> {
    let (_local, offer) = keys::create_device(dir, label)?;
    Ok(offer)
}

pub(crate) fn card(dir: &Path) -> Result<String, CliError> {
    let slot = ensure_invite(dir)?;
    card_text(&slot.card)
}

/// The invite link. A name on the profile is signed by this folder's contact key and carried after the card.
pub(crate) fn link(dir: &Path, name: &str, line: &str) -> Result<String, CliError> {
    let slot = ensure_invite(dir)?;
    let offer = card_text(&slot.card)?;
    let Some(message) = claim_message(name, line) else {
        return Ok(format!("ambient://contact/{offer}"));
    };
    let signature = ambient_events::sign_detached(&message, &slot.card.signing_seed);
    let body = ambient_identity::pair_offer_text(&message);
    let mark = ambient_identity::pair_offer_text(&signature);
    Ok(format!("ambient://contact/{offer}.{body}.{mark}"))
}

pub(crate) fn signing_hex(dir: &Path) -> Result<String, CliError> {
    let slot = ensure_invite(dir)?;
    Ok(hex_id(&slot.card.signing_key))
}

/// The name a link offers, when the signature matches the card. A bad signature is `None`.
pub(crate) fn offered(text: &str) -> Option<crate::OfferedCard> {
    let (offer, claim) = peel(text).ok()?;
    let (name, line) = claim?;
    Some(crate::OfferedCard {
        key: hex_id(&offer.signing_key),
        name,
        line,
    })
}

const NAME_MAX: usize = 48;
const LINE_MAX: usize = 120;

fn clip_claim(text: &str, max: usize) -> String {
    text.replace(['\n', '\r', '\t'], " ")
        .trim()
        .chars()
        .take(max)
        .collect()
}

fn claim_message(name: &str, line: &str) -> Option<Vec<u8>> {
    let name = clip_claim(name, NAME_MAX);
    let line = clip_claim(line, LINE_MAX);
    if name.is_empty() {
        return None;
    }
    Some(format!("ambient-card-v1\n{name}\n{line}\n").into_bytes())
}

fn peel(text: &str) -> Result<(ambient_identity::PairOffer, Option<(String, String)>), CliError> {
    let trimmed = text.trim();
    let rest = trimmed
        .strip_prefix("ambient://contact/")
        .unwrap_or(trimmed);
    let (offer_text, tail) = match rest.split_once('.') {
        Some((offer, tail)) => (offer, Some(tail)),
        None => (rest, None),
    };
    let offer =
        decode_pair_offer_text(offer_text).map_err(|_| CliError::message("card rejected"))?;
    let claim = tail.and_then(|tail| verify_claim(&offer.signing_key, tail));
    Ok((offer, claim))
}

fn verify_claim(public: &[u8; 32], tail: &str) -> Option<(String, String)> {
    let (body, mark) = tail.split_once('.')?;
    if mark.contains('.') {
        return None;
    }
    let message = ambient_identity::decode_base64url(body).ok()?;
    let signature = ambient_identity::decode_base64url(mark).ok()?;
    let signature = <[u8; 64]>::try_from(signature.as_slice()).ok()?;
    if !ambient_events::verify_detached(&message, &signature, public) {
        return None;
    }
    let text = String::from_utf8(message).ok()?;
    let mut lines = text.lines();
    if lines.next() != Some("ambient-card-v1") {
        return None;
    }
    let name = clip_claim(lines.next().unwrap_or(""), NAME_MAX);
    let line = clip_claim(lines.next().unwrap_or(""), LINE_MAX);
    if name.is_empty() {
        return None;
    }
    Some((name, line))
}

pub(crate) fn talk(dir: &Path, card_text: &str) -> Result<String, CliError> {
    let _ = Notebook::open(dir)?;
    let slot = ensure_invite(dir)?;
    let trimmed = card_text.trim();
    let (theirs, _) = peel(trimmed)?;
    let local = keys::open(dir)?;
    let mut wires = read_wires(&slot.log_path, &local.store_key)?;
    if !wires.is_empty() {
        return Err(CliError::message("that invite was already used"));
    }
    if slot.card.signing_key == theirs.signing_key {
        return Err(CliError::message("that card is this device"));
    }
    if is_blocked(dir, &theirs.signing_key)? {
        return Err(CliError::message("that person is blocked"));
    }
    let payload = conversation_genesis_payload(&[
        GenesisMember {
            signing_key: slot.card.signing_key,
            encryption_key: slot.card.encryption_key,
            role: 1,
            mailbox: slot.card.mailbox,
        },
        GenesisMember {
            signing_key: theirs.signing_key,
            encryption_key: theirs.encryption_key,
            role: 2,
            mailbox: theirs.mailbox,
        },
    ])
    .map_err(|_| CliError::message("could not encode conversation"))?;
    wires.push(sign_as(
        &slot.card,
        None,
        None,
        None,
        "space.genesis",
        &payload,
    )?);
    write_log(&slot.log_path, &local.store_key, &wires)
        .map_err(|_| CliError::message("could not write chats"))?;
    let view = conversation(&wires)?;
    let id = hex_id(&view.space_id.0);
    if slot
        .log_path
        .parent()
        .is_some_and(|parent| parent.ends_with("invite"))
    {
        let dest = dir.join("conversations").join(&id);
        fs::create_dir_all(dir.join("conversations"))
            .map_err(|_| CliError::message("could not write chats"))?;
        fs::rename(dir.join("invite"), &dest)
            .map_err(|_| CliError::message("could not write chats"))?;
    }
    Ok(id)
}

/// Remember a signing key this computer will not invite.
pub(crate) fn block_key(dir: &Path, card_or_key: &str) -> Result<(), CliError> {
    let key = key_of(card_or_key)?;
    let mut keys = read_blocked(dir)?;
    if !keys.contains(&key.signing_key) {
        keys.push(key.signing_key);
    }
    write_blocked(dir, &keys)
}

/// Add a person to the only conversation. The starter of that conversation signs it.
pub(crate) fn add_member(dir: &Path, card_text: &str) -> Result<(), CliError> {
    let id = sole_conversation(dir)?;
    add_member_in(dir, &id, card_text)
}

/// Add a person to one conversation. The starter of that conversation signs it.
pub(crate) fn add_member_in(dir: &Path, id: &str, card_text: &str) -> Result<(), CliError> {
    let key = key_of(card_text)?;
    if is_blocked(dir, &key.signing_key)? {
        return Err(CliError::message("that person is blocked"));
    }
    change_member(dir, id, &MemberChange::Add(key))
}

/// Remove a person from the only conversation.
pub(crate) fn remove_member(dir: &Path, card_or_key: &str) -> Result<(), CliError> {
    let id = sole_conversation(dir)?;
    remove_member_in(dir, &id, card_or_key)
}

/// Remove a person from one conversation. The starter of that conversation signs it.
pub(crate) fn remove_member_in(dir: &Path, id: &str, card_or_key: &str) -> Result<(), CliError> {
    let key = key_of(card_or_key)?;
    change_member(dir, id, &MemberChange::Remove(key.signing_key))
}

struct OfferKey {
    signing_key: [u8; 32],
    encryption_key: [u8; 32],
    mailbox: [u8; 32],
}

enum MemberChange {
    Add(OfferKey),
    Remove([u8; 32]),
}

fn key_of(card_or_key: &str) -> Result<OfferKey, CliError> {
    if let Ok((theirs, _)) = peel(card_or_key) {
        return Ok(OfferKey {
            signing_key: theirs.signing_key,
            encryption_key: theirs.encryption_key,
            mailbox: theirs.mailbox,
        });
    }
    let signing_key = parse_note_id(card_or_key.trim())?;
    Ok(OfferKey {
        signing_key,
        encryption_key: [0; 32],
        mailbox: [0; 32],
    })
}

fn change_member(dir: &Path, id: &str, change: &MemberChange) -> Result<(), CliError> {
    let local = keys::open(dir)?;
    for attempt in 0..WRITE_TRIES {
        let mut slots = load_slots(dir, &local.store_key)?;
        let slot = slots
            .iter_mut()
            .find(|slot| slot.space_id().as_deref() == Some(id))
            .ok_or_else(|| CliError::message("no such conversation"))?;
        let view = conversation(&slot.wires)?;
        let actor = view
            .members
            .get(&slot.card.signing_key)
            .ok_or_else(|| CliError::message("this device is not in that conversation"))?;
        if actor.role != 1 {
            return Err(CliError::message(
                "only the person who started the conversation can change it",
            ));
        }
        let payload = match &change {
            MemberChange::Add(key) => {
                if view.members.contains_key(&key.signing_key) {
                    return Err(CliError::message("that person is already in it"));
                }
                if view.members.len() >= MAX_MEMBERS {
                    return Err(CliError::message("that conversation is full"));
                }
                if key.signing_key == slot.card.signing_key {
                    return Err(CliError::message("that card is this device"));
                }
                member_add_payload(&GenesisMember {
                    signing_key: key.signing_key,
                    encryption_key: key.encryption_key,
                    role: 2,
                    mailbox: key.mailbox,
                })
                .map_err(|_| CliError::message("could not encode member"))?
            }
            MemberChange::Remove(key) => {
                if !view.members.contains_key(key) {
                    return Err(CliError::message("that person is not in it"));
                }
                if *key == slot.card.signing_key {
                    return Err(CliError::message("you cannot remove yourself"));
                }
                member_remove_payload(key)
                    .map_err(|_| CliError::message("could not encode member"))?
            }
        };
        let event_type = match change {
            MemberChange::Add(_) => "space.member-add",
            MemberChange::Remove(_) => "space.member-remove",
        };
        let prev = view.tip.get(&slot.card.signing_key).copied();
        slot.wires.push(sign_as(
            &slot.card,
            prev,
            Some(view.space_id),
            now_ms(),
            event_type,
            &payload,
        )?);
        match write_log_if(&slot.log_path, &local.store_key, slot.stamp, &slot.wires) {
            Ok(_) => return Ok(()),
            Err(StoreError::Stale) => pause_before_retry(attempt),
            Err(_) => return Err(CliError::message("could not write chats")),
        }
    }
    Err(CliError::message(
        "the chat changed while saving. Try again",
    ))
}

fn is_blocked(dir: &Path, key: &[u8; 32]) -> Result<bool, CliError> {
    Ok(read_blocked(dir)?.contains(key))
}

fn read_blocked(dir: &Path) -> Result<Vec<[u8; 32]>, CliError> {
    let path = dir.join("blocked");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|_| CliError::message("could not read blocks"))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        out.push(parse_note_id(line)?);
    }
    Ok(out)
}

fn write_blocked(dir: &Path, keys: &[[u8; 32]]) -> Result<(), CliError> {
    let mut text = String::new();
    for key in keys {
        text.push_str(&hex_id(key));
        text.push('\n');
    }
    fs::write(dir.join("blocked"), text).map_err(|_| CliError::message("could not write blocks"))
}

pub(crate) fn say(dir: &Path, text: &str) -> Result<(), CliError> {
    let id = sole_conversation(dir)?;
    say_in(dir, &id, text)
}

pub(crate) fn say_in(dir: &Path, id: &str, text: &str) -> Result<(), CliError> {
    say_citing(dir, id, text, None)
}

pub(crate) fn say_citing(
    dir: &Path,
    id: &str,
    text: &str,
    cite: Option<&str>,
) -> Result<(), CliError> {
    let local = keys::open(dir)?;
    let note = match cite {
        Some(id) => Some(parse_note_id(id)?),
        None => None,
    };
    let payload = msg_put_citing(text, note.as_ref())
        .map_err(|_| CliError::message("message is too long"))?;
    // The message links to the last one this device wrote. If a sync filed new messages while
    // this was being signed, read the log again and sign against what is there.
    for attempt in 0..WRITE_TRIES {
        let mut slots = load_slots(dir, &local.store_key)?;
        let slot = slots
            .iter_mut()
            .find(|slot| slot.space_id().as_deref() == Some(id))
            .ok_or_else(|| CliError::message("no such conversation"))?;
        let view = conversation(&slot.wires)?;
        let prev = view.tip.get(&slot.card.signing_key).copied();
        slot.wires.push(sign_as(
            &slot.card,
            prev,
            Some(view.space_id),
            now_ms(),
            "msg.put",
            &payload,
        )?);
        match write_log_if(&slot.log_path, &local.store_key, slot.stamp, &slot.wires) {
            Ok(_) => return Ok(()),
            Err(StoreError::Stale) => pause_before_retry(attempt),
            Err(_) => return Err(CliError::message("could not write chats")),
        }
    }
    Err(CliError::message(
        "the chat changed while sending. Try again",
    ))
}

/// The text of the hidden message that is a reaction: `%%ambient-react: <message id> <mark> on%%`,
/// or `off` to take it back.
pub(crate) fn reaction_text(message: &str, mark: &str, on: bool) -> Result<String, CliError> {
    let id_ok = message.len() == 64 && message.bytes().all(|b| b.is_ascii_hexdigit());
    let mark_ok = !mark.is_empty()
        && mark.chars().count() <= 8
        && !mark.chars().any(|c| c.is_whitespace() || c == '%');
    if !id_ok || !mark_ok {
        return Err(CliError::message("that is not a reaction"));
    }
    Ok(format!(
        "%%ambient-react: {} {mark} {}%%",
        message.to_ascii_lowercase(),
        if on { "on" } else { "off" }
    ))
}

/// A reaction read from a message's text: the message id, the mark, and on or off.
fn read_reaction(text: &str) -> Option<(String, String, bool)> {
    let inner = text
        .trim()
        .strip_prefix("%%ambient-react:")?
        .strip_suffix("%%")?;
    let mut parts = inner.split_whitespace();
    let (id, mark, state) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let on = match state {
        "on" => true,
        "off" => false,
        _ => return None,
    };
    Some((id.to_ascii_lowercase(), mark.to_owned(), on))
}

/// The messages that are shown, each with the reactions given to it. A reaction names a message
/// that is in the log, from the same person once per mark, the last word being the one that
/// stands. One that names nothing here is dropped. Reaction lines are never shown as messages.
fn fold_reactions(lines: &[ChatLine], me: &[u8; 32]) -> Vec<crate::ChatMessage> {
    // (message id, mark, sender) -> on, and the marks in the order first given.
    let mut state: HashMap<(String, String, [u8; 32]), bool> = HashMap::new();
    let mut order: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((id, mark, on)) = read_reaction(&line.text) {
            if !order.iter().any(|(a, b)| *a == id && *b == mark) {
                order.push((id.clone(), mark.clone()));
            }
            state.insert((id, mark, line.sender), on);
        }
    }
    let mut out = Vec::new();
    for line in lines {
        if read_reaction(&line.text).is_some() {
            continue;
        }
        let id = hex_id(&line.event_id.0);
        let reactions = order
            .iter()
            .filter(|(target, _)| *target == id)
            .filter_map(|(_, mark)| {
                let who: Vec<&[u8; 32]> = state
                    .iter()
                    .filter(|((t, m, _), on)| *t == id && m == mark && **on)
                    .map(|((_, _, sender), _)| sender)
                    .collect();
                (!who.is_empty()).then(|| crate::Reaction {
                    mark: mark.clone(),
                    count: who.len(),
                    mine: who.iter().any(|sender| **sender == *me),
                })
            })
            .collect();
        out.push(crate::ChatMessage {
            text: line.text.clone(),
            unix_ms: line.unix_ms,
            mine: line.sender == *me,
            sender: hex_id(&line.sender),
            cite: line.cite.map(|note| hex_id(&note)),
            id,
            reactions,
        });
    }
    out
}

pub(crate) fn hear(dir: &Path) -> Result<String, CliError> {
    match sole_conversation(dir) {
        Ok(id) => hear_in(dir, &id),
        Err(err) if err.to_string() == "no conversation" => Ok(String::new()),
        Err(err) => Err(err),
    }
}

pub(crate) fn hear_in(dir: &Path, id: &str) -> Result<String, CliError> {
    let snap = chat_snap(dir)?;
    snap.text
        .get(id)
        .cloned()
        .ok_or_else(|| CliError::message("no such conversation"))
}

pub(crate) fn messages_in(dir: &Path, id: &str) -> Result<Vec<crate::ChatMessage>, CliError> {
    let snap = chat_snap(dir)?;
    snap.messages
        .get(id)
        .cloned()
        .ok_or_else(|| CliError::message("no such conversation"))
}

pub(crate) fn conversations(dir: &Path) -> Result<Vec<ListedChat>, CliError> {
    Ok(chat_snap(dir)?.listed)
}

pub(crate) fn sync(dir: &Path, url: &str) -> Result<String, CliError> {
    sync_except(dir, url, None)
}

fn arm_slots(
    dir: &Path,
    url: &str,
    slots: &mut [Slot],
    skip: Option<&str>,
) -> Result<(), CliError> {
    for slot in slots {
        let name = hex_id(&slot.card.mailbox);
        let legacy = slot.cursor_path.clone();
        slot.cursor = read_cursor_for(dir, url, &name, &legacy)?;
        slot.cursor_path = state_dir(dir, url).join(name);
        slot.active = match skip {
            Some(id) => slot.space_id().as_deref() != Some(id),
            None => true,
        };
        slot.before = slot.wires.len();
    }
    Ok(())
}

pub(crate) fn sync_except(dir: &Path, url: &str, skip: Option<&str>) -> Result<String, CliError> {
    check_relay_url(url)?;
    let mut local = keys::open(dir)?;
    let notes_path = local.notes_path.clone();
    // Stamp first, then read. See `open_slot`.
    let mut notes_stamp =
        log_stamp(&notes_path).map_err(|_| CliError::message("could not open notes file"))?;
    let mut notes = read_wires(&notes_path, &local.store_key)?;
    let mut slots = load_slots(dir, &local.store_key)?;
    arm_slots(dir, url, &mut slots, skip)?;
    let mut pushed = read_pushed_for(dir, url)?;
    let mut files_pushed = read_files_pushed(dir, url)?;
    let recipients = if notes.is_empty() {
        Vec::new()
    } else {
        Notebook::open(dir)?.recipients()?
    };
    let mut requests = queue_all(
        dir,
        &local,
        &notes,
        &recipients,
        &slots,
        &mut pushed,
        &mut files_pushed,
    )?;
    let push_count = requests.len();
    let device_since = read_cursor_for(dir, url, "device", &dir.join("cursor-device"))?;
    requests.push(encode_request(&Request::Get {
        mailbox: local.device.mailbox,
        since: device_since,
        limit: 500,
    }));
    for slot in slots.iter().filter(|slot| slot.active) {
        requests.push(encode_request(&Request::Get {
            mailbox: slot.card.mailbox,
            since: slot.cursor,
            limit: 500,
        }));
    }
    let active = slots.iter().filter(|slot| slot.active).count();
    let replies = exchange(url, &requests)?;
    if replies.len() < push_count.saturating_add(1).saturating_add(active) {
        return Err(CliError::message("relay reply missing"));
    }
    check_pushes(&replies, push_count)?;
    let (device_cursor, arrived) = read_device_inbox(
        &local,
        replies
            .get(push_count)
            .ok_or_else(|| CliError::message("relay reply missing"))?,
        device_since,
    )?;
    let notes_before = notes.len();
    let wires_before: usize = slots
        .iter()
        .filter(|slot| slot.active)
        .map(|slot| slot.before)
        .sum();
    let mut dropped = Vec::new();
    file_incoming(&mut local, &mut notes, &mut dropped, &arrived)?;
    take_chat_replies(dir, &mut slots, &replies, push_count.saturating_add(1))?;
    let notes_before = if notes.len() == notes_before {
        notes_before
    } else {
        write_notes(
            &mut local,
            &notes_path,
            &mut notes_stamp,
            &mut notes,
            &arrived,
            notes_before,
        )?
    };
    let state = state_dir(dir, url);
    fs::create_dir_all(&state).map_err(|_| CliError::message("could not write cursor"))?;
    write_chat_slots(&mut slots, &local.store_key)?;
    write_cursor(&state.join("device"), device_cursor)?;
    write_pushed_for(dir, url, &pushed)?;
    write_files_pushed(dir, url, &files_pushed)?;
    let notes_in = notes.len().saturating_sub(notes_before);
    let chats_in: usize = slots
        .iter()
        .filter(|slot| slot.active)
        .map(|slot| slot.wires.len())
        .sum::<usize>()
        .saturating_sub(wires_before);
    if push_count == 0 && notes_in == 0 && chats_in == 0 {
        return Ok("Nothing new.".to_owned());
    }
    Ok(format!(
        "{push_count} sent, {notes_in} notes in, {chats_in} messages in"
    ))
}

/// Everything this device has not sent yet: its notes and each conversation
/// that is part of this sync. Returns the put requests.
fn queue_all(
    dir: &Path,
    local: &Local,
    notes: &[Vec<u8>],
    recipients: &[ambient_spaces::MemberInfo],
    slots: &[Slot],
    pushed: &mut PushSet,
    files_pushed: &mut PushSet,
) -> Result<Vec<String>, CliError> {
    let mut requests = Vec::new();
    queue_pushes(
        &local.device.mailbox,
        notes,
        recipients,
        pushed,
        &mut requests,
    )?;
    for slot in slots.iter().filter(|slot| slot.active) {
        let members = chat_members(&slot.wires)?;
        queue_pushes(
            &slot.card.mailbox,
            &slot.wires,
            &members,
            pushed,
            &mut requests,
        )?;
        queue_files(
            dir,
            &slot.card.mailbox,
            &slot.wires,
            &members,
            files_pushed,
            &mut requests,
        )?;
    }
    Ok(requests)
}

fn queue_files(
    dir: &Path,
    own_mailbox: &[u8; 32],
    wires: &[Vec<u8>],
    members: &[ambient_spaces::MemberInfo],
    pushed: &mut PushSet,
    requests: &mut Vec<String>,
) -> Result<(), CliError> {
    let Ok(view) = conversation(wires) else {
        return Ok(());
    };
    let conversation = hex_id(&view.space_id.0);
    let mut seen = BTreeSet::new();
    for wire in wires {
        for file_id in crate::fileblob::cites(wire) {
            if !seen.insert(file_id) {
                continue;
            }
            let Some((name, bytes)) = local_chat_file(dir, &conversation, file_id) else {
                continue;
            };
            for piece in crate::fileblob::pieces(view.space_id.0, file_id, &name, &bytes) {
                for member in members {
                    if member.mailbox == *own_mailbox {
                        continue;
                    }
                    let key = (
                        member.mailbox,
                        crate::fileblob::push_id(&view.space_id.0, file_id, piece.index),
                    );
                    if !pushed.insert(key) {
                        continue;
                    }
                    let mut ikm = [0_u8; 32];
                    getrandom::getrandom(&mut ikm)
                        .map_err(|_| CliError::message("random source failed"))?;
                    let blob = seal_blob(
                        &member.encryption_key,
                        &member.mailbox,
                        &crate::fileblob::encode(&piece),
                        &ikm,
                    )
                    .map_err(|_| CliError::message("could not seal"))?;
                    ikm.fill(0);
                    requests.push(encode_request(&Request::Put {
                        mailbox: member.mailbox,
                        blob,
                    }));
                }
            }
        }
    }
    Ok(())
}

fn local_chat_file(dir: &Path, conversation: &str, file_id: [u8; 8]) -> Option<(String, Vec<u8>)> {
    if conversation.len() != 64 || !conversation.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let id = hex_id(&file_id);
    let folder = dir.join("chat-files").join(conversation);
    let prefix = format!("{id}-");
    let entries = fs::read_dir(&folder).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(text) = name.to_str() else {
            continue;
        };
        if !text.starts_with(&prefix) || text.contains(".part-") || !entry.path().is_file() {
            continue;
        }
        let display = text.get(prefix.len()..).unwrap_or("");
        if display.is_empty() || display.contains("..") {
            continue;
        }
        let bytes = fs::read(entry.path()).ok()?;
        if bytes.len() > 256 * 1024 * 1024 {
            return None;
        }
        return Some((display.to_owned(), bytes));
    }
    None
}

/// The relay's answers to the pushes. Any refusal stops the sync.
fn check_pushes(replies: &[String], push_count: usize) -> Result<(), CliError> {
    for reply in replies.get(..push_count).unwrap_or(&[]) {
        match decode_response(reply) {
            Some(Response::Ok { .. }) => {}
            Some(Response::Err { code }) => return Err(CliError::message(code)),
            _ => return Err(CliError::message("relay reply rejected")),
        }
    }
    Ok(())
}

/// Open what the relay holds for this device. Returns the new cursor and the wires.
fn read_device_inbox(
    local: &Local,
    reply: &str,
    since: u64,
) -> Result<(u64, Vec<Vec<u8>>), CliError> {
    let mut cursor = since;
    let mut arrived = Vec::new();
    for item in blobs_from(reply)? {
        cursor = item.cursor;
        if let Ok(plain) = open_blob(
            local.device.encryption_secret(),
            &local.device.mailbox,
            &item.blob,
        ) {
            arrived.push(plain);
        }
    }
    Ok((cursor, arrived))
}

/// File what the relay delivered into each conversation that is part of this sync. The replies
/// come in the order the requests were made, which is the order of the active slots.
fn take_chat_replies(
    dir: &Path,
    slots: &mut [Slot],
    replies: &[String],
    first: usize,
) -> Result<(), CliError> {
    for (nth, slot) in slots.iter_mut().filter(|slot| slot.active).enumerate() {
        let reply = replies
            .get(first.saturating_add(nth))
            .ok_or_else(|| CliError::message("relay reply missing"))?;
        let mut got = Vec::new();
        for item in blobs_from(reply)? {
            slot.cursor = item.cursor;
            if let Ok(plain) = open_blob(
                slot.card.encryption_secret(),
                &slot.card.mailbox,
                &item.blob,
            ) {
                if let Some(piece) = crate::fileblob::decode(&plain) {
                    crate::fileblob::store(dir, &piece)
                        .map_err(|_| CliError::message("could not save the file"))?;
                } else {
                    got.push(plain);
                }
            }
        }
        accept_chat(&mut slot.wires, &got);
        slot.arrived = got;
    }
    Ok(())
}

/// Write the notes file with what arrived. If the notes moved while this waited on the relay,
/// take what is there now and file what arrived into it again, so neither side's events are
/// lost. Returns the length to count "notes in" from, which is the new base after a merge.
fn write_notes(
    local: &mut Local,
    path: &Path,
    stamp: &mut Option<(u64, u64)>,
    notes: &mut Vec<Vec<u8>>,
    arrived: &[Vec<u8>],
    mut base: usize,
) -> Result<usize, CliError> {
    for attempt in 0..WRITE_TRIES {
        match write_log_if(path, &local.store_key, *stamp, notes) {
            Ok(_) => return Ok(base),
            Err(StoreError::Stale) => {
                pause_before_retry(attempt);
                *stamp =
                    log_stamp(path).map_err(|_| CliError::message("could not open notes file"))?;
                *notes = read_wires(path, &local.store_key)?;
                base = notes.len();
                let mut elsewhere = Vec::new();
                file_incoming(local, notes, &mut elsewhere, arrived)?;
            }
            Err(_) => return Err(CliError::message("could not write notes file")),
        }
    }
    Err(CliError::message(
        "the notes changed while syncing. Try again",
    ))
}

/// Write each conversation log that changed, and every cursor.
fn write_chat_slots(slots: &mut [Slot], key: &[u8; 32]) -> Result<(), CliError> {
    for slot in slots.iter_mut().filter(|slot| slot.active) {
        if slot.wires.len() != slot.before {
            if let Some(parent) = slot.log_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|_| CliError::message("could not write chats"))?;
            }
            write_slot(slot, key)?;
        }
        write_cursor(&slot.cursor_path, slot.cursor)?;
    }
    Ok(())
}

fn queue_pushes(
    own_mailbox: &[u8; 32],
    wires: &[Vec<u8>],
    members: &[ambient_spaces::MemberInfo],
    pushed: &mut PushSet,
    requests: &mut Vec<String>,
) -> Result<(), CliError> {
    for wire in wires {
        let event = verify(wire).map_err(|_| CliError::message("notes log rejected"))?;
        for member in members {
            if member.mailbox == *own_mailbox {
                continue;
            }
            let key = (member.mailbox, event.id.0);
            if !pushed.insert(key) {
                continue;
            }
            let mut ikm = [0_u8; 32];
            getrandom::getrandom(&mut ikm)
                .map_err(|_| CliError::message("random source failed"))?;
            let blob = seal_blob(&member.encryption_key, &member.mailbox, wire, &ikm)
                .map_err(|_| CliError::message("could not seal"))?;
            ikm.fill(0);
            requests.push(encode_request(&Request::Put {
                mailbox: member.mailbox,
                blob,
            }));
        }
    }
    Ok(())
}

fn chat_members(wires: &[Vec<u8>]) -> Result<Vec<ambient_spaces::MemberInfo>, CliError> {
    if wires.is_empty() {
        return Ok(Vec::new());
    }
    Ok(conversation(wires)?.members.into_values().collect())
}

fn conversation(wires: &[Vec<u8>]) -> Result<ambient_spaces::Conversation, CliError> {
    let refs: Vec<&[u8]> = wires.iter().map(Vec::as_slice).collect();
    project_conversation(&refs, &[]).map_err(|_| CliError::message("conversation rejected"))
}

fn file_incoming(
    local: &mut Local,
    notes: &mut Vec<Vec<u8>>,
    chats: &mut Vec<Vec<u8>>,
    arrived: &[Vec<u8>],
) -> Result<(), CliError> {
    let mut pending: Vec<Vec<u8>> = arrived.to_vec();
    for _ in 0..pending.len().saturating_add(1) {
        let batch = std::mem::take(&mut pending);
        if batch.is_empty() {
            break;
        }
        for wire in batch {
            match place(&wire, notes, chats) {
                Place::Notes => append_new(notes, wire),
                Place::Chats => append_new(chats, wire),
                Place::Later => pending.push(wire),
                Place::Skip => {}
            }
        }
    }
    if let Some(public) = identity_public_of(notes) {
        keys::remember_identity(local, public)?;
    }
    Ok(())
}

enum Place {
    Notes,
    Chats,
    Later,
    Skip,
}

fn place(wire: &[u8], notes: &[Vec<u8>], chats: &[Vec<u8>]) -> Place {
    let Ok(event) = verify(wire) else {
        return Place::Skip;
    };
    if seen(notes, event.id.0) || seen(chats, event.id.0) {
        return Place::Skip;
    }
    if event.event_type.starts_with("id.") || event.event_type == "note.put" {
        return Place::Notes;
    }
    if event.event_type == "msg.put" {
        return Place::Chats;
    }
    if event.event_type == "space.genesis" {
        return if genesis_kind(&event.payload) == Some("conversation") {
            Place::Chats
        } else {
            Place::Notes
        };
    }
    let Some(space) = event.space else {
        return Place::Notes;
    };
    if space_ids(chats).contains(&space.0) {
        Place::Chats
    } else if space_ids(notes).contains(&space.0) {
        Place::Notes
    } else {
        Place::Later
    }
}

fn genesis_kind(payload: &[u8]) -> Option<&'static str> {
    if payload
        .windows(b"conversation".len())
        .any(|window| window == b"conversation")
    {
        Some("conversation")
    } else if payload
        .windows(b"notes".len())
        .any(|window| window == b"notes")
    {
        Some("notes")
    } else {
        None
    }
}

fn space_ids(wires: &[Vec<u8>]) -> BTreeSet<[u8; 32]> {
    let mut ids = BTreeSet::new();
    for wire in wires {
        if let Ok(event) = verify(wire)
            && event.event_type == "space.genesis"
        {
            ids.insert(event.id.0);
        }
    }
    ids
}

fn seen(wires: &[Vec<u8>], id: [u8; 32]) -> bool {
    wires
        .iter()
        .any(|wire| verify(wire).ok().is_some_and(|event| event.id.0 == id))
}

fn append_new(wires: &mut Vec<Vec<u8>>, wire: Vec<u8>) {
    if let Ok(event) = verify(&wire)
        && !seen(wires, event.id.0)
    {
        wires.push(wire);
    }
}

fn identity_public_of(wires: &[Vec<u8>]) -> Option<[u8; 32]> {
    for wire in wires {
        if let Ok(event) = verify(wire)
            && event.event_type == "id.genesis"
        {
            return Some(event.signer);
        }
    }
    None
}

fn push_line(out: &mut String, line: &ChatLine) {
    if let Some(ms) = line.unix_ms {
        out.push_str(&format_unix_ms(ms));
        out.push(' ');
    }
    out.push_str(&line.text);
    out.push('\n');
}

fn now_ms() -> Option<u64> {
    let Ok(elapsed) =
        std::time::SystemTime::now().duration_since(std::time::SystemTime::UNIX_EPOCH)
    else {
        return None;
    };
    u64::try_from(elapsed.as_millis()).ok()
}

/// UTC `YYYY-MM-DD HH:MM` from unix milliseconds. Display only. Not an order.
fn format_unix_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let tod = secs % 86_400;
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = u64::try_from(z - era * 146_097).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

struct Card {
    signing_seed: [u8; 32],
    encryption_secret: [u8; 32],
    signing_key: [u8; 32],
    encryption_key: [u8; 32],
    mailbox: [u8; 32],
}

impl Card {
    fn encryption_secret(&self) -> &[u8; 32] {
        &self.encryption_secret
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        self.signing_seed.fill(0);
        self.encryption_secret.fill(0);
    }
}

fn create_card_at(path: &Path) -> Result<Card, CliError> {
    let sign = random32()?;
    let enc = random32()?;
    let mailbox = random32()?;
    let device = device_from_seeds(&sign, &enc, &mailbox, "contact")
        .map_err(|_| CliError::message("could not make a contact key"))?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"AMBC");
    bytes.push(1);
    bytes.extend_from_slice(&sign);
    bytes.extend_from_slice(&enc);
    bytes.extend_from_slice(&mailbox);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| CliError::message("could not write card"))?;
    }
    fs::write(path, &bytes).map_err(|_| CliError::message("could not write card"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(Card {
        signing_seed: sign,
        encryption_secret: enc,
        signing_key: device.signing_key,
        encryption_key: device.encryption_key,
        mailbox,
    })
}

fn read_card_file(path: &Path) -> Result<Card, CliError> {
    let bytes = fs::read(path).map_err(|_| CliError::message("missing contact card"))?;
    if bytes.get(..4) != Some(b"AMBC") || bytes.get(4) != Some(&1) || bytes.len() < 5 + 96 {
        return Err(CliError::message("contact card is not version 1"));
    }
    let sign = copy32(&bytes, 5)?;
    let enc = copy32(&bytes, 37)?;
    let mailbox = copy32(&bytes, 69)?;
    let device = device_from_seeds(&sign, &enc, &mailbox, "contact")
        .map_err(|_| CliError::message("contact card rejected"))?;
    Ok(Card {
        signing_seed: sign,
        encryption_secret: enc,
        signing_key: device.signing_key,
        encryption_key: device.encryption_key,
        mailbox,
    })
}

fn card_text(card: &Card) -> Result<String, CliError> {
    let bytes = encode_pair_offer(&card.signing_key, &card.encryption_key, &card.mailbox)
        .map_err(|_| CliError::message("could not encode card"))?;
    Ok(pair_offer_text(&bytes))
}

fn sign_as(
    card: &Card,
    prev: Option<ambient_events::EventId>,
    space: Option<ambient_events::EventId>,
    unix_ms: Option<u64>,
    event_type: &str,
    payload: &[u8],
) -> Result<Vec<u8>, CliError> {
    let unsigned = encode_unsigned(
        &card.signing_key,
        prev.map(|id| id.0),
        unix_ms,
        space.map(|id| id.0),
        event_type,
        payload,
    )
    .map_err(|_| CliError::message("could not encode event"))?;
    sign_wire(&unsigned, &card.signing_seed).map_err(|_| CliError::message("could not sign event"))
}

struct Slot {
    card: Card,
    log_path: PathBuf,
    cursor_path: PathBuf,
    wires: Vec<Vec<u8>>,
    /// The stamp the log had when `wires` was read. A write is refused if the file moved since.
    stamp: Option<(u64, u64)>,
    /// What the relay delivered for this conversation, kept until the write so it can be merged
    /// again into a log that changed while the sync was waiting on the relay.
    arrived: Vec<Vec<u8>>,
    cursor: u64,
    /// Set for a whole sync: whether this conversation is part of it. One can be left out
    /// because the window pulls it faster on its own.
    active: bool,
    /// How many wires the log had when the sync began.
    before: usize,
}

impl Slot {
    fn space_id(&self) -> Option<String> {
        conversation(&self.wires)
            .ok()
            .map(|view| hex_id(&view.space_id.0))
    }
}

#[derive(Clone)]
struct ChatSnap {
    stamps: Vec<(PathBuf, u64, u64)>,
    listed: Vec<ListedChat>,
    text: HashMap<String, String>,
    messages: HashMap<String, Vec<crate::ChatMessage>>,
}

/// One conversation, as the window lists it.
#[derive(Clone)]
pub(crate) struct ListedChat {
    pub id: String,
    pub label: String,
    pub other: String,
    /// Member keys in the conversation now.
    pub members: usize,
    /// This folder's card for the conversation is the one that started it.
    pub started: bool,
    /// Signing keys of the other members, hex, sorted.
    pub others: Vec<String>,
}

fn chat_cache() -> &'static Mutex<HashMap<PathBuf, ChatSnap>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, ChatSnap>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn chat_snap(dir: &Path) -> Result<ChatSnap, CliError> {
    let stamps = chat_stamps(dir);
    let key = dir.to_path_buf();
    if let Some(stamps) = &stamps {
        let guard = chat_cache().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hit) = guard.get(&key)
            && hit.stamps == *stamps
        {
            return Ok(hit.clone());
        }
    }
    let local = keys::open(dir)?;
    let slots = load_slots(dir, &local.store_key)?;
    let mut listed = Vec::new();
    let mut text = HashMap::new();
    let mut messages = HashMap::new();
    for slot in &slots {
        let Ok(view) = conversation(&slot.wires) else {
            continue;
        };
        let id = hex_id(&view.space_id.0);
        let others: Vec<String> = view
            .members
            .keys()
            .filter(|key| **key != slot.card.signing_key)
            .map(|key| hex_id(key))
            .collect();
        let other = view
            .members
            .keys()
            .find(|key| **key != slot.card.signing_key)
            .map(|key| short_id(key))
            .unwrap_or_default();
        let members = view.members.len();
        let started = view
            .members
            .get(&slot.card.signing_key)
            .is_some_and(|member| member.role == 1);
        let label = if members > 2 {
            format!("{members} people")
        } else if other.is_empty() {
            "Conversation".to_owned()
        } else {
            format!("Person {other}")
        };
        let mut body = String::new();
        for line in &view.messages {
            if read_reaction(&line.text).is_none() {
                push_line(&mut body, line);
            }
        }
        let lines = fold_reactions(&view.messages, &slot.card.signing_key);
        listed.push(ListedChat {
            id: id.clone(),
            label,
            other,
            members,
            started,
            others,
        });
        text.insert(id.clone(), body);
        messages.insert(id, lines);
    }
    let snap = ChatSnap {
        stamps: stamps.clone().unwrap_or_default(),
        listed,
        text,
        messages,
    };
    if stamps.is_some() {
        chat_cache()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, snap.clone());
    }
    Ok(snap)
}

fn chat_stamps(dir: &Path) -> Option<Vec<(PathBuf, u64, u64)>> {
    let mut paths = Vec::new();
    if dir.join("card").is_file() {
        paths.push(dir.join("chats"));
    }
    if let Ok(read) = fs::read_dir(dir.join("conversations")) {
        let mut folders: Vec<_> = read
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        folders.sort();
        for folder in folders {
            if folder.join("card").is_file() {
                paths.push(folder.join("log"));
            }
        }
    }
    let invite = dir.join("invite");
    if invite.join("card").is_file() {
        paths.push(invite.join("log"));
    }
    let mut stamps = Vec::new();
    for path in paths {
        match ambient_store::log_stamp(&path) {
            Ok(Some((counter, len))) => stamps.push((path, counter, len)),
            Ok(None) => stamps.push((path, 0, 0)),
            Err(_) => return None,
        }
    }
    Some(stamps)
}

// FNV-1a over the paths and stamps. It only has to change when a log changes.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// A number that changes when a conversation log changes.
///
/// It only stats the logs. It does not open them. `None` means a log could not be stated.
#[must_use]
pub(crate) fn conversation_generation(dir: &Path) -> Option<u64> {
    let stamps = chat_stamps(dir)?;
    let mut hash = FNV_OFFSET;
    for (path, counter, len) in stamps {
        for byte in path.to_string_lossy().as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        hash ^= counter;
        hash = hash.wrapping_mul(FNV_PRIME);
        hash ^= len;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    Some(hash)
}

fn load_slots(dir: &Path, key: &[u8; 32]) -> Result<Vec<Slot>, CliError> {
    let mut slots = Vec::new();
    if dir.join("card").is_file() {
        slots.push(open_slot(
            dir.join("card"),
            dir.join("chats"),
            dir.join("cursor-contact"),
            key,
        )?);
    }
    if let Ok(read) = fs::read_dir(dir.join("conversations")) {
        let mut folders: Vec<_> = read
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        folders.sort();
        for folder in folders {
            if folder.join("card").is_file() {
                slots.push(open_slot(
                    folder.join("card"),
                    folder.join("log"),
                    folder.join("cursor"),
                    key,
                )?);
            }
        }
    }
    let invite = dir.join("invite");
    if invite.join("card").is_file() {
        slots.push(open_slot(
            invite.join("card"),
            invite.join("log"),
            invite.join("cursor"),
            key,
        )?);
    }
    Ok(slots)
}

fn open_slot(
    card_path: impl AsRef<Path>,
    log_path: impl AsRef<Path>,
    cursor_path: impl AsRef<Path>,
    key: &[u8; 32],
) -> Result<Slot, CliError> {
    let card_path = card_path.as_ref();
    let log_path = log_path.as_ref();
    let cursor_path = cursor_path.as_ref();
    // The stamp is read first. If the file moves between the two reads the stamp is the older
    // one, and the write is refused and merged again. The other order could lose an event.
    let stamp = log_stamp(log_path).map_err(|_| CliError::message("could not open chats"))?;
    Ok(Slot {
        card: read_card_file(card_path)?,
        wires: read_wires(log_path, key)?,
        stamp,
        arrived: Vec::new(),
        active: false,
        before: 0,
        cursor: read_cursor(cursor_path)?,
        log_path: log_path.to_path_buf(),
        cursor_path: cursor_path.to_path_buf(),
    })
}

fn ensure_invite(dir: &Path) -> Result<Slot, CliError> {
    let local = keys::open(dir)?;
    let legacy_free = dir.join("card").is_file()
        && !dir.join("chats").is_file()
        && !dir.join("conversations").exists();
    if legacy_free
        || (!dir.join("card").is_file()
            && !dir.join("conversations").exists()
            && !dir.join("invite").exists())
    {
        if !dir.join("card").is_file() {
            create_card_at(&dir.join("card"))?;
        }
        return open_slot(
            dir.join("card"),
            dir.join("chats"),
            dir.join("cursor-contact"),
            &local.store_key,
        );
    }
    let invite = dir.join("invite");
    if !invite.join("card").is_file() {
        fs::create_dir_all(&invite).map_err(|_| CliError::message("could not write card"))?;
        create_card_at(&invite.join("card"))?;
    }
    open_slot(
        invite.join("card"),
        invite.join("log"),
        invite.join("cursor"),
        &local.store_key,
    )
}

fn sole_conversation(dir: &Path) -> Result<String, CliError> {
    let local = keys::open(dir)?;
    let slots = load_slots(dir, &local.store_key)?;
    let mut ids = Vec::new();
    for slot in &slots {
        if let Some(id) = slot.space_id() {
            ids.push(id);
        }
    }
    match ids.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err(CliError::message("no conversation")),
        _ => Err(CliError::message("more than one conversation")),
    }
}

fn accept_chat(wires: &mut Vec<Vec<u8>>, arrived: &[Vec<u8>]) {
    let mut pending: Vec<Vec<u8>> = arrived.to_vec();
    for _ in 0..pending.len().saturating_add(1) {
        let batch = std::mem::take(&mut pending);
        if batch.is_empty() {
            break;
        }
        for wire in batch {
            match place(&wire, &[], wires) {
                Place::Chats => append_new(wires, wire),
                Place::Later => pending.push(wire),
                Place::Notes | Place::Skip => {}
            }
        }
    }
}

/// Write a conversation's log only if it is still the file that was read.
///
/// If a message was written while the sync waited on the relay, the log is read again, what the
/// relay delivered is merged into it again, and the write is retried. Nothing either side added
/// is lost. A message said in the meantime is pushed by the next sync, as any unsent one is.
fn write_slot(slot: &mut Slot, key: &[u8; 32]) -> Result<(), CliError> {
    for attempt in 0..WRITE_TRIES {
        match write_log_if(&slot.log_path, key, slot.stamp, &slot.wires) {
            Ok(stamp) => {
                slot.stamp = Some(stamp);
                return Ok(());
            }
            Err(StoreError::Stale) => {
                pause_before_retry(attempt);
                slot.stamp = log_stamp(&slot.log_path)
                    .map_err(|_| CliError::message("could not write chats"))?;
                slot.wires = read_wires(&slot.log_path, key)?;
                let arrived = std::mem::take(&mut slot.arrived);
                accept_chat(&mut slot.wires, &arrived);
                slot.arrived = arrived;
            }
            Err(_) => return Err(CliError::message("could not write chats")),
        }
    }
    Err(CliError::message(
        "the chat changed while syncing. Try again",
    ))
}

fn parse_note_id(text: &str) -> Result<[u8; 32], CliError> {
    if text.len() != 64 {
        return Err(CliError::message("note id must be 64 hex characters"));
    }
    let mut out = [0_u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        let start = index.saturating_mul(2);
        let pair = text
            .get(start..start.saturating_add(2))
            .ok_or_else(|| CliError::message("note id must be 64 hex characters"))?;
        *slot = u8::from_str_radix(pair, 16)
            .map_err(|_| CliError::message("note id must be 64 hex characters"))?;
    }
    Ok(out)
}

fn hex_id(bytes: &[u8]) -> String {
    crate::session::hex(bytes)
}

fn short_id(bytes: &[u8]) -> String {
    crate::session::hex(bytes).chars().take(8).collect()
}

fn read_wires(path: &Path, key: &[u8; 32]) -> Result<Vec<Vec<u8>>, CliError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    read_log(path, key).map_err(|_| CliError::message("could not open notes file"))
}

fn read_cursor(path: &Path) -> Result<u64, CliError> {
    if !path.exists() {
        return Ok(0);
    }
    let bytes = fs::read(path).map_err(|_| CliError::message("could not read cursor"))?;
    let sized: [u8; 8] = bytes
        .get(..8)
        .ok_or_else(|| CliError::message("could not read cursor"))?
        .try_into()
        .map_err(|_| CliError::message("could not read cursor"))?;
    Ok(u64::from_le_bytes(sized))
}

fn write_cursor(path: &Path, cursor: u64) -> Result<(), CliError> {
    fs::write(path, cursor.to_le_bytes()).map_err(|_| CliError::message("could not write cursor"))
}

type PushSet = BTreeSet<([u8; 32], [u8; 32])>;

fn read_pushed(path: &Path) -> Result<PushSet, CliError> {
    if !path.exists() {
        return Ok(BTreeSet::new());
    }
    let bytes = fs::read(path).map_err(|_| CliError::message("could not read push list"))?;
    let mut out = BTreeSet::new();
    let mut offset = 0;
    while offset + 64 <= bytes.len() {
        let mailbox = copy32(&bytes, offset)?;
        let id = copy32(&bytes, offset + 32)?;
        out.insert((mailbox, id));
        offset += 64;
    }
    Ok(out)
}

fn write_pushed(path: &Path, pushed: &PushSet) -> Result<(), CliError> {
    let mut bytes = Vec::new();
    for (mailbox, id) in pushed {
        bytes.extend_from_slice(mailbox);
        bytes.extend_from_slice(id);
    }
    fs::write(path, bytes).map_err(|_| CliError::message("could not write push list"))
}

fn copy32(bytes: &[u8], start: usize) -> Result<[u8; 32], CliError> {
    let slice = bytes
        .get(start..start + 32)
        .ok_or_else(|| CliError::message("truncated"))?;
    let mut out = [0_u8; 32];
    out.copy_from_slice(slice);
    Ok(out)
}

fn random32() -> Result<[u8; 32], CliError> {
    let mut bytes = [0_u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|_| CliError::message("random source failed"))?;
    Ok(bytes)
}

fn blobs_from(line: &str) -> Result<Vec<ambient_transport::Item>, CliError> {
    match decode_response(line) {
        Some(Response::Blobs { items }) => Ok(items),
        Some(Response::Err { code }) => Err(CliError::message(code)),
        _ => Err(CliError::message("relay reply rejected")),
    }
}

fn exchange(url: &str, requests: &[String]) -> Result<Vec<String>, CliError> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    check_relay_url(url)?;
    if url.trim().starts_with("wss://") {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let (mut socket, _) =
        tungstenite::connect(url).map_err(|_| CliError::message("relay unreachable"))?;
    let mut replies = Vec::new();
    for request in requests {
        socket
            .send(Message::Text(request.clone().into()))
            .map_err(|_| CliError::message("relay write failed"))?;
        match socket.read() {
            Ok(Message::Text(text)) => replies.push(text.to_string()),
            _ => return Err(CliError::message("relay read failed")),
        }
    }
    let _ = socket.close(None);
    Ok(replies)
}

/// The first bytes of a recovery file.
const RECOVERY_MAGIC: &[u8] = b"AMBRECOV1\n";
/// The most one sealed blob may be, as on a relay.
const RECOVERY_BLOB_MAX: usize = 4_194_304;
/// The largest recovery file that is read. A notebook's events are far below this.
const RECOVERY_FILE_MAX: u64 = 1 << 30;

/// Every event of the identity log and the Notes space, sealed to the identity seal key, with the
/// recovery context as the blob's binding ([ADR-0007](../../../docs/adr/0007-recovery-is-a-file.md)).
/// Only a folder that holds the root can make them.
fn recovery_blobs(dir: &Path) -> Result<Vec<Vec<u8>>, CliError> {
    let local = keys::open(dir)?;
    let Some(identity) = &local.identity else {
        return Err(CliError::message(
            "only a notebook that holds the root can make a recovery file",
        ));
    };
    let mut blobs = Vec::new();
    for wire in read_wires(&local.notes_path, &local.store_key)? {
        if verify(&wire).is_err() {
            continue;
        }
        let mut ikm = [0_u8; 32];
        getrandom::getrandom(&mut ikm).map_err(|_| CliError::message("random source failed"))?;
        let sealed = seal_blob(&identity.seal_key, &identity.recovery_mailbox, &wire, &ikm);
        ikm.fill(0);
        let blob = sealed.map_err(|_| CliError::message("could not seal recovery"))?;
        if blob.len() > RECOVERY_BLOB_MAX {
            return Err(CliError::message(
                "an event is too large for a recovery file",
            ));
        }
        blobs.push(blob);
    }
    Ok(blobs)
}

/// Write a recovery file to `dest`, whole or not at all. Returns how many events it holds.
pub(crate) fn write_recovery_file(dir: &Path, dest: &Path) -> Result<usize, CliError> {
    let blobs = recovery_blobs(dir)?;
    if blobs.is_empty() {
        return Err(CliError::message("there is nothing to keep yet"));
    }
    let mut bytes = RECOVERY_MAGIC.to_vec();
    for blob in &blobs {
        let length =
            u32::try_from(blob.len()).map_err(|_| CliError::message("recovery blob too large"))?;
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.extend_from_slice(blob);
    }
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    {
        use std::io::Write;
        let mut file = fs::File::create(&part)
            .map_err(|_| CliError::message("could not write the recovery file"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| CliError::message("could not write the recovery file"))?;
    }
    fs::rename(&part, dest).map_err(|_| {
        let _ = fs::remove_file(&part);
        CliError::message("could not finish the recovery file")
    })?;
    Ok(blobs.len())
}

/// The blobs in a recovery file. It stops at the first record that cannot be right: a length of
/// nothing, more than a blob may be, or more than is left. A length is checked against what is
/// left of the file before anything is taken from it.
fn recovery_records(bytes: &[u8]) -> Result<Vec<&[u8]>, CliError> {
    let Some(mut rest) = bytes.strip_prefix(RECOVERY_MAGIC) else {
        return Err(CliError::message("that is not a recovery file"));
    };
    let mut records = Vec::new();
    while let Some((head, tail)) = rest.split_first_chunk::<4>() {
        let length = usize::try_from(u32::from_be_bytes(*head)).unwrap_or(usize::MAX);
        if length == 0 || length > RECOVERY_BLOB_MAX || length > tail.len() {
            break;
        }
        let (blob, after) = tail.split_at(length);
        records.push(blob);
        rest = after;
    }
    Ok(records)
}

/// Copy a folder of files as they are. A link is not followed.
fn copy_plain_dir(from: &Path, to: &Path) -> Result<(), CliError> {
    let cut = || CliError::message("could not copy the files");
    fs::create_dir_all(to).map_err(|_| cut())?;
    for entry in fs::read_dir(from).map_err(|_| cut())? {
        let entry = entry.map_err(|_| cut())?;
        let kind = entry.file_type().map_err(|_| cut())?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_plain_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target).map_err(|_| cut())?;
        }
    }
    Ok(())
}

/// Restore a new folder from the recovery phrase and a recovery file. `source` is the file, or a
/// folder that holds one called `recovery`, such as a backup. Nothing is made until the file has
/// been read and at least one blob in it has opened. The restored folder gets a new device key,
/// never the old ones, and the owner revokes what they no longer have.
pub(crate) fn restore(dir: &Path, phrase: &str, source: &Path) -> Result<(), CliError> {
    if dir.join("key").exists() {
        return Err(CliError::message("folder already has a key"));
    }
    let file = if source.is_dir() {
        source.join("recovery")
    } else {
        source.to_path_buf()
    };
    let size = fs::metadata(&file)
        .map_err(|_| CliError::message("no recovery file there"))?
        .len();
    if size > RECOVERY_FILE_MAX {
        return Err(CliError::message("that recovery file is too large"));
    }
    let bytes =
        fs::read(&file).map_err(|_| CliError::message("could not read the recovery file"))?;
    let root = crate::keys::root_from_phrase(phrase)?;
    let identity =
        ambient_identity::derive(&root).map_err(|_| CliError::message("derivation failed"))?;
    let mut notes = Vec::new();
    for blob in recovery_records(&bytes)? {
        if let Ok(plain) = open_blob(identity.seal_secret(), &identity.recovery_mailbox, blob) {
            notes.push(plain);
        }
    }
    if notes.is_empty() {
        return Err(CliError::message(
            "no recovery found: the phrase may not be the one this file was made with",
        ));
    }
    fs::create_dir_all(dir).map_err(|_| CliError::message("could not create directory"))?;
    let sign = random32()?;
    let enc = random32()?;
    let mailbox = random32()?;
    let label = "restored";
    let _device = ambient_identity::device_from_seeds(&sign, &enc, &mailbox, label)
        .map_err(|_| CliError::message("could not make device"))?;
    let key_bytes = crate::keys::v1_bytes_for_restore(&root, &sign, &enc, &mailbox, label)?;
    crate::keys::write_secret_pub(&dir.join("key"), &key_bytes)?;
    let local = keys::open(dir)?;
    write_log(&local.notes_path, &local.store_key, &notes)
        .map_err(|_| CliError::message("could not write notes file"))?;
    Notebook::open(dir)?.enroll_self()?;
    // The pictures and files in notes are in a full copy, beside the recovery file.
    if source.is_dir() && source.join("note-files").is_dir() {
        copy_plain_dir(&source.join("note-files"), &dir.join("note-files"))?;
    }
    Ok(())
}

#[cfg(test)]
mod recovery_tests {
    use super::{RECOVERY_MAGIC, exchange, recovery_records, restore, sync, write_recovery_file};
    use crate::keys;
    use crate::session::Notebook;
    use ambient_transport::{Request, encode_request};
    use std::net::TcpListener;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ambient-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    fn owner(root: &std::path::Path) -> (PathBuf, String) {
        let dir = root.join("owner");
        Notebook::create(&dir).expect("create");
        Notebook::open(&dir)
            .expect("open")
            .add("Market", "buy milk and eggs")
            .expect("add");
        let phrase = crate::recovery_phrase(&dir).expect("phrase");
        (dir, phrase)
    }

    #[test]
    fn a_recovery_file_restores_the_notes_into_a_folder_with_a_new_device() {
        let root = temp("restore");
        let (dir, phrase) = owner(&root);
        let backup = root.join("backup");
        std::fs::create_dir_all(&backup).expect("dir");
        let held = write_recovery_file(&dir, &backup.join("recovery")).expect("write");
        assert!(held >= 2, "the identity log and the note: {held}");
        // It is ciphertext. Neither the title nor the words are in it, as plain bytes.
        let bytes = std::fs::read(backup.join("recovery")).expect("read");
        assert!(bytes.starts_with(RECOVERY_MAGIC));
        for word in ["Market", "buy milk", "eggs"] {
            assert!(
                !bytes
                    .windows(word.len())
                    .any(|window| window == word.as_bytes()),
                "{word} is in the file"
            );
        }
        // A folder holding it restores, and so does the file itself.
        let restored = root.join("restored");
        restore(&restored, &phrase, &backup).expect("restore from the folder");
        let book = Notebook::open(&restored).expect("open");
        assert!(book.holds_root());
        assert!(
            book.list()
                .expect("list")
                .iter()
                .any(|note| note.title == "Market")
        );
        let devices = book.devices().expect("devices");
        assert!(
            devices
                .iter()
                .any(|device| device.current && !device.revoked)
        );
        // The device key is a new one, not the old one.
        let old = keys::open(&dir).expect("old");
        let new = keys::open(&restored).expect("new");
        assert_ne!(old.device.mailbox, new.device.mailbox);
        let again = root.join("again");
        restore(&again, &phrase, &backup.join("recovery")).expect("restore from the file");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_wrong_phrase_or_a_bad_file_makes_nothing_and_does_not_panic() {
        let root = temp("bad");
        let (dir, phrase) = owner(&root);
        let file = root.join("recovery");
        write_recovery_file(&dir, &file).expect("write");
        // Another notebook's phrase does not open it, and no folder is made.
        let other = root.join("other");
        Notebook::create(&other).expect("create");
        let wrong = crate::recovery_phrase(&other).expect("phrase");
        let target = root.join("target");
        let err = restore(&target, &wrong, &file).expect_err("wrong phrase");
        assert!(err.to_string().contains("no recovery found"), "{err}");
        assert!(!target.exists(), "nothing was made");
        // A file that is not one, an empty one, and one cut short at every length.
        let junk = root.join("junk");
        std::fs::write(&junk, b"hello").expect("write");
        assert!(restore(&target, &phrase, &junk).is_err());
        std::fs::write(&junk, RECOVERY_MAGIC).expect("write");
        assert!(restore(&target, &phrase, &junk).is_err());
        let whole = std::fs::read(&file).expect("read");
        for cut in (0..whole.len()).step_by(37) {
            let _ = recovery_records(&whole[..cut]);
        }
        // A length that claims more than is in the file, and a length of nothing, stop the read.
        let mut lies = RECOVERY_MAGIC.to_vec();
        lies.extend_from_slice(&u32::MAX.to_be_bytes());
        lies.extend_from_slice(b"short");
        assert!(recovery_records(&lies).expect("records").is_empty());
        let mut nothing = RECOVERY_MAGIC.to_vec();
        nothing.extend_from_slice(&0_u32.to_be_bytes());
        assert!(recovery_records(&nothing).expect("records").is_empty());
        // A folder that already has a key is not written over.
        assert!(restore(&dir, &phrase, &file).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_notebook_that_does_not_hold_the_root_cannot_make_a_recovery_file() {
        let root = temp("paired");
        let (dir, _phrase) = owner(&root);
        let device = root.join("device");
        let offer = crate::device_offer(&device, "other").expect("offer");
        Notebook::open(&dir)
            .expect("open")
            .pair_device(&offer, "other")
            .expect("pair");
        let err = write_recovery_file(&device, &root.join("recovery")).expect_err("no root");
        assert!(err.to_string().contains("holds the root"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn syncing_with_a_relay_puts_nothing_at_the_recovery_context() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            let _ = ambient_relay::serve_listener(&listener);
        });
        let url = format!("ws://127.0.0.1:{port}");
        let root = temp("relay");
        let (dir, _phrase) = owner(&root);
        sync(&dir, &url).expect("sync");
        let local = keys::open(&dir).expect("open");
        let identity = local.identity.as_ref().expect("the root");
        let asked = encode_request(&Request::Get {
            mailbox: identity.recovery_mailbox,
            since: 0,
            limit: 500,
        });
        let replies = exchange(&url, &[asked]).expect("ask");
        let reply = replies.first().expect("a reply");
        assert!(
            super::blobs_from(reply).expect("blobs").is_empty(),
            "the relay was given a recovery blob"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
