//! Capture and validate the rendered control-window view for LAB-003.
//!
//! The core has no Tauri dependency and never writes a file. The Windows adapter supplies the
//! original WebView2 PNG; this module bounds, validates, decodes, checks, and hashes it.

use super::model::UnavailableReason;
use super::screen_copy::{self, FrameFailure, RawFrame, MAX_FRAME_BYTES, MAX_SIDE};
use flate2::read::ZlibDecoder;
use flate2::Crc;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub(crate) const VIEW_TIMEOUT_MS: u64 = 1_500;
pub(crate) const MAX_VIEW_PNG_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const EVIDENCE_WORKER_THREAD_NAME: &str = "kohbor-lab-ui-evidence";
pub(crate) const MAX_ABANDONED: u32 = 2;

pub(crate) fn is_evidence_worker_thread(name: Option<&str>) -> bool {
    name == Some(EVIDENCE_WORKER_THREAD_NAME)
}

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// A completed preview request. `finished_mono_ms` uses this module's process-wide monotonic
/// origin; callers that stamp the surrounding set should use [`monotonic_ms`] too.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ViewOutcome {
    pub(crate) result: Result<Vec<u8>, ViewError>,
    pub(crate) main_thread_us: Option<u64>,
    pub(crate) finished_mono_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ViewError {
    StartFailed(String),
    Timeout,
    Unsupported(String),
}

/// Implemented by a platform adapter for the one permitted target: the `control` WebView.
///
/// W6 must call the Windows implementation from a thread named
/// [`EVIDENCE_WORKER_THREAD_NAME`]; it waits for the UI-thread completion and refuses other
/// callers to avoid blocking the UI thread.
pub(crate) trait ViewSource {
    fn capture_png(&self, timeout_ms: u64) -> ViewOutcome;
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewImage {
    /// The original WebView2 PNG bytes, not a re-encoded copy.
    pub(crate) png: Vec<u8>,
    pub(crate) byte_size: u64,
    pub(crate) sha256: String,
    pub(crate) pixel_width: u32,
    pub(crate) pixel_height: u32,
    pub(crate) pixel_check: super::model::PixelCheck,
    pub(crate) captured_mono_ms: u64,
    pub(crate) main_thread_us: Option<u64>,
}

/// Monotonic milliseconds shared by view timestamps and the set's timing record.
pub(crate) fn monotonic_ms() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let elapsed = ORIGIN.get_or_init(Instant::now).elapsed().as_millis();
    u64::try_from(elapsed).unwrap_or(u64::MAX)
}

/// Pure process-wide admission and abandoned-request state for the UI-thread adapter.
#[derive(Debug)]
pub(crate) struct CaptureGate {
    busy: AtomicBool,
    abandoned: Arc<AtomicU32>,
}

impl CaptureGate {
    pub(crate) fn new() -> Self {
        Self {
            busy: AtomicBool::new(false),
            abandoned: Arc::new(AtomicU32::new(0)),
        }
    }

    pub(crate) fn try_acquire(&self) -> Option<CapturePermit<'_>> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| CapturePermit { gate: self })
    }

    pub(crate) fn is_stalled(&self) -> bool {
        self.abandoned_count() >= MAX_ABANDONED
    }

    pub(crate) fn may_start_capture(&self) -> bool {
        !self.is_stalled()
    }

    pub(crate) fn abandoned_count(&self) -> u32 {
        self.abandoned.load(Ordering::Acquire)
    }

    pub(crate) fn begin_request(&self) -> Arc<CaptureCompletion> {
        Arc::new(CaptureCompletion {
            abandoned: Arc::clone(&self.abandoned),
            state: Mutex::new(CompletionState::Pending),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CompletionState {
    Pending,
    Abandoned,
    Completed,
}

/// Synchronizes timeout and callback transitions and updates the shared abandoned counter once.
#[derive(Debug)]
pub(crate) struct CaptureCompletion {
    abandoned: Arc<AtomicU32>,
    state: Mutex<CompletionState>,
}

impl CaptureCompletion {
    /// Mark a request abandoned only if its completion handler has not arrived.
    pub(crate) fn mark_timed_out(&self) -> bool {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        };
        if *state != CompletionState::Pending {
            return false;
        }
        *state = CompletionState::Abandoned;
        self.abandoned.fetch_add(1, Ordering::AcqRel);
        true
    }

    /// Mark completion and decrement the abandoned count when this callback is late.
    pub(crate) fn mark_completed(&self) -> bool {
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        };
        match *state {
            CompletionState::Pending => {
                *state = CompletionState::Completed;
                false
            }
            CompletionState::Abandoned => {
                *state = CompletionState::Completed;
                let _ = self
                    .abandoned
                    .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                        count.checked_sub(1)
                    });
                true
            }
            CompletionState::Completed => false,
        }
    }
}

pub(crate) struct CapturePermit<'a> {
    gate: &'a CaptureGate,
}

impl Drop for CapturePermit<'_> {
    fn drop(&mut self) {
        self.gate.busy.store(false, Ordering::Release);
    }
}

/// Validates a preview PNG, decodes only RGB or RGBA, and rejects unusable pixels.
pub(crate) fn finish_view(outcome: ViewOutcome) -> Result<ViewImage, FrameFailure> {
    let png = outcome.result.map_err(|error| match error {
        ViewError::StartFailed(detail) => {
            view_failure(UnavailableReason::ViewCaptureFailed, detail)
        }
        ViewError::Timeout => view_failure(
            UnavailableReason::ViewCaptureTimeout,
            "WebView2 preview timed out before completion",
        ),
        ViewError::Unsupported(detail) => {
            view_failure(UnavailableReason::ViewCaptureUnsupported, detail)
        }
    })?;

    let frame = decode_png(&png)?;
    let pixel_check = screen_copy::pixel_check(&frame)?;
    if pixel_check.all_black {
        return Err(view_failure(
            UnavailableReason::FrameAllBlack,
            "all RGB pixels are black; alpha was ignored",
        ));
    }
    if pixel_check.single_colour {
        return Err(view_failure(
            UnavailableReason::FrameSingleColour,
            "all RGB pixels have the same colour; alpha was ignored",
        ));
    }

    let byte_size = u64::try_from(png.len()).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG byte size cannot be represented",
        )
    })?;
    let sha256 = format!("{:x}", Sha256::digest(&png));
    Ok(ViewImage {
        png,
        byte_size,
        sha256,
        pixel_width: frame.width,
        pixel_height: frame.height,
        pixel_check,
        captured_mono_ms: outcome.finished_mono_ms,
        main_thread_us: outcome.main_thread_us,
    })
}

