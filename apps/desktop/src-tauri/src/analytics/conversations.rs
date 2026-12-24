use super::ids;
use crate::atomic;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAX_MESSAGES_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ConversationState {
    Active,
    Archived,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MessageRole {
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MessageStatus {
    Complete,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserView {
    pub(crate) scrubber_time_s: Option<f64>,
    pub(crate) selected_hero: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct MessageLine {
    pub(crate) v: u8,
    pub(crate) message_id: String,
    pub(crate) seq: u64,
    pub(crate) role: MessageRole,
    pub(crate) created_at_ms: Option<u64>,
    pub(crate) action_id: Option<String>,
    pub(crate) status: Option<MessageStatus>,
    pub(crate) text: String,
    pub(crate) view: Option<UserView>,
    pub(crate) provider: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) note_ids: Vec<String>,
    pub(crate) usage: Option<Value>,
    pub(crate) feedback: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConversationTotals {
    pub(crate) actions: u64,
    pub(crate) calls: u64,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
    pub(crate) cache_read_tokens: Option<u64>,
    pub(crate) cache_write_tokens: Option<u64>,
    pub(crate) cost_nano_usd: Option<u64>,
    pub(crate) cost_complete: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConversationMeta {
    pub(crate) v: u8,
    pub(crate) conversation_id: String,
    pub(crate) scope: String,
    pub(crate) state: ConversationState,
    pub(crate) title: Option<String>,
    pub(crate) created_at_ms: Option<u64>,
    pub(crate) updated_at_ms: Option<u64>,
    pub(crate) message_count: u64,
    pub(crate) last_provider: Option<String>,
    pub(crate) last_model: Option<String>,
    pub(crate) summary: Option<Value>,
    pub(crate) totals: ConversationTotals,
}

#[derive(Clone, Debug)]
pub(crate) struct ConversationSnapshot {
    pub(crate) directory: PathBuf,
    pub(crate) meta: ConversationMeta,
    pub(crate) messages: Vec<MessageLine>,
}

pub(crate) fn ensure_active(
    match_dir: &Path,
    now_ms: u64,
) -> Result<ConversationSnapshot, &'static str> {
    migrate_legacy_chat(match_dir, now_ms)?;
    let mut snapshots = snapshots(match_dir)?;
    let mut active = snapshots
        .drain(..)
        .filter(|snapshot| snapshot.meta.state == ConversationState::Active)
        .collect::<Vec<_>>();
    match active.len() {
        0 => create_active(match_dir, now_ms),
        1 => {
            let mut active = active.remove(0);
            repair_message_count(&mut active)?;
            Ok(active)
        }
        _ => Err("chat_invalid"),
    }
}

pub(crate) fn snapshots(match_dir: &Path) -> Result<Vec<ConversationSnapshot>, &'static str> {
    let root = match_dir.join("conversations");
    match fs::read_dir(&root) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err("storage_unavailable"),
        Ok(entries) => {
            let mut snapshots = Vec::new();
            for entry in entries {
                let entry = entry.map_err(|_| "storage_unavailable")?;
                let directory = entry.path();
                if !directory.is_dir()
                    || !ids::is_uuid_v7(
                        directory
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or_default(),
                    )
                {
                    continue;
                }
                // A crash can leave a UUID-named directory before meta.json is published.
                // Preserve that data and ignore it so it cannot lock this match out.
                if !directory.join("meta.json").exists() {
                    continue;
                }
                let meta = read_meta(&directory)?;
                if meta.conversation_id
                    != directory
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                    || meta.v != 1
                    || meta.scope != "match"
                {
                    return Err("chat_invalid");
                }
                let messages = read_messages(&directory)?;
                snapshots.push(ConversationSnapshot {
                    directory,
                    meta,
                    messages,
                });
            }
            Ok(snapshots)
        }
    }
}

pub(crate) fn provider_history(snapshot: &ConversationSnapshot) -> Vec<Value> {
    snapshot
        .messages
        .iter()
        .filter_map(|message| {
            let display_turn = transcript_turn(message)?;
            Some(json!({
                "provider": message.provider.as_deref().or(snapshot.meta.last_provider.as_deref()).unwrap_or("unknown"),
                "model": message.model.as_deref().or(snapshot.meta.last_model.as_deref()).unwrap_or("unknown"),
                "message": display_turn
            }))
        })
        .collect()
}

pub(crate) fn append_user(
    match_dir: &Path,
    action_id: &str,
    text: &str,
    view: UserView,
    provider: &str,
    model: &str,
    now_ms: u64,
) -> Result<ConversationSnapshot, &'static str> {
    if !ids::is_uuid_v7(action_id) {
        return Err("chat_invalid");
    }
    let mut snapshot = ensure_active(match_dir, now_ms)?;
    if let Some(last) = snapshot.messages.last() {
        if last.role == MessageRole::User {
            let failed = MessageLine {
                v: 1,
                message_id: ids::uuid_v7_at(now_ms)?,
                seq: snapshot.messages.len() as u64,
                role: MessageRole::Assistant,
                created_at_ms: Some(now_ms),
                action_id: last.action_id.clone(),
                status: Some(MessageStatus::Failed),
                text: String::new(),
                view: None,
                provider: snapshot.meta.last_provider.clone(),
                model: snapshot.meta.last_model.clone(),
                note_ids: Vec::new(),
                usage: None,
                feedback: None,
            };
            append_line(&snapshot.directory, &failed)?;
            snapshot.messages.push(failed);
        }
    }
    let line = MessageLine {
        v: 1,
        message_id: ids::uuid_v7_at(now_ms)?,
        seq: snapshot.messages.len() as u64,
        role: MessageRole::User,
        created_at_ms: Some(now_ms),
        action_id: Some(action_id.to_owned()),
        status: None,
        text: text.to_owned(),
        view: Some(view),
        provider: None,
        model: None,
        note_ids: Vec::new(),
        usage: None,
        feedback: None,
    };
    append_line(&snapshot.directory, &line)?;
    snapshot.messages.push(line);
    snapshot.meta.message_count = snapshot.messages.len() as u64;
    snapshot.meta.updated_at_ms = Some(now_ms);
    if snapshot.meta.title.is_none() {
        snapshot.meta.title = Some(title_from(text));
    }
    snapshot.meta.last_provider = Some(provider.to_owned());
    snapshot.meta.last_model = Some(model.to_owned());
    write_meta(&snapshot.directory, &snapshot.meta)?;
    Ok(snapshot)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn append_assistant(
    match_dir: &Path,
    action_id: &str,
    text: &str,
    status: MessageStatus,
    provider: &str,
    model: &str,
    note_ids: Vec<String>,
    usage: Option<Value>,
    now_ms: u64,
) -> Result<ConversationSnapshot, &'static str> {
    if !ids::is_uuid_v7(action_id) {
        return Err("chat_invalid");
    }
    let snapshots = snapshots(match_dir)?;
    let mut candidates = snapshots
        .into_iter()
        .filter(|snapshot| {
            snapshot.messages.iter().any(|message| {
                message.role == MessageRole::User && message.action_id.as_deref() == Some(action_id)
            })
        })
        .collect::<Vec<_>>();
    if candidates.len() != 1 {
        return Err("chat_invalid");
    }
    let mut snapshot = candidates.remove(0);
    if let Some(existing) = snapshot.messages.iter().find(|message| {
        message.role == MessageRole::Assistant && message.action_id.as_deref() == Some(action_id)
    }) {
        if existing.text == text && existing.status == Some(status) {
            return Ok(snapshot);
        }
        return Err("chat_invalid");
    }
    let line = MessageLine {
        v: 1,
        message_id: ids::uuid_v7_at(now_ms)?,
        seq: snapshot.messages.len() as u64,
        role: MessageRole::Assistant,
        created_at_ms: Some(now_ms),
        action_id: Some(action_id.to_owned()),
        status: Some(status),
        text: text.to_owned(),
        view: None,
        provider: Some(provider.to_owned()),
        model: Some(model.to_owned()),
        note_ids,
        usage,
        feedback: None,
    };
    append_line(&snapshot.directory, &line)?;
    snapshot.messages.push(line);
    snapshot.meta.message_count = snapshot.messages.len() as u64;
    snapshot.meta.updated_at_ms = Some(now_ms);
    snapshot.meta.last_provider = Some(provider.to_owned());
    snapshot.meta.last_model = Some(model.to_owned());
    write_meta(&snapshot.directory, &snapshot.meta)?;
    Ok(snapshot)
}

#[allow(dead_code)]
pub(crate) fn append_legacy_display_message(
    match_dir: &Path,
    provider: &str,
    model: &str,
    role: &str,
    text: &str,
    now_ms: u64,
) -> Result<ConversationSnapshot, &'static str> {
    let mut snapshot = ensure_active(match_dir, now_ms)?;
    let role = match role {
        "user" => MessageRole::User,
        "assistant" => MessageRole::Assistant,
        _ => return Ok(snapshot),
    };
    let line = MessageLine {
        v: 1,
        message_id: ids::uuid_v7_at(now_ms)?,
        seq: snapshot.messages.len() as u64,
        role,
        created_at_ms: Some(now_ms),
        action_id: None,
        status: (role == MessageRole::Assistant).then_some(MessageStatus::Complete),
        text: text.to_owned(),
        view: (role == MessageRole::User).then_some(UserView {
            scrubber_time_s: None,
            selected_hero: None,
        }),
        provider: (role == MessageRole::Assistant).then(|| provider.to_owned()),
        model: (role == MessageRole::Assistant).then(|| model.to_owned()),
        note_ids: Vec::new(),
        usage: None,
        feedback: None,
    };
    append_line(&snapshot.directory, &line)?;
    snapshot.messages.push(line);
    snapshot.meta.message_count = snapshot.messages.len() as u64;
    snapshot.meta.updated_at_ms = Some(now_ms);
    write_meta(&snapshot.directory, &snapshot.meta)?;
    Ok(snapshot)
}

