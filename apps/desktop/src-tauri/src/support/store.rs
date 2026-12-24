//! Files of the ticket queue and of the cached "My tickets" list, under the app data folder. Each queued
//! ticket is one file, images included, so removing it removes everything.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::payload::Item;
use super::report::valid_ref;

const CACHE: &str = "tickets.json";

/// One line of "My tickets", as the server sends it (B1-API.md).
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Summary {
    pub ticket_no: String,
    #[serde(default)]
    pub report_ref: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub area: String,
    pub title: String,
    pub status: String,
    pub close_reason: Option<String>,
    pub fixed_in: Option<String>,
    pub image_count: Option<u32>,
    #[serde(default, deserialize_with = "truthy")]
    pub unread: bool,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// `unread` as a flag or as a count.
fn truthy<'de, D: serde::Deserializer<'de>>(value: D) -> Result<bool, D::Error> {
    let value = serde_json::Value::deserialize(value)?;
    Ok(value.as_bool() == Some(true) || value.as_u64().is_some_and(|count| count > 0))
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Cache {
    pub account: String,
    /// `None` when the list was never read from the server.
    pub fetched_at: Option<u64>,
    pub tickets: Vec<Summary>,
}

pub(crate) struct Store {
    dir: PathBuf,
}

impl Store {
    pub(crate) fn new(settings_dir: &Path) -> Self {
        Self {
            dir: settings_dir.join("support"),
        }
    }

    fn item_path(&self, report_ref: &str) -> Option<PathBuf> {
        valid_ref(report_ref).then(|| self.dir.join(format!("queue-{report_ref}.json")))
    }

    fn queue_paths(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("queue-"))
            .map(|entry| entry.path())
            .collect()
    }

    fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    fn write(&self, path: &Path, value: &impl Serialize) -> Result<(), &'static str> {
        std::fs::create_dir_all(&self.dir).map_err(|_| "save_failed")?;
        let bytes = serde_json::to_vec(value).map_err(|_| "save_failed")?;
        crate::atomic::write(path, &bytes).map_err(|_| "save_failed")
    }

    /// Oldest first.
    pub(crate) fn queue(&self) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .queue_paths()
            .iter()
            .filter_map(|path| Self::read(path))
            .collect();
        items.sort_by(|a, b| (a.created_at, &a.report_ref).cmp(&(b.created_at, &b.report_ref)));
        items
    }

    pub(crate) fn item(&self, report_ref: &str) -> Option<Item> {
        Self::read(&self.item_path(report_ref)?)
    }

    pub(crate) fn save(&self, item: &Item) -> Result<(), &'static str> {
        let path = self.item_path(&item.report_ref).ok_or("save_failed")?;
        self.write(&path, item)
    }

    pub(crate) fn remove(&self, report_ref: &str) {
        if let Some(path) = self.item_path(report_ref) {
            let _ = std::fs::remove_file(path);
        }
    }

    pub(crate) fn cache(&self) -> Option<Cache> {
        Self::read(&self.dir.join(CACHE))
    }

    pub(crate) fn save_cache(&self, cache: &Cache) -> Result<(), &'static str> {
        self.write(&self.dir.join(CACHE), cache)
    }

    pub(crate) fn purge(&self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }

    /// Drops everything that is not `account`'s, unreadable files included.
    pub(crate) fn keep_only(&self, account: &str) {
        for path in self.queue_paths() {
            if Self::read::<Item>(&path).is_none_or(|item| item.account != account) {
                let _ = std::fs::remove_file(path);
            }
        }
        if self.cache().is_some_and(|cache| cache.account != account) {
            let _ = std::fs::remove_file(self.dir.join(CACHE));
        }
    }
}