/// Return true only when every PNG chunk boundary is valid and the IHDR/IDAT CRCs match.
/// Unknown ancillary chunks are skipped; unknown critical chunks are rejected.
fn decode_png(png: &[u8]) -> Result<RawFrame, FrameFailure> {
    if png.len() > MAX_VIEW_PNG_BYTES {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG exceeds the 64 MiB byte limit",
        ));
    }
    if png.get(..PNG_SIGNATURE.len()) != Some(PNG_SIGNATURE.as_slice()) {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG signature is missing or invalid",
        ));
    }

    let mut offset = PNG_SIGNATURE.len();
    let mut saw_ihdr = false;
    let mut saw_idat = false;
    let mut saw_plte = false;
    let mut idat_ended = false;
    let mut saw_iend = false;
    let mut width = 0_u32;
    let mut height = 0_u32;
    let mut colour_type = 0_u8;
    let mut compressed = Vec::new();

    while offset < png.len() {
        let header_end = offset.checked_add(8).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk header overflowed",
            )
        })?;
        let header = png.get(offset..header_end).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk header is truncated",
            )
        })?;
        let length_bytes = header.get(..4).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk length is missing",
            )
        })?;
        let length_array = <[u8; 4]>::try_from(length_bytes).map_err(|_| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk length is invalid",
            )
        })?;
        let chunk_len = usize::try_from(u32::from_be_bytes(length_array)).map_err(|_| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk length is too large",
            )
        })?;
        let kind = header.get(4..8).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk type is missing",
            )
        })?;
        if !kind.iter().all(u8::is_ascii_alphabetic)
            || kind.get(2).is_some_and(u8::is_ascii_lowercase)
        {
            return Err(view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk type is invalid",
            ));
        }

        if !saw_ihdr && kind != b"IHDR" {
            return Err(view_failure(
                UnavailableReason::ViewCaptureFailed,
                "IHDR must be the first PNG chunk",
            ));
        }
        let data_start = header_end;
        let data_end = data_start.checked_add(chunk_len).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk data overflowed",
            )
        })?;
        let chunk_end = data_end.checked_add(4).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk CRC overflowed",
            )
        })?;
        let data = png.get(data_start..data_end).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk data is truncated",
            )
        })?;
        let stored_crc_bytes = png.get(data_end..chunk_end).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG chunk CRC is truncated",
            )
        })?;

        match kind {
            b"IHDR" => {
                if saw_ihdr || chunk_len != 13 {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG IHDR must occur once and contain 13 bytes",
                    ));
                }
                if !chunk_crc_matches(kind, data, stored_crc_bytes) {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG IHDR CRC does not match",
                    ));
                }
                width = png_u32(data.get(..4)).ok_or_else(|| {
                    view_failure(UnavailableReason::ViewCaptureFailed, "PNG width is missing")
                })?;
                height = png_u32(data.get(4..8)).ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG height is missing",
                    )
                })?;
                let bit_depth = data.get(8).copied().ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG bit depth is missing",
                    )
                })?;
                colour_type = data.get(9).copied().ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG colour type is missing",
                    )
                })?;
                let compression_method = data.get(10).map_or(u8::MAX, |value| *value);
                let filter_method = data.get(11).map_or(u8::MAX, |value| *value);
                let interlace = data.get(12).map_or(u8::MAX, |value| *value);
                if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        format!("PNG dimensions {width}x{height} are outside 1..={MAX_SIDE}"),
                    ));
                }
                let decoded_bytes = checked_product(width, height, 4).ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG decoded frame size overflowed",
                    )
                })?;
                if decoded_bytes > MAX_FRAME_BYTES {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG decoded frame exceeds the 512 MiB limit",
                    ));
                }
                if !matches!(bit_depth, 8)
                    || !matches!(colour_type, 2 | 6)
                    || compression_method != 0
                    || filter_method != 0
                    || interlace != 0
                {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        format!(
                            "unsupported PNG format: bit depth {bit_depth}, colour type {colour_type}, compression method {compression_method}, filter method {filter_method}, interlace {interlace}"
                        ),
                    ));
                }
                saw_ihdr = true;
            }
            b"IDAT" => {
                if !saw_ihdr || idat_ended {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG IDAT chunks are missing or not consecutive",
                    ));
                }
                if !chunk_crc_matches(kind, data, stored_crc_bytes) {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG IDAT CRC does not match",
                    ));
                }
                let total = compressed.len().checked_add(data.len()).ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG compressed data size overflowed",
                    )
                })?;
                if total > MAX_VIEW_PNG_BYTES {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG compressed data exceeds the 64 MiB byte limit",
                    ));
                }
                compressed.try_reserve(data.len()).map_err(|_| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG compressed data buffer could not be allocated",
                    )
                })?;
                compressed.extend_from_slice(data);
                saw_idat = true;
            }
            b"PLTE" => {
                if saw_idat
                    || saw_plte
                    || chunk_len == 0
                    || chunk_len > 768
                    || !chunk_len.is_multiple_of(3)
                {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG PLTE has an invalid position or length",
                    ));
                }
                saw_plte = true;
            }
            b"IEND" => {
                if chunk_len != 0 || !saw_idat {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG IEND must be empty and follow IDAT",
                    ));
                }
                if chunk_end != png.len() {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG contains bytes after IEND",
                    ));
                }
                saw_iend = true;
                break;
            }
            _ => {
                if saw_idat {
                    idat_ended = true;
                }
                let critical = kind.first().is_some_and(u8::is_ascii_uppercase);
                if critical {
                    return Err(view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG contains an unknown critical chunk",
                    ));
                }
            }
        }
        offset = chunk_end;
    }

    if !saw_iend {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG IEND chunk is missing",
        ));
    }
    if !saw_ihdr || !saw_idat {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG requires IHDR and IDAT chunks",
        ));
    }
    decode_scanlines(width, height, colour_type, &compressed)
}

fn chunk_crc_matches(kind: &[u8], data: &[u8], stored: &[u8]) -> bool {
    let Some(bytes) = <[u8; 4]>::try_from(stored).ok() else {
        return false;
    };
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    crc.sum() == u32::from_be_bytes(bytes)
}

fn png_u32(bytes: Option<&[u8]>) -> Option<u32> {
    let bytes = bytes?;
    let array = <[u8; 4]>::try_from(bytes).ok()?;
    Some(u32::from_be_bytes(array))
}

fn checked_product(width: u32, height: u32, bytes_per_pixel: u32) -> Option<usize> {
    let bytes = width.checked_mul(height)?.checked_mul(bytes_per_pixel)?;
    usize::try_from(bytes).ok()
}