pub(crate) fn update_totals(
    directory: &Path,
    totals: ConversationTotals,
) -> Result<(), &'static str> {
    let mut meta = read_meta(directory)?;
    let messages = read_messages(directory)?;
    meta.message_count = messages.len() as u64;
    meta.totals = totals;
    write_meta(directory, &meta)
}

pub(crate) fn archive_active_and_create(
    match_dir: &Path,
    now_ms: u64,
) -> Result<ConversationSnapshot, &'static str> {
    let active = ensure_active(match_dir, now_ms)?;
    let mut archived = active.meta.clone();
    archived.state = ConversationState::Archived;
    archived.updated_at_ms = Some(now_ms);
    write_meta(&active.directory, &archived)?;
    match create_active(match_dir, now_ms) {
        Ok(snapshot) => Ok(snapshot),
        Err(error) => {
            // Keep the previous conversation active if a new folder cannot be published.
            let _ = write_meta(&active.directory, &active.meta);
            Err(error)
        }
    }
}

pub(crate) fn transcript_turn(line: &MessageLine) -> Option<Value> {
    (!line.text.is_empty()).then(|| {
        json!({
            "role": match line.role { MessageRole::User => "user", MessageRole::Assistant => "assistant" },
            "content": line.text
        })
    })
}

fn create_active(match_dir: &Path, now_ms: u64) -> Result<ConversationSnapshot, &'static str> {
    let root = match_dir.join("conversations");
    fs::create_dir_all(&root).map_err(|_| "storage_unavailable")?;
    let id = ids::uuid_v7_at(now_ms)?;
    let directory = root.join(&id);
    let staging = root.join(format!(".create-{id}.tmp"));
    fs::create_dir(&staging).map_err(|_| "storage_unavailable")?;
    if File::create(staging.join("messages.jsonl"))
        .and_then(|file| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_dir_all(&staging);
        return Err("storage_unavailable");
    }
    let meta = ConversationMeta {
        v: 1,
        conversation_id: id,
        scope: "match".into(),
        state: ConversationState::Active,
        title: None,
        created_at_ms: Some(now_ms),
        updated_at_ms: Some(now_ms),
        message_count: 0,
        last_provider: None,
        last_model: None,
        summary: None,
        totals: ConversationTotals::default(),
    };
    if let Err(error) = write_meta(&staging, &meta) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    let staged_meta = read_meta(&staging)?;
    if staged_meta != meta || !read_messages(&staging)?.is_empty() {
        return Err("chat_invalid");
    }
    fs::rename(&staging, &directory).map_err(|_| "storage_unavailable")?;
    Ok(ConversationSnapshot {
        directory,
        meta,
        messages: Vec::new(),
    })
}

