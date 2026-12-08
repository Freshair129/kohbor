//! Keeps Kohbor's own overlay pixels out of desktop capture, including its minimap capture.

pub(crate) fn apply(window: &tauri::WebviewWindow<tauri::Wry>) -> Result<(), String> {
    if !should_exclude(window.label()) {
        return Err(format!("window '{}' is not an overlay", window.label()));
    }

    #[cfg(windows)]
    window
        .set_content_protected(true)
        .map_err(|error| format!("could not exclude overlay from capture: {error}"))?;

    Ok(())
}

fn should_exclude(label: &str) -> bool {
    matches!(label, "overlay" | "hud" | "orb" | "draft")
}

#[cfg(test)]
mod tests {
    use super::should_exclude;

    #[test]
    fn excludes_every_overlay_window_but_not_the_control_window() {
        for label in ["overlay", "hud", "orb", "draft"] {
            assert!(
                should_exclude(label),
                "{label} must be excluded from capture"
            );
        }
        assert!(!should_exclude("control"));
    }
}
