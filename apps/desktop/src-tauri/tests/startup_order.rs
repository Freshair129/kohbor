//! Startup order guard for `setup` in `lib.rs`.
//!
//! Building a webview window pumps the Win32 message loop, so a window that already exists can
//! deliver its commands before `setup` returns. A command (or a startup hook) that reads `AppState`
//! before it is managed panics, and inside a WebView2 callback that panic aborts the process.
//! Every window that `setup` builds must therefore come after `app.manage(AppState`.

const LIB: &str = include_str!("../src/lib.rs");

#[test]
fn setup_builds_no_window_before_app_state_is_managed() {
    let setup = &LIB[LIB.find(".setup(|app| {").expect("setup closure in lib.rs")..];
    let managed = setup
        .find("app.manage(AppState {")
        .expect("setup manages AppState");
    let before = &setup[..managed];

    // Every window builder in this crate is `…_window(app)`; `get_webview_window(..)` takes a label.
    let early: Vec<&str> = before
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//"))
        .filter(|line| line.contains("_window(app)") || line.contains("WebviewWindowBuilder"))
        .collect();

    assert!(
        early.is_empty(),
        "these build a window before AppState is managed: {early:#?}"
    );
    assert!(
        setup[managed..].contains("_window(app)"),
        "setup no longer builds its windows with a `_window(app)` call; update this guard"
    );
}
