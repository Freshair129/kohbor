//! Devices of the signed-in Kohbor account: the opt-in heartbeat and the list shown on the Account page.
//!
//! Off by default. While off, nothing about this PC is sent. The player's switch is stored with the account it
//! was given for, so another account on the same PC starts off. While on, every two minutes the app calls
//! `kohbor_device_seen` with a fixed label, the platform and the app version; the server reads the IP and
//! country from the request (`supabase/sql/20261224000000_kohbor_devices.sql`, not applied yet). Turning it
//! off asks the server to drop this session's row and keeps asking until that is answered.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::account_supabase::SupabaseAuth;
use crate::command_error::{CommandError, CommandResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const FILE: &str = "device-share.json";
const EVERY: Duration = Duration::from_secs(120);
const FIRST_AFTER: Duration = Duration::from_secs(10);
/// A fixed name: the Windows computer name often carries a person's name.
const LABEL: &str = "Windows PC";

/// The signed-in account, as much as this module needs.
pub(crate) trait Account: Send + Sync {
    fn user_id(&self) -> Option<String>;
    /// Calls a database function as the signed-in account and returns the response body.
    fn rpc(&self, name: &str, body: &str) -> Result<Vec<u8>, &'static str>;
}

impl Account for SupabaseAuth {
    fn user_id(&self) -> Option<String> {
        SupabaseAuth::user_id(self)
    }
    fn rpc(&self, name: &str, body: &str) -> Result<Vec<u8>, &'static str> {
        SupabaseAuth::rpc(self, name, body.as_bytes())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Choice {
    /// The account that switched sharing on.
    share_for: Option<String>,
    /// The account whose row still has to be removed on the server.
    forget_for: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Device {
    is_current: bool,
    label: Option<String>,
    platform: Option<String>,
    app_version: Option<String>,
    signed_in_at: Option<String>,
    last_seen: Option<String>,
    online: bool,
    ip: Option<String>,
    country: Option<String>,
}

pub(crate) struct Devices {
    file: PathBuf,
    account: Arc<dyn Account>,
    lock: Mutex<()>,
}

impl Devices {
    pub(crate) fn new(dir: &Path, account: Arc<dyn Account>) -> Self {
        Self {
            file: dir.join(FILE),
            account,
            lock: Mutex::new(()),
        }
    }

    fn read(&self) -> Choice {
        std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write(&self, choice: &Choice) -> Result<(), &'static str> {
        let text = serde_json::to_string(choice).map_err(|_| "DEVICES_SAVE_FAILED")?;
        crate::atomic::write(&self.file, text.as_bytes()).map_err(|_| "DEVICES_SAVE_FAILED")
    }

    pub(crate) fn sharing(&self) -> bool {
        let user = self.account.user_id();
        user.is_some() && self.read().share_for == user
    }

    pub(crate) fn set_sharing(&self, on: bool) -> Result<(), &'static str> {
        let user = self.account.user_id().ok_or("DEVICES_SIGNED_OUT")?;
        {
            let _guard = crate::util::lock(&self.lock);
            let mut choice = self.read();
            if on {
                choice.share_for = Some(user);
                choice.forget_for = None;
            } else {
                choice.share_for = None;
                choice.forget_for = Some(user);
            }
            self.write(&choice)?;
        }
        self.tick();
        Ok(())
    }

    /// One round: the heartbeat while sharing is on, or the pending removal. Failures are tried again later.
    pub(crate) fn tick(&self) {
        let _guard = crate::util::lock(&self.lock);
        let Some(user) = self.account.user_id() else {
            return;
        };
        let mut choice = self.read();
        if choice.share_for.as_ref() == Some(&user) {
            let body = json!({
                "p_label": LABEL,
                "p_platform": "windows",
                "p_app_version": env!("CARGO_PKG_VERSION"),
            });
            let _ = self.account.rpc("kohbor_device_seen", &body.to_string());
        } else if choice.forget_for.as_ref() == Some(&user)
            && self.account.rpc("kohbor_device_forget", "{}").is_ok()
        {
            choice.forget_for = None;
            let _ = self.write(&choice);
        }
    }

    /// `devices` is null when the list could not be read: unknown, not empty.
    pub(crate) fn view(&self) -> Value {
        let devices = self
            .account
            .rpc("kohbor_device_list", "{}")
            .ok()
            .and_then(|body| serde_json::from_slice::<Vec<Device>>(&body).ok());
        json!({ "share": self.sharing(), "devices": devices })
    }
}

/// Account-side work on its own thread (CORE-003): no game, overlay or alert path waits for it.
pub(crate) fn start(settings_dir: &Path, auth: SupabaseAuth) -> Arc<Devices> {
    let devices = Arc::new(Devices::new(settings_dir, Arc::new(auth)));
    let worker = devices.clone();
    let spawned = std::thread::Builder::new()
        .name("device-heartbeat".to_owned())
        .spawn(move || {
            std::thread::sleep(FIRST_AFTER);
            loop {
                worker.tick();
                std::thread::sleep(EVERY);
            }
        });
    if spawned.is_err() {
        crate::log_warn!(
            "account",
            "heartbeat_not_started",
            "device heartbeat did not start"
        );
    }
    devices
}

async fn on_worker(
    webview: &tauri::Webview,
    devices: &Arc<Devices>,
    set: Option<bool>,
) -> CommandResult<Value> {
    if webview.label() != "control" {
        return Err("DEVICES_CONTROL_WINDOW_ONLY".into());
    }
    let devices = devices.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(on) = set {
            devices.set_sharing(on)?;
        }
        Ok::<_, &'static str>(devices.view())
    })
    .await
    .map_err(|_| CommandError::from("DEVICES_UNAVAILABLE"))?
    .map_err(CommandError::from)
}