fn repair_message_count(snapshot: &mut ConversationSnapshot) -> Result<(), &'static str> {
    let count = snapshot.messages.len() as u64;
    if snapshot.meta.message_count != count {
        snapshot.meta.message_count = count;
        write_meta(&snapshot.directory, &snapshot.meta)?;
    }
    Ok(())
}

fn read_meta(directory: &Path) -> Result<ConversationMeta, &'static str> {
    let bytes = fs::read(directory.join("meta.json")).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "chat_invalid"
        } else {
            "storage_unavailable"
        }
    })?;
    serde_json::from_slice(&bytes).map_err(|_| "chat_invalid")
}

fn write_meta(directory: &Path, meta: &ConversationMeta) -> Result<(), &'static str> {
    let bytes = serde_json::to_vec_pretty(meta).map_err(|_| "chat_storage_failed")?;
    atomic::write(&directory.join("meta.json"), &bytes).map_err(|_| "chat_storage_failed")
}

fn read_messages(directory: &Path) -> Result<Vec<MessageLine>, &'static str> {
    let path = directory.join("messages.jsonl");
    let bytes = match fs::read(&path) {
        Ok(bytes) if bytes.len() as u64 <= MAX_MESSAGES_BYTES => bytes,
        Ok(_) => return Err("chat_too_large"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err("chat_invalid"),
        Err(_) => return Err("storage_unavailable"),
    };
    let complete_len = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |index| index + 1);
    let mut messages = Vec::new();
    for line in bytes[..complete_len].split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let message: MessageLine = serde_json::from_slice(line).map_err(|_| "chat_invalid")?;
        if message.v != 1
            || message.seq != messages.len() as u64
            || !ids::is_uuid_v7(&message.message_id)
            || (message.role == MessageRole::User
                && (message.status.is_some() || message.view.is_none()))
            || (message.role == MessageRole::Assistant && message.status.is_none())
        {
            return Err("chat_invalid");
        }
        messages.push(message);
    }
    Ok(messages)
}

