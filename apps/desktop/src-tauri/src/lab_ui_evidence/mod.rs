//! Service core for LAB-003 UI evidence sets.
//!
//! W6a owns the dependency-injected capture worker. W6b supplies the Tauri host and control-window
//! adapters.
// W6b wires this module into the Lab host; remove then
#![allow(dead_code)]

pub(crate) mod budget;
pub(crate) mod config;
pub(crate) mod host;
pub(crate) mod ids;
pub(crate) mod index;
pub(crate) mod ledger;
pub(crate) mod model;
pub(crate) mod observer;
pub(crate) mod report;
pub(crate) mod screen_copy;
pub(crate) mod service;
pub(crate) mod topology;
pub(crate) mod view_capture;
pub(crate) mod viewer;
pub(crate) mod watchers;
#[cfg(windows)]
pub(crate) mod webview_preview;
#[cfg(windows)]
pub(crate) mod windows_topology;

#[cfg(test)]
mod tests;