fn decode_scanlines(
    width: u32,
    height: u32,
    colour_type: u8,
    compressed: &[u8],
) -> Result<RawFrame, FrameFailure> {
    let channels = match colour_type {
        2 => 3_usize,
        6 => 4_usize,
        _ => {
            return Err(view_failure(
                UnavailableReason::ViewCaptureFailed,
                format!("unsupported PNG colour type {colour_type}"),
            ));
        }
    };
    let width_usize = usize::try_from(width).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG width cannot be represented",
        )
    })?;
    let height_usize = usize::try_from(height).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG height cannot be represented",
        )
    })?;
    let row_bytes = width_usize.checked_mul(channels).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG row byte count overflowed",
        )
    })?;
    let encoded_row_bytes = row_bytes.checked_add(1).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG encoded row size overflowed",
        )
    })?;
    let expected_inflated = encoded_row_bytes.checked_mul(height_usize).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG inflated size overflowed",
        )
    })?;
    let stride = width.checked_mul(4).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG decoded stride overflowed",
        )
    })?;
    let frame_bytes = checked_product(width, height, 4).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG frame size overflowed",
        )
    })?;
    if frame_bytes > MAX_FRAME_BYTES {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG decoded frame exceeds the 512 MiB limit",
        ));
    }
    let max_inflated = frame_bytes.checked_add(height_usize).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG bounded inflate size overflowed",
        )
    })?;
    if expected_inflated > max_inflated {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG inflated scanlines exceed the bounded frame size",
        ));
    }

    let mut decoder = ZlibDecoder::new(compressed);
    let mut frame = Vec::new();
    frame.try_reserve_exact(frame_bytes).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG decoded frame buffer could not be allocated",
        )
    })?;
    frame.resize(frame_bytes, 0);

    let mut encoded_row = Vec::new();
    encoded_row
        .try_reserve_exact(encoded_row_bytes)
        .map_err(|_| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG scanline buffer could not be allocated",
            )
        })?;
    encoded_row.resize(encoded_row_bytes, 0);
    let mut previous = Vec::new();
    previous.try_reserve_exact(row_bytes).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG previous-row buffer could not be allocated",
        )
    })?;
    previous.resize(row_bytes, 0);
    let mut current = Vec::new();
    current.try_reserve_exact(row_bytes).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG scanline buffer could not be allocated",
        )
    })?;
    current.resize(row_bytes, 0);

    for row_index in 0..height_usize {
        decoder.read_exact(&mut encoded_row).map_err(|_| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "zlib stream is shorter than the declared image scanlines",
            )
        })?;
        let filter = encoded_row.first().copied().ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG filter byte is missing",
            )
        })?;
        let filtered = encoded_row.get(1..).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG scanline data is missing",
            )
        })?;
        unfilter_row(filter, filtered, &previous, channels, &mut current)?;

        let row_start = row_index
            .checked_mul(width_usize)
            .and_then(|value| value.checked_mul(4))
            .ok_or_else(|| {
                view_failure(
                    UnavailableReason::ViewCaptureFailed,
                    "PNG decoded row offset overflowed",
                )
            })?;
        for pixel_index in 0..width_usize {
            let source_offset = pixel_index.checked_mul(channels).ok_or_else(|| {
                view_failure(
                    UnavailableReason::ViewCaptureFailed,
                    "PNG source pixel offset overflowed",
                )
            })?;
            let target_offset = row_start
                .checked_add(pixel_index.checked_mul(4).ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG target pixel offset overflowed",
                    )
                })?)
                .ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG target pixel offset overflowed",
                    )
                })?;
            let red = current.get(source_offset).copied().ok_or_else(|| {
                view_failure(
                    UnavailableReason::ViewCaptureFailed,
                    "PNG red channel is missing",
                )
            })?;
            let green = source_offset
                .checked_add(1)
                .and_then(|offset| current.get(offset))
                .copied()
                .ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG green channel is missing",
                    )
                })?;
            let blue = source_offset
                .checked_add(2)
                .and_then(|offset| current.get(offset))
                .copied()
                .ok_or_else(|| {
                    view_failure(
                        UnavailableReason::ViewCaptureFailed,
                        "PNG blue channel is missing",
                    )
                })?;
            let alpha = if channels == 4 {
                source_offset
                    .checked_add(3)
                    .and_then(|offset| current.get(offset))
                    .copied()
                    .ok_or_else(|| {
                        view_failure(
                            UnavailableReason::ViewCaptureFailed,
                            "PNG alpha channel is missing",
                        )
                    })?
            } else {
                255
            };
            let target_end = target_offset.checked_add(4).ok_or_else(|| {
                view_failure(
                    UnavailableReason::ViewCaptureFailed,
                    "PNG target pixel end overflowed",
                )
            })?;
            let target = frame.get_mut(target_offset..target_end).ok_or_else(|| {
                view_failure(
                    UnavailableReason::ViewCaptureFailed,
                    "PNG target pixel is outside the frame",
                )
            })?;
            target.copy_from_slice(&[blue, green, red, alpha]);
        }
        std::mem::swap(&mut previous, &mut current);
    }

    let mut extra = [0_u8; 1];
    let extra_bytes = decoder.read(&mut extra).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "zlib stream failed after the declared image scanlines",
        )
    })?;
    if extra_bytes != 0 {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "zlib stream is longer than the declared image scanlines",
        ));
    }
    Ok(RawFrame {
        width,
        height,
        stride,
        bgra: frame,
    })
}

/// Reconstruct one PNG scanline for filter types 0 through 4.
fn unfilter_row(
    filter: u8,
    filtered: &[u8],
    previous: &[u8],
    bytes_per_pixel: usize,
    output: &mut [u8],
) -> Result<(), FrameFailure> {
    if bytes_per_pixel == 0 || filtered.len() != output.len() || previous.len() != output.len() {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "PNG scanline lengths do not match the decoded format",
        ));
    }
    if filter > 4 {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            format!("unsupported PNG filter byte {filter}"),
        ));
    }

    for index in 0..output.len() {
        let raw = filtered.get(index).copied().ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG filtered byte is missing",
            )
        })?;
        let left = if index >= bytes_per_pixel {
            output
                .get(index - bytes_per_pixel)
                .map_or(0, |value| *value)
        } else {
            0
        };
        let above = previous.get(index).map_or(0, |value| *value);
        let upper_left = if index >= bytes_per_pixel {
            previous
                .get(index - bytes_per_pixel)
                .map_or(0, |value| *value)
        } else {
            0
        };
        let predictor = match filter {
            0 => 0,
            1 => left,
            2 => above,
            3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
            4 => paeth_predictor(left, above, upper_left),
            _ => {
                return Err(view_failure(
                    UnavailableReason::ViewCaptureFailed,
                    "unsupported PNG filter byte",
                ));
            }
        };
        let value = raw.wrapping_add(predictor);
        let target = output.get_mut(index).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "PNG output byte is missing",
            )
        })?;
        *target = value;
    }
    Ok(())
}

fn paeth_predictor(left: u8, above: u8, upper_left: u8) -> u8 {
    let left_i = i32::from(left);
    let above_i = i32::from(above);
    let upper_left_i = i32::from(upper_left);
    let prediction = left_i + above_i - upper_left_i;
    let left_distance = (prediction - left_i).abs();
    let above_distance = (prediction - above_i).abs();
    let upper_left_distance = (prediction - upper_left_i).abs();
    if left_distance <= above_distance && left_distance <= upper_left_distance {
        left
    } else if above_distance <= upper_left_distance {
        above
    } else {
        upper_left
    }
}

/// Crop the control window's client rectangle out of one monitor frame.
///
/// This fallback is valid only for a visible, non-minimized control window. It cannot tell when
/// another window covers the control window; in that case the crop correctly shows what covers it.
pub(crate) fn crop_view_from_monitor_frame(
    frame: &RawFrame,
    monitor_rect: &super::model::Rect,
    window_client_rect: &super::model::Rect,
) -> Result<RawFrame, FrameFailure> {
    let monitor_edges = checked_rect_edges(monitor_rect)?;
    let window_edges = checked_rect_edges(window_client_rect)?;
    if frame.width != monitor_rect.width || frame.height != monitor_rect.height {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "monitor frame dimensions do not match its virtual-screen rectangle",
        ));
    }
    validate_raw_frame(frame)?;
    if window_client_rect.width == 0 || window_client_rect.height == 0 {
        return Err(view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "control window client rectangle is empty",
        ));
    }
    if window_client_rect.width > MAX_SIDE || window_client_rect.height > MAX_SIDE {
        return Err(view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "control window client rectangle exceeds the supported dimensions",
        ));
    }
    if window_edges.0 < monitor_edges.0
        || window_edges.1 < monitor_edges.1
        || window_edges.2 > monitor_edges.2
        || window_edges.3 > monitor_edges.3
    {
        return Err(view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "control window client rectangle lies partly outside its monitor",
        ));
    }

    let offset_x = i128::from(window_client_rect.x)
        .checked_sub(i128::from(monitor_rect.x))
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop x offset is invalid",
            )
        })?;
    let offset_y = i128::from(window_client_rect.y)
        .checked_sub(i128::from(monitor_rect.y))
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop y offset is invalid",
            )
        })?;
    let crop_width = usize::try_from(window_client_rect.width).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "crop width cannot be represented",
        )
    })?;
    let crop_height = usize::try_from(window_client_rect.height).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "crop height cannot be represented",
        )
    })?;
    let crop_row_bytes = crop_width.checked_mul(4).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "crop row size overflowed",
        )
    })?;
    let crop_bytes = crop_row_bytes.checked_mul(crop_height).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "crop frame size overflowed",
        )
    })?;
    if crop_bytes > MAX_FRAME_BYTES {
        return Err(view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "control window crop exceeds the 512 MiB frame limit",
        ));
    }

    let source_stride = usize::try_from(frame.stride).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "monitor frame stride is invalid",
        )
    })?;
    let column_offset = offset_x.checked_mul(4).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "crop column offset overflowed",
        )
    })?;
    let mut cropped = Vec::new();
    cropped.try_reserve_exact(crop_bytes).map_err(|_| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "crop buffer could not be allocated",
        )
    })?;
    cropped.resize(crop_bytes, 0);
    for row_index in 0..crop_height {
        let source_row = offset_y.checked_add(row_index).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop row offset overflowed",
            )
        })?;
        let source_start = source_row
            .checked_mul(source_stride)
            .and_then(|value| value.checked_add(column_offset))
            .ok_or_else(|| {
                view_failure(
                    UnavailableReason::ViewCaptureUnsupported,
                    "crop source offset overflowed",
                )
            })?;
        let source_end = source_start.checked_add(crop_row_bytes).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop source row overflowed",
            )
        })?;
        let target_start = row_index.checked_mul(crop_row_bytes).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop target offset overflowed",
            )
        })?;
        let target_end = target_start.checked_add(crop_row_bytes).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop target row overflowed",
            )
        })?;
        let source = frame.bgra.get(source_start..source_end).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "crop source row is outside the monitor frame",
            )
        })?;
        let target = cropped.get_mut(target_start..target_end).ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "crop target row is outside the output frame",
            )
        })?;
        target.copy_from_slice(source);
    }

    Ok(RawFrame {
        width: window_client_rect.width,
        height: window_client_rect.height,
        stride: u32::try_from(crop_row_bytes).map_err(|_| {
            view_failure(
                UnavailableReason::ViewCaptureUnsupported,
                "crop stride cannot be represented",
            )
        })?,
        bgra: cropped,
    })
}

