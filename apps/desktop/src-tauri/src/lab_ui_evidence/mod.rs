//! Pure data and policy core for LAB-003 UI evidence sets.
//!
//! W2 intentionally provides no capture, host, renderer, timer, thread, or Tauri adapter. W6
//! wires the core into the Lab host.
// W6 wires this module; remove then
#![allow(dead_code)]

pub(crate) mod budget;
pub(crate) mod ids;
pub(crate) mod index;
pub(crate) mod ledger;
pub(crate) mod model;
pub(crate) mod screen_copy;
pub(crate) mod topology;
pub(crate) mod view_capture;
pub(crate) mod viewer;
#[cfg(windows)]
pub(crate) mod webview_preview;

#[cfg(test)]
mod tests;