fn append_line(directory: &Path, message: &MessageLine) -> Result<(), &'static str> {
    let path = directory.join("messages.jsonl");
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(false)
        .open(&path)
        .map_err(|_| "storage_unavailable")?;
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(0))
        .map_err(|_| "storage_unavailable")?;
    file.read_to_end(&mut bytes)
        .map_err(|_| "storage_unavailable")?;
    if bytes.len() as u64 > MAX_MESSAGES_BYTES {
        return Err("chat_too_large");
    }
    let valid_len = if !bytes.is_empty() && bytes.last() != Some(&b'\n') {
        let length = bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |index| index as u64 + 1);
        file.set_len(length).map_err(|_| "storage_unavailable")?;
        length
    } else {
        bytes.len() as u64
    };
    file.seek(SeekFrom::End(0))
        .map_err(|_| "storage_unavailable")?;
    let mut encoded = serde_json::to_vec(message).map_err(|_| "chat_storage_failed")?;
    encoded.push(b'\n');
    if valid_len.saturating_add(encoded.len() as u64) > MAX_MESSAGES_BYTES {
        return Err("chat_too_large");
    }
    file.write_all(&encoded)
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_all())
        .map_err(|_| "storage_unavailable")
}

fn migrate_legacy_chat(match_dir: &Path, now_ms: u64) -> Result<(), &'static str> {
    let legacy_path = match_dir.join("chat.json");
    let bytes = match fs::metadata(&legacy_path) {
        Ok(metadata) if metadata.len() > MAX_MESSAGES_BYTES => return Err("chat_too_large"),
        Ok(_) => fs::read(&legacy_path).map_err(|_| "storage_unavailable")?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("storage_unavailable"),
    };
    let rows: Vec<Value> = serde_json::from_slice(&bytes).map_err(|_| "chat_invalid")?;
    let turns = rows.iter().filter_map(legacy_turn).collect::<Vec<_>>();
    let existing = snapshots(match_dir)?;
    let matching = existing
        .iter()
        .filter(|snapshot| is_migrated_match(snapshot, &turns))
        .count();
    if matching > 1 {
        return Err("chat_invalid");
    }
    if matching == 0 {
        let state = if existing
            .iter()
            .any(|snapshot| snapshot.meta.state == ConversationState::Active)
        {
            ConversationState::Archived
        } else {
            ConversationState::Active
        };
        write_legacy_conversation(match_dir, &bytes, &turns, now_ms, state)?;
    }
    let verified = snapshots(match_dir)?;
    if verified
        .iter()
        .filter(|snapshot| is_migrated_match(snapshot, &turns))
        .count()
        != 1
        || verified
            .iter()
            .filter(|snapshot| snapshot.meta.state == ConversationState::Active)
            .count()
            > 1
    {
        return Err("chat_invalid");
    }
    fs::remove_file(legacy_path).map_err(|_| "storage_unavailable")
}

