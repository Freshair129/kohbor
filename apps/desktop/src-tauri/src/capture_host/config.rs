use super::{
    display_interval, effective_rect, lock, validate_crop_offsets, CAPTURE_CONFIG_FILE,
    CAPTURE_CONFIG_INVALID, DEFAULT_DISPLAY_FPS, DEFAULT_PROFILE_SIDE, FRAME_INVALIDATE_GATE,
};
use kohbor_capture::Rect;
use kohbor_capture_native::OutputInfo;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::{fs, path::PathBuf};

const CAPTURE_CONFIG_WRITE_FAILED: &str = "CAPTURE_CONFIG_WRITE_FAILED";

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CropOffsets {
    pub dx: i32,
    pub dy: i32,
    pub dw: i32,
    pub dh: i32,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    None,
    Searching,
    Found,
    NotFound,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<Rect> for ScreenRect {
    fn from(rect: Rect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

impl From<ScreenRect> for Rect {
    fn from(rect: ScreenRect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct CaptureConfig {
    pub schema_version: u32,
    pub crop: CropOffsets,
    pub display_fps: u8,
    pub paused: bool,
    pub profile_rect: Option<ScreenRect>,
    pub effective_rect: Option<ScreenRect>,
    pub proposal: Option<ScreenRect>,
    pub proposal_status: ProposalStatus,
    pub crop_confirmed: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            crop: CropOffsets::default(),
            display_fps: DEFAULT_DISPLAY_FPS,
            paused: false,
            profile_rect: None,
            effective_rect: None,
            proposal: None,
            proposal_status: ProposalStatus::None,
            crop_confirmed: false,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CaptureConfigPatch {
    pub crop: Option<CropOffsets>,
    pub display_fps: Option<u8>,
    pub paused: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PersistedCaptureConfig {
    schema_version: u32,
    #[serde(default)]
    profile: Option<String>,
    crop: CropOffsets,
    display_fps: u8,
    crop_confirmed: bool,
}

#[derive(Debug)]
struct CaptureConfigState {
    config: CaptureConfig,
    output: Option<OutputInfo>,
    proposal_search_pending: bool,
    revision: u64,
    retry_generation: u64,
    invalidation: InvalidationState,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct InvalidationState {
    pub(super) invalidated: bool,
    pub(super) generation: u64,
}

pub(super) struct CaptureConfigStore {
    pub(super) data_dir: PathBuf,
    state: Mutex<CaptureConfigState>,
    writer_gate: Mutex<()>,
    pub(super) command_generation: AtomicU64,
    crop_confirmed: AtomicBool,
}

impl CaptureConfigStore {
    pub(super) fn open(data_dir: PathBuf) -> Self {
        let persisted = fs::read(data_dir.join(CAPTURE_CONFIG_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<PersistedCaptureConfig>(&bytes).ok())
            .filter(|config| {
                config.schema_version == 1 && display_interval(config.display_fps).is_some()
            });
        let config = persisted.map_or_else(CaptureConfig::default, |persisted| {
            let matching_crop = persisted.profile.as_deref() == Some(DEFAULT_PROFILE_NAME)
                && validate_crop_offsets(persisted.crop)
                && persisted.crop.dw.abs_diff(persisted.crop.dh) <= 1
                && [persisted.crop.dw, persisted.crop.dh]
                    .into_iter()
                    .all(|delta| {
                        (64..=400).contains(&(i64::from(DEFAULT_PROFILE_SIDE) + i64::from(delta)))
                    });
            CaptureConfig {
                crop: if matching_crop {
                    persisted.crop
                } else {
                    CropOffsets::default()
                },
                display_fps: persisted.display_fps,
                crop_confirmed: matching_crop && persisted.crop_confirmed,
                ..CaptureConfig::default()
            }
        });
        let crop_confirmed = config.crop_confirmed;
        Self {
            data_dir,
            state: Mutex::new(CaptureConfigState {
                config,
                output: None,
                proposal_search_pending: false,
                revision: 0,
                retry_generation: 0,
                invalidation: InvalidationState::default(),
            }),
            writer_gate: Mutex::new(()),
            command_generation: AtomicU64::new(0),
            crop_confirmed: AtomicBool::new(crop_confirmed),
        }
    }

    /// Read only by the Lab minimap recorder hook; the live crop state is the atomic copy.
    #[cfg(feature = "lab")]
    pub(super) fn crop_confirmed(&self) -> bool {
        self.crop_confirmed.load(Ordering::Acquire)
    }

    pub(super) fn get(&self) -> CaptureConfig {
        lock(&self.state).config.clone()
    }

    pub(super) fn snapshot(&self) -> (CaptureConfig, u64, u64, InvalidationState) {
        let state = lock(&self.state);
        (
            state.config.clone(),
            state.revision,
            state.retry_generation,
            state.invalidation,
        )
    }

    pub(super) fn invalidation_state(&self) -> InvalidationState {
        lock(&self.state).invalidation
    }

    pub(super) fn invalidate_user(&self) {
        let mut state = lock(&self.state);
        let _gate = lock(&FRAME_INVALIDATE_GATE);
        state.invalidation.invalidated = true;
        self.advance_command_generation(&mut state);
    }

    // Called while both state and the frame gate are held. The release store is the
    // command's frame-fencing point; readers can compare it without taking state.
    fn advance_command_generation(&self, state: &mut CaptureConfigState) {
        state.invalidation.generation = state.invalidation.generation.saturating_add(1);
        self.command_generation
            .store(state.invalidation.generation, Ordering::Release);
    }

    fn begin_retry(&self, state: &mut CaptureConfigState) {
        let _gate = lock(&FRAME_INVALIDATE_GATE);
        state.retry_generation = state.retry_generation.saturating_add(1);
        state.invalidation.invalidated = false;
        self.advance_command_generation(state);
    }

    pub(super) fn retry(&self) -> CaptureConfig {
        let mut state = lock(&self.state);
        self.begin_retry(&mut state);
        state.config.clone()
    }

    pub(super) fn set(&self, patch: CaptureConfigPatch) -> Result<CaptureConfig, String> {
        let layout_action = patch.crop.is_some();
        self.persist_update(
            |state| {
                let mut next = state.config.clone();
                if let Some(crop) = patch.crop {
                    next.crop = crop;
                    if crop != state.config.crop {
                        next.crop_confirmed = false;
                        next.proposal = None;
                        next.proposal_status = ProposalStatus::None;
                    }
                }
                if let Some(display_fps) = patch.display_fps {
                    next.display_fps = display_fps;
                }
                if let Some(paused) = patch.paused {
                    next.paused = paused;
                }
                if !validate_crop_offsets(next.crop) || display_interval(next.display_fps).is_none()
                {
                    return Err(CAPTURE_CONFIG_INVALID.to_owned());
                }
                if let (Some(profile), Some(output)) = (next.profile_rect, state.output) {
                    next.effective_rect = Some(
                        effective_rect(profile.into(), next.crop, output)
                            .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?
                            .into(),
                    );
                } else {
                    // The only supported profile is square (280 px, p1080-default-v3), even before its
                    // output is observed; keep the resulting side inside the contract bounds.
                    let side = |delta: i32| i64::from(DEFAULT_PROFILE_SIDE) + i64::from(delta);
                    if next.crop.dw.abs_diff(next.crop.dh) > 1
                        || !(64..=400).contains(&side(next.crop.dw))
                        || !(64..=400).contains(&side(next.crop.dh))
                    {
                        return Err(CAPTURE_CONFIG_INVALID.to_owned());
                    }
                }
                if next == state.config {
                    // Nothing changed: do not write (an ignored corrupt file stays untouched).
                    if layout_action {
                        self.begin_retry(state);
                    }
                    return Ok(None);
                }
                Ok(Some(next))
            },
            |next| self.persist(next),
            |state, next| {
                if next.crop != state.config.crop {
                    state.config.crop = next.crop;
                    state.config.crop_confirmed = false;
                    state.config.proposal = None;
                    state.config.proposal_status = ProposalStatus::None;
                    state.proposal_search_pending = false;
                    CaptureConfigStore::refresh_effective_rect(state);
                }
                if patch.display_fps.is_some() {
                    state.config.display_fps = next.display_fps;
                }
                if patch.paused.is_some() {
                    state.config.paused = next.paused;
                }
                self.crop_confirmed
                    .store(state.config.crop_confirmed, Ordering::Release);
                state.revision = state.revision.saturating_add(1);
                if layout_action {
                    self.begin_retry(state);
                }
            },
        )
    }

    pub(super) fn reset_crop(&self) -> Result<CaptureConfig, String> {
        self.persist_update(
            |state| {
                let mut next = state.config.clone();
                next.crop = CropOffsets::default();
                next.crop_confirmed = false;
                next.proposal = None;
                next.proposal_status = ProposalStatus::None;
                if let (Some(profile), Some(output)) = (next.profile_rect, state.output) {
                    next.effective_rect = Some(
                        effective_rect(profile.into(), next.crop, output)
                            .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?
                            .into(),
                    );
                }
                Ok(Some(next))
            },
            |next| self.persist(next),
            |state, next| {
                state.config.crop = next.crop;
                state.config.crop_confirmed = false;
                state.config.proposal = None;
                state.config.proposal_status = ProposalStatus::None;
                Self::refresh_effective_rect(state);
                self.crop_confirmed.store(false, Ordering::Release);
                state.proposal_search_pending = false;
                state.revision = state.revision.saturating_add(1);
                self.begin_retry(state);
            },
        )
    }

    pub(super) fn confirm_crop(&self) -> Result<CaptureConfig, String> {
        self.persist_update(
            |state| {
                let mut next = state.config.clone();
                next.crop_confirmed = true;
                Ok(Some(next))
            },
            |next| self.persist(next),
            |state, _next| {
                state.config.crop_confirmed = true;
                self.crop_confirmed.store(true, Ordering::Release);
                state.revision = state.revision.saturating_add(1);
                self.begin_retry(state);
            },
        )
    }

    pub(super) fn set_profile(&self, profile: Rect, output: OutputInfo) -> (CaptureConfig, bool) {
        let mut state = lock(&self.state);
        let effective = effective_rect(profile, state.config.crop, output);
        let changed = state.config.profile_rect != Some(profile.into())
            || state.config.effective_rect != effective.map(Into::into);
        state.config.profile_rect = Some(profile.into());
        state.config.effective_rect = effective.map(Into::into);
        state.output = Some(output);
        (state.config.clone(), changed)
    }

    pub(super) fn clear_profile(&self) {
        let mut state = lock(&self.state);
        state.config.profile_rect = None;
        state.config.effective_rect = None;
        state.output = None;
    }

    pub(super) fn request_proposal(&self) -> CaptureConfig {
        let mut state = lock(&self.state);
        state.config.proposal = None;
        state.config.proposal_status = ProposalStatus::Searching;
        state.proposal_search_pending = true;
        state.revision = state.revision.saturating_add(1);
        state.config.clone()
    }

    pub(super) fn take_proposal_request(&self) -> bool {
        let mut state = lock(&self.state);
        std::mem::take(&mut state.proposal_search_pending)
    }

    pub(super) fn set_proposal(&self, proposal: Option<Rect>, status: ProposalStatus) {
        let mut state = lock(&self.state);
        state.config.proposal = proposal.map(Into::into);
        state.config.proposal_status = status;
        state.proposal_search_pending = false;
        state.revision = state.revision.saturating_add(1);
    }

    pub(super) fn accept_proposal(&self) -> Result<CaptureConfig, String> {
        let accepted_proposal = std::cell::Cell::new(None);
        self.persist_update(
            |state| {
                let proposal = state
                    .config
                    .proposal
                    .filter(|_| state.config.proposal_status == ProposalStatus::Found)
                    .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?;
                let profile = state
                    .config
                    .profile_rect
                    .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?;
                let output = state
                    .output
                    .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?;
                accepted_proposal.set(Some(proposal));
                let crop = CropOffsets {
                    dx: proposal
                        .x
                        .checked_sub(profile.x)
                        .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
                    dy: proposal
                        .y
                        .checked_sub(profile.y)
                        .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
                    dw: i32::try_from(proposal.width)
                        .ok()
                        .and_then(|width| width.checked_sub(i32::try_from(profile.width).ok()?))
                        .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
                    dh: i32::try_from(proposal.height)
                        .ok()
                        .and_then(|height| height.checked_sub(i32::try_from(profile.height).ok()?))
                        .ok_or_else(|| CAPTURE_CONFIG_INVALID.to_owned())?,
                };
                if !validate_crop_offsets(crop)
                    || effective_rect(profile.into(), crop, output).is_none()
                {
                    return Err(CAPTURE_CONFIG_INVALID.to_owned());
                }
                let mut next = state.config.clone();
                next.crop = crop;
                next.crop_confirmed = true;
                next.effective_rect = effective_rect(profile.into(), crop, output).map(Into::into);
                next.proposal = None;
                next.proposal_status = ProposalStatus::None;
                Ok(Some(next))
            },
            |next| self.persist(next),
            |state, next| {
                state.config.crop = next.crop;
                state.config.crop_confirmed = true;
                if accepted_proposal.get().is_some_and(|proposal| {
                    state.config.proposal == Some(proposal)
                        && state.config.proposal_status == ProposalStatus::Found
                }) {
                    state.config.proposal = None;
                    state.config.proposal_status = ProposalStatus::None;
                    state.proposal_search_pending = false;
                }
                Self::refresh_effective_rect(state);
                self.crop_confirmed.store(true, Ordering::Release);
                state.revision = state.revision.saturating_add(1);
                self.begin_retry(state);
            },
        )
    }

    fn persist_update(
        &self,
        prepare: impl FnOnce(&mut CaptureConfigState) -> Result<Option<CaptureConfig>, String>,
        persist: impl FnOnce(&CaptureConfig) -> Result<(), String>,
        commit: impl FnOnce(&mut CaptureConfigState, &CaptureConfig),
    ) -> Result<CaptureConfig, String> {
        let _writer = lock(&self.writer_gate);
        let next = {
            let mut state = lock(&self.state);
            match prepare(&mut state)? {
                Some(next) => next,
                None => return Ok(state.config.clone()),
            }
        };
        persist(&next)?;
        let mut state = lock(&self.state);
        commit(&mut state, &next);
        Ok(state.config.clone())
    }

    fn refresh_effective_rect(state: &mut CaptureConfigState) {
        if let (Some(profile), Some(output)) = (state.config.profile_rect, state.output) {
            state.config.effective_rect =
                effective_rect(profile.into(), state.config.crop, output).map(Into::into);
        }
    }

    fn persist(&self, config: &CaptureConfig) -> Result<(), String> {
        let persisted = PersistedCaptureConfig {
            schema_version: 1,
            profile: Some(DEFAULT_PROFILE_NAME.to_owned()),
            crop: config.crop,
            display_fps: config.display_fps,
            crop_confirmed: config.crop_confirmed,
        };
        let bytes = serde_json::to_vec_pretty(&persisted)
            .map_err(|_| CAPTURE_CONFIG_WRITE_FAILED.to_owned())?;
        fs::create_dir_all(&self.data_dir).map_err(|_| CAPTURE_CONFIG_WRITE_FAILED.to_owned())?;
        crate::atomic::write(&self.data_dir.join(CAPTURE_CONFIG_FILE), &bytes)
            .map_err(|_| CAPTURE_CONFIG_WRITE_FAILED.to_owned())
    }
}

const DEFAULT_PROFILE_NAME: &str = "p1080-default-v3";

#[cfg(test)]
mod tests {
    use super::*;

    fn test_store() -> CaptureConfigStore {
        let config = CaptureConfig {
            crop_confirmed: true,
            ..CaptureConfig::default()
        };
        CaptureConfigStore {
            data_dir: PathBuf::new(),
            state: Mutex::new(CaptureConfigState {
                config,
                output: None,
                proposal_search_pending: false,
                revision: 0,
                retry_generation: 0,
                invalidation: InvalidationState::default(),
            }),
            writer_gate: Mutex::new(()),
            command_generation: AtomicU64::new(0),
            crop_confirmed: AtomicBool::new(true),
        }
    }

    #[test]
    fn capture_state_updates_during_persist_survive_command_commit() {
        let store = test_store();
        let result = store
            .persist_update(
                |state| {
                    let mut next = state.config.clone();
                    next.paused = true;
                    Ok(Some(next))
                },
                |_| {
                    let mut state = store
                        .state
                        .try_lock()
                        .map_err(|_| "CAPTURE_STATE_HELD_DURING_PERSIST".to_owned())?;
                    state.config.profile_rect = Some(ScreenRect {
                        x: 20,
                        y: 30,
                        width: 280,
                        height: 280,
                    });
                    state.config.proposal = Some(ScreenRect {
                        x: 24,
                        y: 34,
                        width: 280,
                        height: 280,
                    });
                    state.config.proposal_status = ProposalStatus::Found;
                    state.revision = state.revision.saturating_add(1);
                    Ok(())
                },
                |state, next| {
                    state.config.paused = next.paused;
                    state.revision = state.revision.saturating_add(1);
                },
            )
            .expect("config write should succeed");

        assert!(result.paused);
        let state = lock(&store.state);
        assert_eq!(state.config.profile_rect.map(|rect| rect.x), Some(20));
        assert_eq!(state.config.proposal.map(|rect| rect.x), Some(24));
        assert_eq!(state.config.proposal_status, ProposalStatus::Found);
        assert_eq!(state.revision, 2);
    }

    #[test]
    fn crop_commit_recomputes_effective_rect_from_latest_profile() {
        let store = test_store();
        let result = store
            .persist_update(
                |state| {
                    let mut next = state.config.clone();
                    next.crop.dx = 8;
                    next.crop_confirmed = false;
                    next.proposal = None;
                    next.proposal_status = ProposalStatus::None;
                    Ok(Some(next))
                },
                |_| {
                    let mut state = store
                        .state
                        .try_lock()
                        .map_err(|_| "CAPTURE_STATE_HELD_DURING_PERSIST".to_owned())?;
                    state.config.profile_rect = Some(ScreenRect {
                        x: 20,
                        y: 30,
                        width: 280,
                        height: 280,
                    });
                    state.output = Some(OutputInfo {
                        output_id: 1,
                        width: 1920,
                        height: 1080,
                        dpi: 96,
                    });
                    state.revision = state.revision.saturating_add(1);
                    Ok(())
                },
                |state, next| {
                    state.config.crop = next.crop;
                    state.config.crop_confirmed = false;
                    CaptureConfigStore::refresh_effective_rect(state);
                    state.revision = state.revision.saturating_add(1);
                },
            )
            .expect("config write should succeed");

        assert_eq!(result.effective_rect.map(|rect| rect.x), Some(28));
        assert_eq!(result.effective_rect.map(|rect| rect.y), Some(30));
    }

    #[test]
    fn failed_persist_does_not_commit_config_or_fences() {
        let store = test_store();
        let before = store.snapshot();
        let result = store.persist_update(
            |state| {
                let mut next = state.config.clone();
                next.crop = CropOffsets {
                    dx: 8,
                    dy: 0,
                    dw: 0,
                    dh: 0,
                };
                next.crop_confirmed = false;
                Ok(Some(next))
            },
            |_| Err("test write failure".to_owned()),
            |_, _| panic!("failed writes must not commit"),
        );

        assert!(result.is_err());
        assert_eq!(store.get(), before.0);
        let after = store.snapshot();
        assert_eq!((after.1, after.2, after.3), (before.1, before.2, before.3));
        assert!(store.crop_confirmed.load(Ordering::Acquire));
        assert_eq!(store.command_generation.load(Ordering::Acquire), 0);
    }
}