#[tauri::command]
pub(crate) async fn devices_list(
    webview: tauri::Webview,
    devices: tauri::State<'_, Arc<Devices>>,
) -> CommandResult<Value> {
    on_worker(&webview, devices.inner(), None).await
}

/// The renderer shows what is sent beside the switch; nothing else turns sharing on.
#[tauri::command]
pub(crate) async fn devices_share_set(
    webview: tauri::Webview,
    devices: tauri::State<'_, Arc<Devices>>,
    share: bool,
) -> CommandResult<Value> {
    on_worker(&webview, devices.inner(), Some(share)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        user: Mutex<Option<String>>,
        calls: Mutex<Vec<String>>,
        offline: Mutex<bool>,
    }

    impl Account for Fake {
        fn user_id(&self) -> Option<String> {
            self.user.lock().unwrap().clone()
        }
        fn rpc(&self, name: &str, body: &str) -> Result<Vec<u8>, &'static str> {
            self.calls.lock().unwrap().push(format!("{name} {body}"));
            if *self.offline.lock().unwrap() {
                return Err("offline");
            }
            Ok(br#"[{"is_current":true,"label":null,"platform":null,"app_version":null,"signed_in_at":null,"last_seen":null,"online":false,"ip":null,"country":null}]"#.to_vec())
        }
    }

    impl Fake {
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }
    }

    fn setup(name: &str) -> (Devices, Arc<Fake>) {
        let dir =
            std::env::temp_dir().join(format!("kohbor-devices-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake = Arc::new(Fake::default());
        *fake.user.lock().unwrap() = Some("a".to_owned());
        (Devices::new(&dir, fake.clone()), fake)
    }

    #[test]
    fn off_by_default_and_tied_to_the_account_that_switched_it_on() {
        let (devices, fake) = setup("default");
        devices.tick();
        assert!(fake.take().is_empty());
        devices.set_sharing(true).unwrap();
        let calls = fake.take();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].starts_with("kohbor_device_seen ") && calls[0].contains("Windows PC"));
        *fake.user.lock().unwrap() = Some("b".to_owned());
        assert!(!devices.sharing());
        devices.tick();
        assert!(fake.take().is_empty());
    }

    #[test]
    fn switching_off_removes_the_row_and_retries_until_answered() {
        let (devices, fake) = setup("forget");
        devices.set_sharing(true).unwrap();
        fake.take();
        *fake.offline.lock().unwrap() = true;
        devices.set_sharing(false).unwrap();
        assert_eq!(fake.take(), ["kohbor_device_forget {}"]);
        *fake.offline.lock().unwrap() = false;
        devices.tick();
        devices.tick();
        assert_eq!(fake.take(), ["kohbor_device_forget {}"]);
    }

    #[test]
    fn an_unreadable_list_is_unknown_and_signed_out_cannot_switch() {
        let (devices, fake) = setup("view");
        assert_eq!(devices.view()["devices"][0]["isCurrent"], true);
        *fake.offline.lock().unwrap() = true;
        assert!(devices.view()["devices"].is_null());
        *fake.user.lock().unwrap() = None;
        assert_eq!(devices.set_sharing(true), Err("DEVICES_SIGNED_OUT"));
    }
}