fn write_legacy_conversation(
    match_dir: &Path,
    legacy_bytes: &[u8],
    turns: &[(MessageRole, String, Option<String>, Option<String>)],
    now_ms: u64,
    state: ConversationState,
) -> Result<(), &'static str> {
    let root = match_dir.join("conversations");
    fs::create_dir_all(&root).map_err(|_| "storage_unavailable")?;
    let digest = Sha256::digest(legacy_bytes);
    let mut digest_hex = String::with_capacity(64);
    for byte in digest {
        digest_hex.push_str(&format!("{byte:02x}"));
    }
    let staging = root.join(format!(
        ".migration-{digest_hex}-{}.tmp",
        ids::uuid_v7_at(now_ms)?
    ));
    fs::create_dir(&staging).map_err(|_| "storage_unavailable")?;
    let id = ids::uuid_v7_at(now_ms)?;
    let mut messages = Vec::with_capacity(turns.len());
    for (seq, (role, text, provider, model)) in turns.iter().enumerate() {
        messages.push(MessageLine {
            v: 1,
            message_id: ids::uuid_v7_at(now_ms.saturating_add(seq as u64))?,
            seq: seq as u64,
            role: *role,
            created_at_ms: None,
            action_id: None,
            status: (*role == MessageRole::Assistant).then_some(MessageStatus::Complete),
            text: text.clone(),
            view: (*role == MessageRole::User).then_some(UserView {
                scrubber_time_s: None,
                selected_hero: None,
            }),
            provider: provider.clone(),
            model: model.clone(),
            note_ids: Vec::new(),
            usage: None,
            feedback: None,
        });
    }
    let meta = ConversationMeta {
        v: 1,
        conversation_id: id.clone(),
        scope: "match".into(),
        state,
        title: turns
            .iter()
            .find(|(role, _, _, _)| *role == MessageRole::User)
            .map(|(_, text, _, _)| title_from(text)),
        created_at_ms: None,
        updated_at_ms: Some(now_ms),
        message_count: messages.len() as u64,
        last_provider: turns
            .iter()
            .rev()
            .find_map(|(_, _, provider, _)| provider.clone()),
        last_model: turns
            .iter()
            .rev()
            .find_map(|(_, _, _, model)| model.clone()),
        summary: None,
        totals: ConversationTotals::default(),
    };
    let mut jsonl = Vec::new();
    for message in &messages {
        serde_json::to_writer(&mut jsonl, message).map_err(|_| "chat_storage_failed")?;
        jsonl.push(b'\n');
    }
    let path = staging.join("messages.jsonl");
    let mut file = File::create(&path).map_err(|_| "storage_unavailable")?;
    file.write_all(&jsonl)
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_all())
        .map_err(|_| "storage_unavailable")?;
    drop(file);
    write_meta(&staging, &meta)?;

    let staged_meta = read_meta(&staging)?;
    let staged_messages = read_messages(&staging)?;
    if staged_meta.message_count != turns.len() as u64
        || staged_messages.len() != turns.len()
        || !is_migrated_match(
            &ConversationSnapshot {
                directory: staging.clone(),
                meta: staged_meta,
                messages: staged_messages,
            },
            turns,
        )
    {
        return Err("chat_invalid");
    }
    let destination = root.join(id);
    fs::rename(staging, destination).map_err(|_| "storage_unavailable")
}