fn validate_raw_frame(frame: &RawFrame) -> Result<(), FrameFailure> {
    if frame.width == 0 || frame.height == 0 || frame.width > MAX_SIDE || frame.height > MAX_SIDE {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "monitor frame dimensions are outside the supported range",
        ));
    }
    let row_bytes = frame.width.checked_mul(4).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureFailed,
            "monitor frame row size overflowed",
        )
    })?;
    if frame.stride < row_bytes {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "monitor frame stride is shorter than a pixel row",
        ));
    }
    let required = usize::try_from(frame.stride)
        .ok()
        .and_then(|stride| {
            usize::try_from(frame.height)
                .ok()
                .and_then(|height| stride.checked_mul(height))
        })
        .ok_or_else(|| {
            view_failure(
                UnavailableReason::ViewCaptureFailed,
                "monitor frame buffer size overflowed",
            )
        })?;
    if required > MAX_FRAME_BYTES
        || frame.bgra.len() < required
        || frame.bgra.len() > MAX_FRAME_BYTES
    {
        return Err(view_failure(
            UnavailableReason::ViewCaptureFailed,
            "monitor frame buffer is inconsistent with its declared layout",
        ));
    }
    Ok(())
}

fn checked_rect_edges(rect: &super::model::Rect) -> Result<(i64, i64, i64, i64), FrameFailure> {
    if rect.width == 0 || rect.height == 0 {
        return Err(view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "rectangle has zero width or height",
        ));
    }
    let width = i64::from(rect.width);
    let height = i64::from(rect.height);
    let right = rect.x.checked_add(width).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "rectangle right edge overflowed",
        )
    })?;
    let bottom = rect.y.checked_add(height).ok_or_else(|| {
        view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "rectangle bottom edge overflowed",
        )
    })?;
    Ok((rect.x, rect.y, right, bottom))
}

fn view_failure(reason: UnavailableReason, detail: impl Into<String>) -> FrameFailure {
    FrameFailure {
        reason,
        detail: detail.into(),
    }
}

