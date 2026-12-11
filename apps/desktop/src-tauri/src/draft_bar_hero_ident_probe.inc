// Local-only feasibility probe (ignored test, included by the draft_bar test module).
// Pre-registered rule, fixed before any result was seen: accept only when best >= 0.82
// (MIN_MATCH_CONFIDENCE) AND margin to second best >= 0.08 (MIN_MATCH_MARGIN), using
// `tile_similarity` and the shift search of draft_bar.rs. Boxes are fixed below.
// Env: KOHBOR_PROBE_FRAME = raw 1920x1080 BGRA file. Output: stderr lines starting "PROBE".

const PROBE_TRUTH: [&str; 10] = [
    "silencer",
    "weaver",
    "bane",
    "dragon_knight",
    "sand_king",
    "luna",
    "vengefulspirit",
    "ogre_magi",
    "bounty_hunter",
    "abaddon",
];

fn probe_refs(vpk: &Vpk, path_index: usize, percent: usize) -> Vec<(String, Vec<u8>)> {
    let roster = vpk.read(&vpk.find(ROSTER_PATH).unwrap()).unwrap();
    let mut refs = Vec::new();
    for hero_id in parse_hero_ids(&roster) {
        let Some(entry) = hero_portrait_path(&hero_id)
            .get(path_index)
            .and_then(|p| vpk.find(p))
        else {
            continue;
        };
        let Ok(bytes) = vpk.read(&entry) else { continue };
        let Some(image) = decode_reference(&bytes) else { continue };
        let width = image.width as usize;
        let rows = (image.height as usize * percent / 100).max(1);
        let features = box_features(width, rows, |x, y| {
            let s = (y * width + x) * 4;
            luminance(image.rgba[s], image.rgba[s + 1], image.rgba[s + 2])
        })
        .unwrap();
        refs.push((hero_id.trim_start_matches("npc_dota_hero_").to_owned(), features));
    }
    refs
}

fn probe_live_features(frame: &BgraFrame<'_>, rect: Rect, percent: usize) -> Vec<u8> {
    let (left, top, stride) = (rect.x as usize, rect.y as usize, frame.stride as usize);
    let rows = (rect.height as usize * percent / 100).max(1);
    box_features(rect.width as usize, rows, |x, y| {
        let s = (top + y) * stride + (left + x) * 4;
        luminance(frame.pixels[s + 2], frame.pixels[s + 1], frame.pixels[s])
    })
    .unwrap()
}

/// (best hero, best, second hero, second, contrast, accepted)
type ProbeRead = (String, f32, String, f32, f32, bool);

fn probe_score(refs: &[(String, Vec<u8>)], features: &[u8]) -> ProbeRead {
    let contrast = grayscale_contrast(features);
    let mut scored: Vec<(f32, &str)> = refs
        .iter()
        .filter_map(|(id, f)| tile_similarity(f, features).map(|s| (s, id.as_str())))
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let (best, bh) = scored[0];
    let (second, sh) = scored[1];
    let accepted = contrast >= MIN_SLOT_CONTRAST
        && best >= MIN_MATCH_CONFIDENCE
        && best - second >= MIN_MATCH_MARGIN;
    (bh.to_owned(), best, sh.to_owned(), second, contrast, accepted)
}

/// Production behaviour: nominal box, then the +-SHIFT_SEARCH_PX search keeping the best
/// (accepted, confidence).
fn probe_read(
    refs: &[(String, Vec<u8>)],
    frame: &BgraFrame<'_>,
    rect: Rect,
    percent: usize,
    shift: bool,
) -> ProbeRead {
    let nominal = probe_score(refs, &probe_live_features(frame, rect, percent));
    if !shift || nominal.4 < MIN_SLOT_CONTRAST {
        return nominal;
    }
    let mut best: Option<ProbeRead> = None;
    for (dx, dy) in shift_offsets() {
        let r = Rect {
            x: rect.x + dx,
            y: rect.y + dy,
            ..rect
        };
        if !frame.contains(r) {
            continue;
        }
        let read = probe_score(refs, &probe_live_features(frame, r, percent));
        if best
            .as_ref()
            .is_none_or(|b| (read.5, read.1) > (b.5, b.1))
        {
            best = Some(read);
        }
    }
    best.unwrap_or(nominal)
}

fn probe_boxes(method: &str) -> Vec<Rect> {
    let mut boxes = Vec::new();
    if method == "topbar" {
        // TOPBAR-SPEC section 4: pitch 62, width 59, y 4..39.
        for x0 in [545, 1069] {
            for k in 0..5 {
                boxes.push(Rect { x: x0 + 62 * k, y: 4, width: 59, height: 35 });
            }
        }
    } else {
        // Measured on this frame: inner portrait x 85..170, border rows at 94 + 70k (own
        // team) and 476 + 70k (Dire); inner height 52. Row 0 is partly under a tooltip.
        for top in [94, 164, 234, 304, 374, 476, 546, 616, 686, 756] {
            boxes.push(Rect { x: 85, y: top + 1, width: 86, height: 52 });
        }
    }
    boxes
}

#[test]
#[ignore]
fn hero_ident_probe() {
    let Ok(path) = std::env::var("KOHBOR_PROBE_FRAME") else {
        return;
    };
    let pixels = std::fs::read(path).unwrap();
    let frame = BgraFrame {
        pixels: &pixels,
        width: 1920,
        height: 1080,
        stride: 1920 * 4,
    };
    let game = crate::intake::locate_game().expect("game located");
    let vpk = kohbor_game_assets::Vpk::open(game.join("game/dota/pak01_dir.vpk")).expect("vpk");
    // (label, reference path index 0 landscape / 1 selection / 2 icons, percent, primary)
    let variants = [
        ("landscape-top58", 0, 58, true),
        ("landscape-full", 0, 100, false),
        ("selection-top58", 1, 58, false),
        ("selection-full", 1, 100, false),
    ];
    for (label, index, percent, primary) in variants {
        let refs = probe_refs(&vpk, index, percent);
        eprintln!("PROBE variant={label} primary={primary} refs={}", refs.len());
        if primary {
            // Sanity: the probe scorer must equal the production matcher on the same refs.
            let mut matcher = DraftBarMatcher::empty();
            for (id, features) in &refs {
                matcher.references.push(ReferenceTemplate {
                    hero_id: format!("npc_dota_hero_{id}").into_bytes(),
                    features: features.clone(),
                });
            }
            for rect in probe_boxes("topbar") {
                let prod = matcher.classify_with_shift_search(&frame, rect).unwrap();
                let mine = probe_read(&refs, &frame, rect, percent, true);
                assert!(
                    (prod.confidence - mine.1).abs() < 1e-4 || prod.hero_id.is_none(),
                    "scorer mismatch"
                );
            }
        }
        for method in ["topbar", "scoreboard"] {
            for shift in [true, false] {
                for (slot, rect) in probe_boxes(method).into_iter().enumerate() {
                    let (hero, best, second_hero, second, contrast, accepted) =
                        probe_read(&refs, &frame, rect, percent, shift);
                    let verdict = if !accepted {
                        "abstain"
                    } else if hero == PROBE_TRUTH[slot] {
                        "correct"
                    } else {
                        "INCORRECT"
                    };
                    eprintln!(
                        "PROBE {label} {method} shift={shift} slot={slot} truth={} best={hero} {best:.3} second={second_hero} {second:.3} margin={:.3} contrast={contrast:.1} {verdict}",
                        PROBE_TRUTH[slot],
                        best - second,
                    );
                }
            }
        }
    }
}
