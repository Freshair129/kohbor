//! The ticket exactly as it will be sent. The review screen shows this item, and this item is sent.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::diagnostics::Diagnostics;
use super::report;

/// CONSENT-P-SUPPORT.md. A queued ticket agreed under another version is never sent.
pub(crate) const CONSENT_VERSION: u32 = 1;
pub(crate) const MAX_IMAGES: usize = 3;
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_CREATE_BYTES: usize = 32 * 1024;
const MAX_ATTACH_BYTES: usize = 2_900_000;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Image {
    pub mime: String,
    pub data_base64: String,
}

impl Image {
    /// The decoded size, when the bytes are what `mime` says and within the limit.
    fn size(&self) -> Option<usize> {
        let magic: &[u8] = match self.mime.as_str() {
            "image/png" => b"\x89PNG\r\n\x1a\n",
            "image/jpeg" => b"\xff\xd8\xff",
            _ => return None,
        };
        let bytes = STANDARD.decode(&self.data_base64).ok()?;
        (bytes.len() <= MAX_IMAGE_BYTES && bytes.starts_with(magic)).then_some(bytes.len())
    }
}

/// One ticket waiting on this PC, tagged with the account that agreed to send it.
#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Item {
    pub account: String,
    pub report_ref: String,
    pub consent_version: u32,
    /// The `create` request, byte for byte.
    pub request: String,
    /// The same report as text, for "Copy instead". Images are not part of it.
    pub text: String,
    pub images: Vec<Image>,
    pub created_at: u64,
    /// Set once the server has the ticket; only the images are left then.
    pub ticket_no: Option<String>,
    pub images_sent: usize,
    pub tries: u32,
    pub not_before: u64,
    /// A request for this ticket was started, so the server may have it even without a ticket number.
    #[serde(default)]
    pub attempted: bool,
    /// A refusal that trying again alone will not change.
    pub hold: Option<String>,
}

impl Item {
    /// The `ticket` object of the request.
    pub(crate) fn ticket(&self) -> Map<String, Value> {
        self.part("ticket")
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default()
    }

    fn part(&self, name: &str) -> Option<Value> {
        serde_json::from_str::<Value>(&self.request)
            .ok()?
            .get(name)
            .cloned()
    }

    /// What the review screen lists. Read back from the request, not from the form.
    pub(crate) fn review(&self) -> Value {
        let images: Vec<Value> = self
            .images
            .iter()
            .map(|image| json!({ "mime": image.mime, "bytes": image.size() }))
            .collect();
        json!({
            "report_ref": self.report_ref,
            "ticket": self.ticket(),
            "diagnostics": self.part("diagnostics"),
            "images": images,
            "text": self.text,
        })
    }

    pub(crate) fn attach_request(&self, ticket_no: &str, index: usize) -> Option<String> {
        let image = self.images.get(index)?;
        Some(
            json!({
                "action": "attach",
                "ticket_no": ticket_no,
                "position": index + 1,
                "mime": image.mime,
                "data_base64": image.data_base64,
            })
            .to_string(),
        )
    }
}

/// `diagnostics` is called only when the user ticked the box.
pub(crate) fn prepare(
    draft: &report::Draft,
    images: Vec<Image>,
    app_version: &str,
    account: String,
    now: u64,
    diagnostics: impl FnOnce() -> Diagnostics,
) -> Result<Item, &'static str> {
    if images.len() > MAX_IMAGES {
        return Err("images");
    }
    if images.iter().any(|image| image.size().is_none()) {
        return Err("image");
    }
    let checked = report::check(draft).ok_or("form")?;
    let diagnostics = draft.include_diagnostics.then(diagnostics);
    let text = report::text(draft, &checked, app_version, diagnostics.as_ref());
    let mut request = json!({
        "action": "create",
        "ticket": {
            "report_ref": checked.report_ref,
            "type": draft.kind,
            "area": draft.area,
            "title": checked.title,
            "body": checked.body,
            "app_version": app_version,
            "locale": draft.locale,
            "consent_version": CONSENT_VERSION,
        },
    });
    if let Some(diagnostics) = &diagnostics {
        request["diagnostics"] = diagnostics.to_json();
    }
    let item = Item {
        account,
        report_ref: checked.report_ref,
        consent_version: CONSENT_VERSION,
        request: request.to_string(),
        text,
        images,
        created_at: now,
        ticket_no: None,
        images_sent: 0,
        tries: 0,
        not_before: 0,
        attempted: false,
        hold: None,
    };
    let too_large = item.request.len() > MAX_CREATE_BYTES
        || (0..item.images.len()).any(|index| {
            item.attach_request("KBT-0000000000", index)
                .is_none_or(|request| request.len() > MAX_ATTACH_BYTES)
        });
    if too_large {
        return Err("size");
    }
    Ok(item)
}