/// Check topology facts before selecting M1 crop as the fallback for M2.
///
/// This cannot determine whether another window covers the control window; a covered window's
/// crop shows the covering content.
pub(crate) fn fallback_may_be_used(
    control_window: Option<&super::topology::ControlWindowFact>,
) -> Result<(), FrameFailure> {
    use super::topology::ControlWindowFact;

    match control_window {
        Some(ControlWindowFact::Visible(_)) => Ok(()),
        Some(ControlWindowFact::Minimized) => Err(view_failure(
            UnavailableReason::KohborMinimized,
            "M1 crop fallback requires the control window to be visible and not minimized",
        )),
        Some(ControlWindowFact::Hidden) => Err(view_failure(
            UnavailableReason::KohborHidden,
            "M1 crop fallback is unavailable while the control window is hidden",
        )),
        None => Err(view_failure(
            UnavailableReason::ViewCaptureUnsupported,
            "control window visibility is unknown; M1 crop fallback is unavailable",
        )),
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::{monotonic_ms, ViewError, ViewOutcome, ViewSource};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    pub(crate) struct FakeViewSource {
        outcomes: Arc<Mutex<VecDeque<ViewOutcome>>>,
    }

    impl FakeViewSource {
        pub(crate) fn new(outcomes: impl IntoIterator<Item = ViewOutcome>) -> Self {
            Self {
                outcomes: Arc::new(Mutex::new(outcomes.into_iter().collect())),
            }
        }
    }

    impl ViewSource for FakeViewSource {
        fn capture_png(&self, _timeout_ms: u64) -> ViewOutcome {
            self.outcomes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front()
                .unwrap_or_else(|| ViewOutcome {
                    result: Err(ViewError::Timeout),
                    main_thread_us: None,
                    finished_mono_ms: monotonic_ms(),
                })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeViewSource;
    use super::*;
    use crate::lab::ui_evidence::model::{
        ArtifactMethod, ArtifactRecord, ArtifactRole, ContainedRole, Nullable, Rect, SetRecord,
        UnavailableReason,
    };
    use crate::lab::ui_evidence::screen_copy::{self, CopiedFrame, EncodedImage, RawFrame};
    use flate2::write::ZlibEncoder;
    use flate2::{Compression, Crc};
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    const RGB_ROW: &[u8] = &[0, 30, 20, 10, 60, 50, 40];

    fn png(
        width: u32,
        height: u32,
        bit_depth: u8,
        colour_type: u8,
        interlace: u8,
        raw: &[u8],
    ) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        assert!(encoder.write_all(raw).is_ok());
        let compressed = encoder.finish().unwrap_or_default();
        png_with_zlib(
            width,
            height,
            bit_depth,
            colour_type,
            interlace,
            &compressed,
        )
    }

    fn filtered_two_row_png(
        colour_type: u8,
        filter: u8,
        top_row: &[u8],
        filtered_bottom_row: &[u8],
    ) -> Vec<u8> {
        let mut raw = Vec::with_capacity(top_row.len() + filtered_bottom_row.len() + 2);
        raw.push(0);
        raw.extend_from_slice(top_row);
        raw.push(filter);
        raw.extend_from_slice(filtered_bottom_row);
        png(2, 2, 8, colour_type, 0, &raw)
    }

    fn png_with_zlib(
        width: u32,
        height: u32,
        bit_depth: u8,
        colour_type: u8,
        interlace: u8,
        compressed: &[u8],
    ) -> Vec<u8> {
        let mut bytes = PNG_SIGNATURE.to_vec();
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[bit_depth, colour_type, 0, 0, interlace]);
        append_chunk(&mut bytes, b"IHDR", &ihdr);
        append_chunk(&mut bytes, b"IDAT", compressed);
        append_chunk(&mut bytes, b"IEND", &[]);
        bytes
    }

    fn append_chunk(bytes: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        bytes.extend_from_slice(&len.to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(data);
        let mut crc = Crc::new();
        crc.update(kind);
        crc.update(data);
        bytes.extend_from_slice(&crc.sum().to_be_bytes());
    }

    fn success_outcome(
        png: Vec<u8>,
        main_thread_us: Option<u64>,
        finished_mono_ms: u64,
    ) -> ViewOutcome {
        ViewOutcome {
            result: Ok(png),
            main_thread_us,
            finished_mono_ms,
        }
    }

    fn failure_outcome(error: ViewError, main_thread_us: Option<u64>) -> ViewOutcome {
        ViewOutcome {
            result: Err(error),
            main_thread_us,
            finished_mono_ms: 1234,
        }
    }

    fn assert_view_failure(outcome: ViewOutcome, expected: UnavailableReason, text: &str) {
        let result = finish_view(outcome);
        assert!(result.is_err());
        if let Err(failure) = result {
            assert_eq!(failure.reason, expected);
            assert!(failure.detail.contains(text), "{}", failure.detail);
        }
    }

    fn patterned_frame(width: u32, height: u32) -> RawFrame {
        let stride = width.saturating_mul(4);
        let byte_count = usize::try_from(stride)
            .ok()
            .and_then(|row| {
                usize::try_from(height)
                    .ok()
                    .and_then(|rows| row.checked_mul(rows))
            })
            .unwrap_or(0);
        let mut bgra = vec![0; byte_count];
        for y in 0..height {
            for x in 0..width {
                let offset =
                    usize::try_from(y.saturating_mul(stride).saturating_add(x.saturating_mul(4)))
                        .unwrap_or(0);
                if let Some(pixel) = bgra.get_mut(offset..offset.saturating_add(4)) {
                    let red = u8::try_from(20 + x + y * 3).unwrap_or(255);
                    let green = u8::try_from(40 + x * 2 + y).unwrap_or(255);
                    let blue = u8::try_from(60 + x + y).unwrap_or(255);
                    pixel.copy_from_slice(&[blue, green, red, 255]);
                }
            }
        }
        RawFrame {
            width,
            height,
            stride,
            bgra,
        }
    }

    fn expected_crop(frame: &RawFrame, x: u32, y: u32, width: u32, height: u32) -> Vec<u8> {
        let mut expected = Vec::new();
        for row in y..y.saturating_add(height) {
            for column in x..x.saturating_add(width) {
                let start = usize::try_from(
                    row.saturating_mul(frame.stride)
                        .saturating_add(column.saturating_mul(4)),
                )
                .unwrap_or(0);
                if let Some(pixel) = frame.bgra.get(start..start.saturating_add(4)) {
                    expected.extend_from_slice(pixel);
                }
            }
        }
        expected
    }

    fn rect(x: i64, y: i64, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn set_fixture() -> SetRecord {
        let mut value: serde_json::Value =
            match serde_json::from_str(include_str!("fixtures/set-two-monitor-idle-board.json")) {
                Ok(value) => value,
                Err(error) => panic!("fixture must parse: {error}"),
            };
        if let Some(object) = value.as_object_mut() {
            object.remove("$comment");
        }
        match serde_json::from_value(value) {
            Ok(value) => value,
            Err(error) => panic!("fixture must deserialize: {error}"),
        }
    }

    struct ArtifactInput {
        sha256: String,
        byte_size: u64,
        pixel_width: u32,
        pixel_height: u32,
        pixel_check: crate::lab::ui_evidence::model::PixelCheck,
        captured_mono_ms: u64,
        main_thread_us: Option<u64>,
    }

    impl From<ViewImage> for ArtifactInput {
        fn from(image: ViewImage) -> Self {
            Self {
                sha256: image.sha256,
                byte_size: image.byte_size,
                pixel_width: image.pixel_width,
                pixel_height: image.pixel_height,
                pixel_check: image.pixel_check,
                captured_mono_ms: image.captured_mono_ms,
                main_thread_us: image.main_thread_us,
            }
        }
    }

    impl From<EncodedImage> for ArtifactInput {
        fn from(image: EncodedImage) -> Self {
            Self {
                sha256: image.sha256,
                byte_size: image.byte_size,
                pixel_width: image.pixel_width,
                pixel_height: image.pixel_height,
                pixel_check: image.pixel_check,
                captured_mono_ms: image.captured_mono_ms,
                main_thread_us: None,
            }
        }
    }

    fn replace_view_artifact(
        set: &mut SetRecord,
        image: ArtifactInput,
        method: ArtifactMethod,
        source_rect: Option<Rect>,
    ) {
        let Some(existing) = set
            .artifacts
            .iter()
            .find(|artifact| artifact.role == ArtifactRole::KohborView)
        else {
            panic!("fixture must contain kohbor_view");
        };
        let artifact_id = existing.artifact_id.clone();
        set.artifacts
            .retain(|artifact| artifact.role != ArtifactRole::KohborView);
        set.artifacts.push(ArtifactRecord {
            artifact_id,
            role: ArtifactRole::KohborView,
            file: "e0001.kohbor-view.png".to_owned(),
            format: "png".to_owned(),
            byte_size: image.byte_size,
            sha256: image.sha256,
            pixel_width: image.pixel_width,
            pixel_height: image.pixel_height,
            method,
            monitor_index: Nullable::none(),
            monitor_rect: Nullable::none(),
            source_rect: source_rect.map_or_else(Nullable::none, Nullable::some),
            scale_factor: Nullable::none(),
            contains: vec![ContainedRole::KohborControl],
            captured_mono_ms: image.captured_mono_ms,
            t_rel_ms: 137,
            pixel_check: image.pixel_check,
            main_thread_us: image.main_thread_us.map(Nullable::some),
        });
    }

    #[test]
    fn valid_rgb_png_keeps_original_bytes_and_decodes_exact_pixels() {
        let image_png = png(2, 1, 8, 2, 0, RGB_ROW);
        let decoded = decode_png(&image_png);
        let image = finish_view(success_outcome(image_png.clone(), Some(13), 77));
        assert!(decoded.is_ok());
        assert!(image.is_ok());
        if let Ok(frame) = decoded {
            assert_eq!(frame.bgra, vec![10, 20, 30, 255, 40, 50, 60, 255]);
        }
        if let Ok(image) = image {
            assert_eq!(image.png, image_png);
            assert_eq!((image.pixel_width, image.pixel_height), (2, 1));
            assert_eq!(image.sha256, format!("{:x}", Sha256::digest(&image_png)));
            assert_eq!(image.captured_mono_ms, 77);
            assert_eq!(image.main_thread_us, Some(13));
        }
    }

    #[test]
    fn valid_rgba_png_preserves_alpha_and_decodes_exact_pixels() {
        let rgba_row = [0, 3, 2, 1, 4, 30, 20, 10, 40];
        let rgba_png = png(2, 1, 8, 6, 0, &rgba_row);
        let decoded = decode_png(&rgba_png);
        let image = finish_view(success_outcome(rgba_png, Some(2), 99));
        assert!(decoded.is_ok());
        assert!(image.is_ok());
        if let Ok(frame) = decoded {
            assert_eq!(frame.bgra, vec![1, 2, 3, 4, 10, 20, 30, 40]);
        }
        if let Ok(image) = image {
            assert!(!image.pixel_check.all_black);
            assert!(!image.pixel_check.single_colour);
        }
    }

    #[test]
    fn rgba_pixel_check_ignores_alpha_for_black_single_colour_and_visible_rgb() {
        // Alpha is ignored by design; WebView2 PNGs of an opaque page use alpha 255.
        let same_rgb_different_alpha = png(2, 1, 8, 6, 0, &[0, 7, 8, 9, 10, 7, 8, 9, 240]);
        assert_view_failure(
            success_outcome(same_rgb_different_alpha, None, 1),
            UnavailableReason::FrameSingleColour,
            "same colour",
        );

        let black_with_alpha = png(2, 1, 8, 6, 0, &[0, 0, 0, 0, 1, 0, 0, 0, 255]);
        assert_view_failure(
            success_outcome(black_with_alpha, None, 1),
            UnavailableReason::FrameAllBlack,
            "all RGB pixels are black",
        );

        let transparent_different_rgb = png(2, 1, 8, 6, 0, &[0, 1, 2, 3, 0, 4, 5, 6, 0]);
        let kept = finish_view(success_outcome(transparent_different_rgb, None, 1));
        assert!(kept.is_ok());
        if let Ok(image) = kept {
            assert!(!image.pixel_check.all_black);
            assert!(!image.pixel_check.single_colour);
        }
    }

    #[test]
    fn png_walker_rejects_malformed_headers_chunks_and_formats() {
        let valid = png(2, 1, 8, 2, 0, RGB_ROW);

        let mut bad_signature = valid.clone();
        if let Some(first) = bad_signature.first_mut() {
            *first = 0;
        }
        assert_view_failure(
            success_outcome(bad_signature, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "signature",
        );

        let mut truncated = valid.clone();
        truncated.pop();
        assert_view_failure(
            success_outcome(truncated, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "truncated",
        );

        let mut missing_iend = valid.clone();
        if missing_iend.len() >= 12 {
            missing_iend.truncate(missing_iend.len().saturating_sub(12));
        }
        assert_view_failure(
            success_outcome(missing_iend, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "IEND",
        );

        let mut bad_ihdr_crc = valid.clone();
        corrupt_crc(&mut bad_ihdr_crc, b"IHDR");
        assert_view_failure(
            success_outcome(bad_ihdr_crc, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "IHDR CRC",
        );

        let mut bad_idat_crc = valid.clone();
        corrupt_crc(&mut bad_idat_crc, b"IDAT");
        assert_view_failure(
            success_outcome(bad_idat_crc, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "IDAT CRC",
        );

        let mut ihdr_not_first = PNG_SIGNATURE.to_vec();
        append_chunk(&mut ihdr_not_first, b"tEXt", b"x");
        ihdr_not_first.extend_from_slice(&valid[PNG_SIGNATURE.len()..]);
        assert_view_failure(
            success_outcome(ihdr_not_first, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "IHDR must be the first",
        );

        assert_view_failure(
            success_outcome(png(0, 1, 8, 2, 0, RGB_ROW), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "dimensions",
        );
        assert_view_failure(
            success_outcome(png(16_385, 1, 8, 2, 0, RGB_ROW), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "dimensions",
        );
        assert_view_failure(
            success_outcome(png(100_000, 100_000, 8, 2, 0, &[0]), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "dimensions",
        );
        assert_view_failure(
            success_outcome(png(2, 1, 8, 2, 1, RGB_ROW), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "interlace 1",
        );
        assert_view_failure(
            success_outcome(png(2, 1, 16, 2, 0, RGB_ROW), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "bit depth 16",
        );
        assert_view_failure(
            success_outcome(png(2, 1, 8, 3, 0, RGB_ROW), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "colour type 3",
        );
    }

    #[test]
    fn png_walker_rejects_bytes_and_a_complete_chunk_after_iend() {
        let valid = png(2, 1, 8, 2, 0, RGB_ROW);

        let mut trailing_bytes = valid.clone();
        trailing_bytes.extend_from_slice(b"trailing bytes");
        assert_view_failure(
            success_outcome(trailing_bytes, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "bytes after IEND",
        );

        let mut trailing_chunk = valid;
        append_chunk(&mut trailing_chunk, b"tEXt", b"extra");
        assert_view_failure(
            success_outcome(trailing_chunk, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "bytes after IEND",
        );
    }

    fn corrupt_crc(bytes: &mut [u8], kind: &[u8; 4]) {
        let Some(kind_offset) = bytes.windows(4).position(|window| window == kind) else {
            panic!("test PNG must contain requested chunk");
        };
        let Some(length_start) = kind_offset.checked_sub(4) else {
            panic!("chunk length precedes type");
        };
        let Some(length_bytes) = bytes.get(length_start..kind_offset) else {
            panic!("test PNG chunk length must be present");
        };
        let Some(length_array) = <[u8; 4]>::try_from(length_bytes).ok() else {
            panic!("test PNG chunk length must be four bytes");
        };
        let data_len = usize::try_from(u32::from_be_bytes(length_array)).unwrap_or(usize::MAX);
        let Some(crc_offset) = kind_offset
            .checked_add(4)
            .and_then(|offset| offset.checked_add(data_len))
        else {
            panic!("test PNG CRC offset must fit");
        };
        if let Some(crc_byte) = bytes.get_mut(crc_offset) {
            *crc_byte ^= 0x80;
        }
    }

    #[test]
    fn png_walker_rejects_wrong_inflated_length_bad_filter_and_bombs() {
        let mut short_encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        assert!(short_encoder.write_all(&[0, 1, 2, 3]).is_ok());
        let short = short_encoder.finish().unwrap_or_default();
        assert_view_failure(
            success_outcome(png_with_zlib(2, 1, 8, 2, 0, &short), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "shorter than the declared image",
        );

        assert_view_failure(
            success_outcome(png(1, 1, 8, 2, 0, &[5, 1, 2, 3]), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "filter byte 5",
        );

        let bomb_data = vec![0; 2 * 1024 * 1024];
        let mut bomb_encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        assert!(bomb_encoder.write_all(&bomb_data).is_ok());
        let bomb = bomb_encoder.finish().unwrap_or_default();
        assert_view_failure(
            success_outcome(png_with_zlib(1, 1, 8, 2, 0, &bomb), None, 1),
            UnavailableReason::ViewCaptureFailed,
            "longer than the declared image",
        );

        let oversized = vec![0; MAX_VIEW_PNG_BYTES.saturating_add(1)];
        assert_view_failure(
            success_outcome(oversized, None, 1),
            UnavailableReason::ViewCaptureFailed,
            "64 MiB",
        );
    }

    #[test]
    fn each_png_unfilter_algorithm_reconstructs_a_known_row() {
        let previous = [100, 80, 60];
        let expected = [110, 100, 90];
        let cases: [(u8, &[u8]); 5] = [
            (0, &[110, 100, 90]),
            (1, &[110, 246, 246]),
            (2, &[10, 20, 30]),
            (3, &[60, 5, 10]),
            (4, &[10, 20, 10]),
        ];
        for (filter, encoded) in cases {
            let mut decoded = [0; 3];
            let result = unfilter_row(filter, encoded, &previous, 1, &mut decoded);
            assert!(result.is_ok(), "filter {filter}: {result:?}");
            assert_eq!(decoded, expected, "filter {filter}");
        }
    }

    #[test]
    fn png_filters_use_rgb_and_rgba_pixel_neighbours_on_two_rows() {
        let verify = |colour_type: u8, filter: u8, top: &[u8], bottom: &[u8], expected: &[u8]| {
            let image = filtered_two_row_png(colour_type, filter, top, bottom);
            let decoded = decode_png(&image);
            assert!(
                decoded.is_ok(),
                "colour type {colour_type}, filter {filter}"
            );
            if let Ok(frame) = decoded {
                assert_eq!(
                    frame.bgra.as_slice(),
                    expected,
                    "colour type {colour_type}, filter {filter}"
                );
            }
        };

        let rgb_top = [10, 20, 30, 40, 50, 60];
        let rgb_sub = [11, 22, 33, 33, 33, 33];
        let rgb_up = [1, 2, 3, 4, 5, 6];
        let rgb_average = [15, 20, 25, 30, 40, 50];
        let rgb_expected_sub_up = [
            30, 20, 10, 255, 60, 50, 40, 255, 33, 22, 11, 255, 66, 55, 44, 255,
        ];
        let rgb_expected_average = [
            30, 20, 10, 255, 60, 50, 40, 255, 40, 30, 20, 255, 100, 80, 60, 255,
        ];
        verify(2, 1, &rgb_top, &rgb_sub, &rgb_expected_sub_up);
        verify(2, 2, &rgb_top, &rgb_up, &rgb_expected_sub_up);
        verify(2, 3, &rgb_top, &rgb_average, &rgb_expected_average);

        // For RGB Paeth's second pixel, (left, above, upper-left) includes (20,5,10),
        // (5,20,10), and (30,30,10), exercising left/upper-left, above/upper-left, and
        // left/above ties. The expected pixels below are hand-computed from those predictors.
        let rgb_paeth_top = [10, 10, 10, 5, 20, 30];
        let rgb_paeth_bottom = [10, 251, 20, 20, 30, 30];
        let rgb_paeth_expected = [
            10, 10, 10, 255, 30, 20, 5, 255, 30, 5, 20, 255, 60, 50, 40, 255,
        ];
        verify(2, 4, &rgb_paeth_top, &rgb_paeth_bottom, &rgb_paeth_expected);

        let rgba_top = [10, 20, 30, 40, 50, 60, 70, 80];
        let rgba_sub = [11, 22, 33, 44, 44, 44, 44, 44];
        let rgba_up = [1, 2, 3, 4, 5, 6, 7, 8];
        let rgba_average = [15, 20, 25, 30, 25, 25, 25, 25];
        let rgba_expected_sub_up = [
            30, 20, 10, 40, 70, 60, 50, 80, 33, 22, 11, 44, 77, 66, 55, 88,
        ];
        let rgba_expected_average = [
            30, 20, 10, 40, 70, 60, 50, 80, 40, 30, 20, 50, 80, 70, 60, 90,
        ];
        verify(6, 1, &rgba_top, &rgba_sub, &rgba_expected_sub_up);
        verify(6, 2, &rgba_top, &rgba_up, &rgba_expected_sub_up);
        verify(6, 3, &rgba_top, &rgba_average, &rgba_expected_average);

        // RGBA Paeth uses four-byte pixel neighbours; its hand-computed channels include the
        // same three tie cases as RGB, plus alpha's above/upper-left tie.
        let rgba_paeth_top = [10, 10, 10, 10, 5, 20, 30, 20];
        let rgba_paeth_bottom = [10, 251, 20, 251, 20, 30, 30, 50];
        let rgba_paeth_expected = [10, 10, 10, 10, 30, 20, 5, 20, 30, 5, 20, 5, 60, 50, 40, 70];
        verify(
            6,
            4,
            &rgba_paeth_top,
            &rgba_paeth_bottom,
            &rgba_paeth_expected,
        );
    }

    #[test]
    fn pixel_check_rejects_black_and_single_colour_but_keeps_one_different_pixel() {
        let black = png(2, 1, 8, 2, 0, &[0, 0, 0, 0, 0, 0, 0]);
        assert_view_failure(
            success_outcome(black, None, 1),
            UnavailableReason::FrameAllBlack,
            "all RGB pixels are black",
        );
        let one_colour = png(2, 1, 8, 2, 0, &[0, 10, 20, 30, 10, 20, 30]);
        assert_view_failure(
            success_outcome(one_colour, None, 1),
            UnavailableReason::FrameSingleColour,
            "same colour",
        );
        let one_different = png(2, 1, 8, 2, 0, RGB_ROW);
        let kept = finish_view(success_outcome(one_different, None, 1));
        assert!(kept.is_ok());
        if let Ok(image) = kept {
            assert!(!image.pixel_check.all_black);
            assert!(!image.pixel_check.single_colour);
        }
    }

    #[test]
    fn fake_view_source_maps_timeout_start_failure_and_unsupported_errors() {
        let timeout = FakeViewSource::new([failure_outcome(ViewError::Timeout, None)])
            .capture_png(VIEW_TIMEOUT_MS);
        assert_view_failure(timeout, UnavailableReason::ViewCaptureTimeout, "timed out");

        let start_failure = FakeViewSource::new([failure_outcome(
            ViewError::StartFailed("start failed".to_owned()),
            Some(7),
        )])
        .capture_png(VIEW_TIMEOUT_MS);
        assert_view_failure(
            start_failure,
            UnavailableReason::ViewCaptureFailed,
            "start failed",
        );

        let unsupported = FakeViewSource::new([failure_outcome(
            ViewError::Unsupported("not visible".to_owned()),
            None,
        )])
        .capture_png(VIEW_TIMEOUT_MS);
        assert_view_failure(
            unsupported,
            UnavailableReason::ViewCaptureUnsupported,
            "not visible",
        );

        let image = finish_view(success_outcome(png(2, 1, 8, 2, 0, RGB_ROW), Some(41), 777));
        assert!(image.is_ok());
        if let Ok(image) = image {
            assert_eq!(image.main_thread_us, Some(41));
            assert_eq!(image.captured_mono_ms, 777);
        }
    }

    #[test]
    fn evidence_worker_thread_check_accepts_only_the_exact_name() {
        assert!(!is_evidence_worker_thread(None));
        assert!(!is_evidence_worker_thread(Some("main")));
        assert!(is_evidence_worker_thread(Some(EVIDENCE_WORKER_THREAD_NAME)));
        assert!(!is_evidence_worker_thread(Some("xkohbor-lab-ui-evidence")));
        assert!(!is_evidence_worker_thread(Some(
            "kohbor-lab-ui-evidence-extra"
        )));
    }

    #[test]
    fn timeout_then_late_completion_updates_abandoned_count_after_permit_release() {
        // The real asynchronous WebView2 callback is not covered by an automated test.
        let gate = CaptureGate::new();
        let permit = gate.try_acquire();
        assert!(permit.is_some());
        let completion = gate.begin_request();

        assert_eq!(gate.abandoned_count(), 0);
        assert!(completion.mark_timed_out());
        assert_eq!(gate.abandoned_count(), 1);
        assert!(!gate.is_stalled());

        drop(permit);
        let next_permit = gate.try_acquire();
        assert!(next_permit.is_some());
        drop(next_permit);

        assert!(completion.mark_completed());
        assert_eq!(gate.abandoned_count(), 0);
        assert!(!completion.mark_completed());
    }

    #[test]
    fn capture_gate_refuses_new_work_at_the_abandoned_limit() {
        let gate = CaptureGate::new();
        let first = gate.begin_request();
        let second = gate.begin_request();

        assert!(gate.may_start_capture());
        assert!(first.mark_timed_out());
        assert!(gate.may_start_capture());
        assert!(second.mark_timed_out());
        assert_eq!(gate.abandoned_count(), MAX_ABANDONED);
        assert!(gate.is_stalled());
        assert!(!gate.may_start_capture());

        assert!(first.mark_completed());
        assert!(gate.may_start_capture());
        assert!(second.mark_completed());
        assert_eq!(gate.abandoned_count(), 0);
    }

    #[test]
    fn capture_gate_is_busy_while_held_and_releases_on_drop_return_and_unwind() {
        fn return_with_permit(gate: &CaptureGate, return_early: bool) {
            let Some(_permit) = gate.try_acquire() else {
                return;
            };
            if return_early {
                return;
            }
            // Reached only without an early return: the permit is released at scope end.
            let _ = gate.abandoned_count();
        }

        let gate = CaptureGate::new();
        let first = gate.try_acquire();
        assert!(first.is_some());
        assert!(gate.try_acquire().is_none());
        drop(first);

        return_with_permit(&gate, true);
        let after_early_return = gate.try_acquire();
        assert!(after_early_return.is_some());
        drop(after_early_return);

        return_with_permit(&gate, false);
        let after_return = gate.try_acquire();
        assert!(after_return.is_some());
        drop(after_return);

        let unwind = catch_unwind(AssertUnwindSafe(|| {
            let Some(_permit) = gate.try_acquire() else {
                panic!("capture gate should be available before the unwind test");
            };
            panic!("simulated capture panic");
        }));
        assert!(unwind.is_err());
        let after_unwind = gate.try_acquire();
        assert!(after_unwind.is_some());
    }

    #[test]
    fn crop_copies_inner_corner_and_negative_virtual_coordinate_regions_exactly() {
        let frame = patterned_frame(4, 3);
        let monitor = rect(100, 200, 4, 3);
        let inner = crop_view_from_monitor_frame(&frame, &monitor, &rect(101, 201, 2, 1));
        assert!(inner.is_ok());
        if let Ok(inner) = inner {
            assert_eq!(inner.bgra, expected_crop(&frame, 1, 1, 2, 1));
            assert_eq!((inner.width, inner.height, inner.stride), (2, 1, 8));
        }

        let corner = crop_view_from_monitor_frame(&frame, &monitor, &rect(100, 200, 2, 2));
        assert!(corner.is_ok());
        if let Ok(corner) = corner {
            assert_eq!(corner.bgra, expected_crop(&frame, 0, 0, 2, 2));
        }

        let negative_monitor = rect(-20, -10, 4, 3);
        let negative =
            crop_view_from_monitor_frame(&frame, &negative_monitor, &rect(-18, -9, 2, 2));
        assert!(negative.is_ok());
        if let Ok(negative) = negative {
            assert_eq!(negative.bgra, expected_crop(&frame, 2, 1, 2, 2));
        }
    }

    #[test]
    fn crop_uses_padded_source_stride_without_copying_padding_at_last_row_and_column() {
        let frame = RawFrame {
            width: 3,
            height: 2,
            stride: 16,
            bgra: vec![
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 201, 202, 203, 204, 21, 22, 23, 24, 25, 26,
                27, 28, 29, 30, 31, 32, 211, 212, 213, 214,
            ],
        };
        let monitor = rect(-5, -3, 3, 2);
        let last_row = crop_view_from_monitor_frame(&frame, &monitor, &rect(-5, -2, 3, 1));

        assert!(last_row.is_ok());
        if let Ok(cropped) = last_row {
            assert_eq!((cropped.width, cropped.height, cropped.stride), (3, 1, 12));
            assert_eq!(
                cropped.bgra,
                vec![21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]
            );
        }
    }

    #[test]
    fn crop_rejects_partial_zero_and_overflow_sized_rectangles() {
        let frame = patterned_frame(4, 3);
        let monitor = rect(-20, -10, 4, 3);
        let partly_outside = crop_view_from_monitor_frame(&frame, &monitor, &rect(-21, -9, 2, 2));
        assert!(partly_outside.is_err());
        if let Err(failure) = partly_outside {
            assert_eq!(failure.reason, UnavailableReason::ViewCaptureUnsupported);
        }

        let zero_sized = crop_view_from_monitor_frame(&frame, &monitor, &rect(-20, -10, 0, 2));
        assert!(zero_sized.is_err());
        if let Err(failure) = zero_sized {
            assert_eq!(failure.reason, UnavailableReason::ViewCaptureUnsupported);
        }

        let oversized =
            crop_view_from_monitor_frame(&frame, &monitor, &rect(-20, -10, u32::MAX, 2));
        assert!(oversized.is_err());
        if let Err(failure) = oversized {
            assert_eq!(failure.reason, UnavailableReason::ViewCaptureUnsupported);
        }

        let coordinate_overflow = crop_view_from_monitor_frame(
            &frame,
            &rect(i64::MAX - 1, 0, 4, 3),
            &rect(i64::MAX - 1, 0, 1, 1),
        );
        assert!(coordinate_overflow.is_err());
        if let Err(failure) = coordinate_overflow {
            assert_eq!(failure.reason, UnavailableReason::ViewCaptureUnsupported);
        }

        let bad_source = RawFrame {
            width: 4,
            height: 3,
            stride: 16,
            bgra: vec![0; 1],
        };
        let bad_source = crop_view_from_monitor_frame(&bad_source, &monitor, &rect(-20, -10, 1, 1));
        assert!(bad_source.is_err());
        if let Err(failure) = bad_source {
            assert_eq!(failure.reason, UnavailableReason::ViewCaptureFailed);
        }
    }

    #[test]
    fn crop_fallback_requires_a_visible_non_minimized_control_window() {
        use crate::lab::ui_evidence::topology::ControlWindowFact;

        assert!(fallback_may_be_used(Some(&ControlWindowFact::Visible(rect(1, 2, 3, 4)))).is_ok());
        let minimized = fallback_may_be_used(Some(&ControlWindowFact::Minimized));
        assert!(minimized.is_err());
        if let Err(failure) = minimized {
            assert_eq!(failure.reason, UnavailableReason::KohborMinimized);
        }
        let hidden = fallback_may_be_used(Some(&ControlWindowFact::Hidden));
        assert!(hidden.is_err());
        if let Err(failure) = hidden {
            assert_eq!(failure.reason, UnavailableReason::KohborHidden);
        }
    }

    #[test]
    fn busy_gate_allows_only_one_capture_permit_at_a_time() {
        let gate = CaptureGate::new();
        let first = gate.try_acquire();
        assert!(first.is_some());
        assert!(gate.try_acquire().is_none());
        drop(first);
        assert!(gate.try_acquire().is_some());
    }

    #[test]
    fn webview_and_crop_images_fit_the_artifact_record_model() {
        let mut view_set = set_fixture();
        let view = finish_view(success_outcome(
            png(2, 1, 8, 2, 0, RGB_ROW),
            Some(31),
            253_149,
        ));
        assert!(view.is_ok());
        if let Ok(view) = view {
            replace_view_artifact(
                &mut view_set,
                ArtifactInput::from(view),
                ArtifactMethod::Webview2CapturePreview,
                None,
            );
        }
        let view_artifact = view_set
            .artifacts
            .iter()
            .find(|artifact| artifact.role == ArtifactRole::KohborView);
        assert!(view_artifact.is_some());
        if let Some(artifact) = view_artifact {
            assert_eq!(artifact.method, ArtifactMethod::Webview2CapturePreview);
            assert_eq!(
                artifact
                    .main_thread_us
                    .as_ref()
                    .and_then(|value| value.as_ref()),
                Some(&31)
            );
        }
        assert!(view_set.validate().is_ok());

        let mut crop_set = set_fixture();
        let crop = patterned_frame(2, 1);
        let encoded = screen_copy::finish_frame(CopiedFrame {
            role: ArtifactRole::KohborView,
            result: Ok(crop),
            captured_mono_ms: 253_149,
        });
        assert!(encoded.is_ok());
        if let Ok(encoded) = encoded {
            replace_view_artifact(
                &mut crop_set,
                ArtifactInput::from(encoded),
                ArtifactMethod::GdiCropOfMonitorFrame,
                Some(rect(100, 200, 2, 1)),
            );
        }
        let crop_artifact = crop_set
            .artifacts
            .iter()
            .find(|artifact| artifact.role == ArtifactRole::KohborView);
        assert!(crop_artifact.is_some());
        if let Some(artifact) = crop_artifact {
            assert_eq!(artifact.method, ArtifactMethod::GdiCropOfMonitorFrame);
            assert!(artifact.main_thread_us.is_none());
            assert_eq!(
                artifact.source_rect.as_ref().map(|source| (
                    source.x,
                    source.y,
                    source.width,
                    source.height
                )),
                Some((100, 200, 2, 1))
            );
        }
        assert!(crop_set.validate().is_ok());
    }
}