fn is_migrated_match(
    snapshot: &ConversationSnapshot,
    expected: &[(MessageRole, String, Option<String>, Option<String>)],
) -> bool {
    snapshot.meta.v == 1
        && snapshot.meta.scope == "match"
        && snapshot.meta.created_at_ms.is_none()
        && snapshot.messages.len() == expected.len()
        && snapshot
            .messages
            .iter()
            .zip(expected)
            .all(|(message, expected)| {
                message.role == expected.0
                    && message.text == expected.1
                    && message.created_at_ms.is_none()
                    && message.action_id.is_none()
                    && message.provider == expected.2
                    && message.model == expected.3
            })
}

fn legacy_turn(entry: &Value) -> Option<(MessageRole, String, Option<String>, Option<String>)> {
    let message = entry.get("message").unwrap_or(entry);
    let role = match message.get("role").and_then(Value::as_str)? {
        "user" => MessageRole::User,
        "assistant" => MessageRole::Assistant,
        _ => return None,
    };
    let content = message.get("content")?;
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };
    if text.is_empty() {
        return None;
    }
    let provider = (role == MessageRole::Assistant)
        .then(|| {
            entry
                .get("provider")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .flatten();
    let model = (role == MessageRole::Assistant)
        .then(|| {
            entry
                .get("model")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .flatten();
    Some((role, text, provider, model))
}

fn title_from(text: &str) -> String {
    text.chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn match_dir(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("kohbor-conversation-{label}-{stamp}"));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn corrupt_legacy_chat_stays_in_place() {
        let dir = match_dir("malformed");
        let old = dir.join("chat.json");
        fs::write(&old, b"[broken").unwrap();
        assert_eq!(ensure_active(&dir, 10).err(), Some("chat_invalid"));
        assert!(old.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_crash_after_new_conversation_write_does_not_duplicate_messages() {
        let dir = match_dir("migration-retry");
        let old_rows = json!([
            {"provider":"anthropic","model":"claude-opus-5-5","message":{"role":"user","content":"old question"}},
            {"provider":"anthropic","model":"claude-opus-5-5","message":{"role":"assistant","content":[{"type":"thinking","thinking":"private"},{"type":"text","text":"old answer"}]}},
            {"provider":"anthropic","model":"claude-opus-5-5","message":{"role":"user","content":[{"type":"tool_result","content":"not display text"}]}}
        ]);
        let old_path = dir.join("chat.json");
        let old_bytes = serde_json::to_vec(&old_rows).unwrap();
        fs::write(&old_path, &old_bytes).unwrap();
        let turns = old_rows
            .as_array()
            .unwrap()
            .iter()
            .filter_map(legacy_turn)
            .collect::<Vec<_>>();

        write_legacy_conversation(&dir, &old_bytes, &turns, 100, ConversationState::Active)
            .unwrap();
        assert!(old_path.exists()); // Simulated crash before legacy removal.
        let snapshot = ensure_active(&dir, 101).unwrap();
        assert_eq!(snapshot.messages.len(), 2);
        assert_eq!(snapshot.meta.created_at_ms, None);
        assert_eq!(snapshot.messages[0].text, "old question");
        assert_eq!(snapshot.messages[1].text, "old answer");
        assert!(!old_path.exists());
        assert_eq!(snapshots(&dir).unwrap().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn torn_message_tail_is_ignored_then_repaired_on_append() {
        let dir = match_dir("torn");
        let snapshot = ensure_active(&dir, 100).unwrap();
        fs::write(snapshot.directory.join("messages.jsonl"), b"{\"v\":1,").unwrap();
        let appended = append_user(
            &dir,
            "018f5e3d-7a00-7000-8000-000000000001",
            "visible question",
            UserView {
                scrubber_time_s: None,
                selected_hero: None,
            },
            "anthropic",
            "claude-opus-5-5",
            101,
        )
        .unwrap();
        assert_eq!(appended.messages.len(), 1);
        let raw = fs::read_to_string(appended.directory.join("messages.jsonl")).unwrap();
        assert_eq!(raw.lines().count(), 1);
        assert!(raw.contains("visible question"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn one_action_persists_only_one_user_and_one_display_assistant_line() {
        let dir = match_dir("one-action");
        let action_id = "018f5e3d-7a00-7000-8000-000000000001";
        append_user(
            &dir,
            action_id,
            "visible question",
            UserView {
                scrubber_time_s: Some(42.0),
                selected_hero: Some("axe".into()),
            },
            "anthropic",
            "claude-opus-5-5",
            100,
        )
        .unwrap();
        append_assistant(
            &dir,
            action_id,
            "visible answer",
            MessageStatus::Complete,
            "anthropic",
            "claude-opus-5-5",
            vec!["note-id".into()],
            Some(json!({"calls":1,"input":Some(10),"output":Some(4)})),
            101,
        )
        .unwrap();
        append_assistant(
            &dir,
            action_id,
            "visible answer",
            MessageStatus::Complete,
            "anthropic",
            "claude-opus-5-5",
            vec!["note-id".into()],
            Some(json!({"calls":1,"input":Some(10),"output":Some(4)})),
            102,
        )
        .unwrap();

        let snapshot = snapshots(&dir).unwrap().remove(0);
        assert_eq!(snapshot.messages.len(), 2);
        assert_eq!(snapshot.messages[0].action_id.as_deref(), Some(action_id));
        assert_eq!(snapshot.messages[1].action_id.as_deref(), Some(action_id));
        let raw = fs::read_to_string(snapshot.directory.join("messages.jsonl")).unwrap();
        assert!(raw.contains("visible question"));
        assert!(raw.contains("visible answer"));
        for transient in ["thinking", "tool_use", "tool_result"] {
            assert!(!raw.contains(transient));
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn new_conversation_archives_without_erasing_the_previous_messages() {
        let dir = match_dir("archive");
        append_user(
            &dir,
            "018f5e3d-7a00-7000-8000-000000000001",
            "question",
            UserView {
                scrubber_time_s: Some(20.0),
                selected_hero: Some("axe".into()),
            },
            "anthropic",
            "claude-opus-5-5",
            100,
        )
        .unwrap();
        let previous = snapshots(&dir).unwrap().remove(0);
        let active = archive_active_and_create(&dir, 101).unwrap();
        let all = snapshots(&dir).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(
            all.iter()
                .filter(|row| row.meta.state == ConversationState::Active)
                .count(),
            1
        );
        let archived = all
            .iter()
            .find(|row| row.meta.conversation_id == previous.meta.conversation_id)
            .unwrap();
        assert_eq!(archived.messages.len(), 1);
        assert_eq!(active.messages.len(), 0);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn uuid_folder_without_meta_does_not_block_the_match_or_get_deleted() {
        let dir = match_dir("meta-less");
        let stale = dir
            .join("conversations")
            .join("018f5e3d-7a00-7000-8000-000000000001");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("messages.jsonl"), b"old staged bytes\n").unwrap();

        let active = ensure_active(&dir, 100).unwrap();

        assert_eq!(active.meta.state, ConversationState::Active);
        assert!(stale.exists());
        assert_eq!(snapshots(&dir).unwrap().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unmatched_chat_next_to_active_is_imported_archived_and_removed() {
        let dir = match_dir("downgrade-upgrade");
        let active = append_user(
            &dir,
            "018f5e3d-7a00-7000-8000-000000000001",
            "new conversation question",
            UserView {
                scrubber_time_s: None,
                selected_hero: None,
            },
            "anthropic",
            "claude-opus-5-5",
            100,
        )
        .unwrap();
        let legacy = json!([
            {"provider":"anthropic","model":"claude-opus-5-5","message":{"role":"user","content":"restored old question"}},
            {"provider":"anthropic","model":"claude-opus-5-5","message":{"role":"assistant","content":"restored old answer"}}
        ]);
        let old_path = dir.join("chat.json");
        fs::write(&old_path, serde_json::to_vec(&legacy).unwrap()).unwrap();

        let still_active = ensure_active(&dir, 101).unwrap();
        let all = snapshots(&dir).unwrap();
        let imported = all
            .iter()
            .find(|snapshot| {
                snapshot
                    .messages
                    .first()
                    .is_some_and(|message| message.text == "restored old question")
            })
            .unwrap();

        assert_eq!(
            still_active.meta.conversation_id,
            active.meta.conversation_id
        );
        assert_eq!(imported.meta.state, ConversationState::Archived);
        assert_eq!(imported.messages.len(), 2);
        assert!(!old_path.exists());
        assert_eq!(all.len(), 2);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_migration_staging_folder_is_preserved_when_legacy_chat_is_absent() {
        let dir = match_dir("stale-migration-stage");
        let staging = dir.join("conversations/.migration-old.tmp");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("preserve.bin"), b"unimported data").unwrap();

        ensure_active(&dir, 100).unwrap();

        assert_eq!(
            fs::read(staging.join("preserve.bin")).unwrap(),
            b"unimported data"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn new_user_line_closes_a_dangling_user_action_as_failed() {
        let dir = match_dir("dangling-user");
        let first_action = "018f5e3d-7a00-7000-8000-000000000001";
        let second_action = "018f5e3d-7a00-7000-8000-000000000002";
        let view = || UserView {
            scrubber_time_s: None,
            selected_hero: None,
        };
        append_user(
            &dir,
            first_action,
            "first",
            view(),
            "anthropic",
            "claude-opus-5-5",
            100,
        )
        .unwrap();

        let snapshot = append_user(
            &dir,
            second_action,
            "second",
            view(),
            "anthropic",
            "claude-opus-5-5",
            101,
        )
        .unwrap();

        assert_eq!(snapshot.messages.len(), 3);
        assert_eq!(snapshot.messages[1].role, MessageRole::Assistant);
        assert_eq!(
            snapshot.messages[1].action_id.as_deref(),
            Some(first_action)
        );
        assert_eq!(snapshot.messages[1].status, Some(MessageStatus::Failed));
        assert!(snapshot.messages[1].text.is_empty());
        assert_eq!(
            snapshot.messages[2].action_id.as_deref(),
            Some(second_action)
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn assistant_line_keeps_every_note_id() {
        let dir = match_dir("multiple-note-ids");
        let action_id = "018f5e3d-7a00-7000-8000-000000000001";
        append_user(
            &dir,
            action_id,
            "question",
            UserView {
                scrubber_time_s: None,
                selected_hero: None,
            },
            "anthropic",
            "claude-opus-5-5",
            100,
        )
        .unwrap();

        let snapshot = append_assistant(
            &dir,
            action_id,
            "answer",
            MessageStatus::Complete,
            "anthropic",
            "claude-opus-5-5",
            vec!["first-note.md".into(), "second-note.md".into()],
            None,
            101,
        )
        .unwrap();

        assert_eq!(
            snapshot.messages[1].note_ids,
            ["first-note.md", "second-note.md"]
        );
        assert_eq!(snapshot.messages[1].usage, None);
        let _ = fs::remove_dir_all(dir);
    }
}
