//! Whole-monitor screen copies, RGB validation, and lossless PNG encoding for LAB-003.
//!
//! The encoder is independent of the minimap recorder and its 4096-pixel limit. It accepts
//! dimensions up to [`MAX_SIDE`] and packed or padded raw frames up to [`MAX_FRAME_BYTES`].

use super::model::{ArtifactRole, PixelCheck, Rect, UnavailableReason};
use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};
use sha2::{Digest, Sha256};
use std::io::Write;

pub(crate) const MAX_SIDE: u32 = 16_384;
pub(crate) const MAX_FRAME_BYTES: usize = 512 * 1024 * 1024;
pub(crate) const SKEW_LIMIT_MS: u64 = 100;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RawFrame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: u32,
    /// Top-down BGRA. GDI's alpha byte is undefined and must not be inspected.
    pub(crate) bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CopyErrorKind {
    DimensionLimit,
    InvalidRectangle,
    ScreenDcUnavailable,
    MemoryDcUnavailable,
    DibUnavailable,
    BitmapSelectionFailed,
    BitBltFailed,
    GdiFlushFailed,
    BufferAllocationFailed,
    SourceUnavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CopyError {
    pub(crate) kind: CopyErrorKind,
    /// Numeric HRESULT or Win32 error only; native error text is deliberately discarded.
    pub(crate) os_code: Option<i32>,
}

impl CopyError {
    fn new(kind: CopyErrorKind, os_code: Option<i32>) -> Self {
        Self { kind, os_code }
    }
}

/// Provides a monitor rectangle copy and a conservative system fullscreen hint.
pub(crate) trait ScreenSource: Send + Sync {
    fn copy_rect(&self, rect: &Rect) -> Result<RawFrame, CopyError>;

    /// `Some(true)` means only QUNS_RUNNING_D3D_FULL_SCREEN. A failed query is unknown; the
    /// `busy` state also occurs for borderless Dota and does not identify exclusive fullscreen.
    fn exclusive_fullscreen(&self) -> Option<bool>;
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CopyRequest {
    pub(crate) role: ArtifactRole,
    pub(crate) rect: Rect,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CopiedFrame {
    pub(crate) role: ArtifactRole,
    pub(crate) result: Result<RawFrame, CopyError>,
    pub(crate) captured_mono_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EncodedImage {
    pub(crate) png: Vec<u8>,
    pub(crate) byte_size: u64,
    pub(crate) sha256: String,
    pub(crate) pixel_width: u32,
    pub(crate) pixel_height: u32,
    pub(crate) pixel_check: PixelCheck,
    pub(crate) captured_mono_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct FrameFailure {
    pub(crate) reason: UnavailableReason,
    pub(crate) detail: String,
}

impl FrameFailure {
    fn new(reason: UnavailableReason, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EncodeError {
    InvalidFrame,
    DimensionLimit,
    AllocationFailed,
    CompressionFailed,
    PngTooLarge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FrameLayout {
    row_bytes: usize,
    stride: usize,
    raw_bytes: usize,
}

/// Copies every requested rectangle consecutively, then samples its timestamp immediately after
/// each source call. Pixel checks, PNG work, and hashing belong in `finish_frame` after this returns.
pub(crate) fn copy_frames(
    source: &dyn ScreenSource,
    requests: &[CopyRequest],
    now_mono_ms: &dyn Fn() -> u64,
) -> Vec<CopiedFrame> {
    let mut frames = Vec::with_capacity(requests.len());
    for request in requests {
        let result = source.copy_rect(&request.rect);
        let captured_mono_ms = now_mono_ms();
        frames.push(CopiedFrame {
            role: request.role,
            result,
            captured_mono_ms,
        });
    }
    frames
}

/// Checks RGB only. Each padded row is walked once, and alpha and stride padding are ignored.
pub(crate) fn pixel_check(frame: &RawFrame) -> Result<PixelCheck, FrameFailure> {
    let layout = checked_frame_layout(frame.width, frame.height, frame.stride)?;
    if frame.bgra.len() < layout.raw_bytes || frame.bgra.len() > MAX_FRAME_BYTES {
        return Err(FrameFailure::new(
            UnavailableReason::EncoderDimensionLimit,
            "raw frame buffer size is inconsistent with the declared frame layout",
        ));
    }

    let mut first_rgb = None;
    let mut all_black = true;
    let mut single_colour = true;
    for row_index in 0..frame.height {
        let row_start = usize::try_from(row_index)
            .ok()
            .and_then(|row| row.checked_mul(layout.stride))
            .ok_or_else(|| dimension_failure("raw frame row offset overflowed"))?;
        let row_end = row_start
            .checked_add(layout.row_bytes)
            .ok_or_else(|| dimension_failure("raw frame row end overflowed"))?;
        let row = frame
            .bgra
            .get(row_start..row_end)
            .ok_or_else(|| dimension_failure("raw frame row is outside the buffer"))?;

        for pixel in row.chunks_exact(4) {
            let [blue, green, red, _alpha] = pixel else {
                return Err(dimension_failure("raw frame pixel layout is invalid"));
            };
            let rgb = [*red, *green, *blue];
            if let Some(reference) = first_rgb {
                if reference != rgb {
                    single_colour = false;
                }
            } else {
                first_rgb = Some(rgb);
            }
            if rgb != [0, 0, 0] {
                all_black = false;
            }
        }
    }

    Ok(PixelCheck {
        all_black,
        single_colour,
    })
}

/// Encodes an accepted frame, then hashes the final PNG. The frame is consumed so its raw buffer
/// is released as soon as encoding completes.
pub(crate) fn finish_frame(copied: CopiedFrame) -> Result<EncodedImage, FrameFailure> {
    finish_frame_with_encoder(copied, encode_png)
}

fn finish_frame_with_encoder(
    copied: CopiedFrame,
    encode: impl FnOnce(&RawFrame) -> Result<Vec<u8>, EncodeError>,
) -> Result<EncodedImage, FrameFailure> {
    let frame = copied.result.map_err(copy_failure)?;
    let pixel_check = pixel_check(&frame)?;
    if pixel_check.all_black {
        return Err(FrameFailure::new(
            UnavailableReason::FrameAllBlack,
            "all RGB pixels are black; alpha was ignored",
        ));
    }
    if pixel_check.single_colour {
        return Err(FrameFailure::new(
            UnavailableReason::FrameSingleColour,
            "all RGB pixels have the same colour; alpha was ignored",
        ));
    }

    let png = encode(&frame).map_err(|error| match error {
        EncodeError::DimensionLimit => dimension_failure("PNG dimensions exceed the encoder limit"),
        EncodeError::InvalidFrame => FrameFailure::new(
            UnavailableReason::EncodeFailed,
            "PNG input frame layout is invalid",
        ),
        EncodeError::AllocationFailed => FrameFailure::new(
            UnavailableReason::EncodeFailed,
            "PNG encoder could not allocate its bounded buffers",
        ),
        EncodeError::CompressionFailed => FrameFailure::new(
            UnavailableReason::EncodeFailed,
            "PNG zlib compression failed",
        ),
        EncodeError::PngTooLarge => FrameFailure::new(
            UnavailableReason::EncodeFailed,
            "encoded PNG size exceeds the format limit",
        ),
    })?;
    let byte_size = u64::try_from(png.len()).map_err(|_| {
        FrameFailure::new(
            UnavailableReason::EncodeFailed,
            "encoded PNG size cannot be represented",
        )
    })?;
    let sha256 = format!("{:x}", Sha256::digest(&png));

    Ok(EncodedImage {
        png,
        byte_size,
        sha256,
        pixel_width: frame.width,
        pixel_height: frame.height,
        pixel_check,
        captured_mono_ms: copied.captured_mono_ms,
    })
}

pub(crate) fn monitor_skew_ms(frames: &[CopiedFrame]) -> Option<i64> {
    let mut times = frames.iter().map(|frame| frame.captured_mono_ms);
    let first = times.next()?;
    let second = times.next()?;
    let (minimum, maximum) = times.fold(
        (first.min(second), first.max(second)),
        |(minimum, maximum), timestamp| (minimum.min(timestamp), maximum.max(timestamp)),
    );
    let difference = maximum.saturating_sub(minimum);
    Some(i64::try_from(difference).unwrap_or(i64::MAX))
}

pub(crate) fn skew_exceeded(skew_ms: Option<i64>, limit_ms: u64) -> bool {
    match (skew_ms, i64::try_from(limit_ms)) {
        (Some(skew), Ok(limit)) => skew > limit,
        (Some(_), Err(_)) => false,
        (None, _) => false,
    }
}

/// Returns the closed-list reason to skip only the Dota monitor when the exact system state says
/// D3D exclusive fullscreen. M1 was never measured in exclusive fullscreen (SPIKE-0 S0-d NOT_RUN),
/// so this is a conservative policy; the RGB pixel check remains a second line of defence.
pub(crate) fn dota_monitor_skip_reason(source: &dyn ScreenSource) -> Option<UnavailableReason> {
    source
        .exclusive_fullscreen()
        .filter(|exclusive| *exclusive)
        .map(|_| UnavailableReason::DotaExclusiveFullscreen)
}

fn checked_frame_layout(width: u32, height: u32, stride: u32) -> Result<FrameLayout, FrameFailure> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(dimension_failure(
            "frame width or height is outside the supported range",
        ));
    }
    let row_bytes_u32 = width
        .checked_mul(4)
        .ok_or_else(|| dimension_failure("raw frame row size overflowed"))?;
    if stride < row_bytes_u32 {
        return Err(dimension_failure(
            "raw frame stride is shorter than one pixel row",
        ));
    }
    let row_bytes = usize::try_from(row_bytes_u32)
        .map_err(|_| dimension_failure("raw frame row size cannot be represented"))?;
    let stride = usize::try_from(stride)
        .map_err(|_| dimension_failure("raw frame stride cannot be represented"))?;
    let height = usize::try_from(height)
        .map_err(|_| dimension_failure("raw frame height cannot be represented"))?;
    let raw_bytes = stride
        .checked_mul(height)
        .ok_or_else(|| dimension_failure("raw frame byte size overflowed"))?;
    if raw_bytes > MAX_FRAME_BYTES {
        return Err(dimension_failure("raw frame exceeds the 512 MiB limit"));
    }
    Ok(FrameLayout {
        row_bytes,
        stride,
        raw_bytes,
    })
}

fn dimension_failure(detail: &'static str) -> FrameFailure {
    FrameFailure::new(UnavailableReason::EncoderDimensionLimit, detail)
}

fn copy_failure(error: CopyError) -> FrameFailure {
    let reason = if error.kind == CopyErrorKind::DimensionLimit {
        UnavailableReason::EncoderDimensionLimit
    } else {
        UnavailableReason::ScreenCopyFailed
    };
    let detail = match error.os_code {
        Some(code) => format!("{:?}; numeric OS code {code}", error.kind),
        None => format!("{:?}", error.kind),
    };
    FrameFailure::new(reason, detail)
}

fn encode_png(frame: &RawFrame) -> Result<Vec<u8>, EncodeError> {
    let layout = checked_frame_layout(frame.width, frame.height, frame.stride)
        .map_err(|_| EncodeError::DimensionLimit)?;
    if frame.bgra.len() < layout.raw_bytes || frame.bgra.len() > MAX_FRAME_BYTES {
        return Err(EncodeError::InvalidFrame);
    }
    let width = usize::try_from(frame.width).map_err(|_| EncodeError::InvalidFrame)?;
    let height = usize::try_from(frame.height).map_err(|_| EncodeError::InvalidFrame)?;
    let rgb_row_bytes = width.checked_mul(3).ok_or(EncodeError::DimensionLimit)?;
    let row_capacity = rgb_row_bytes
        .checked_add(1)
        .ok_or(EncodeError::DimensionLimit)?;
    let mut row = Vec::new();
    row.try_reserve_exact(row_capacity)
        .map_err(|_| EncodeError::AllocationFailed)?;
    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());

    for row_index in 0..height {
        let row_start = row_index
            .checked_mul(layout.stride)
            .ok_or(EncodeError::InvalidFrame)?;
        let row_end = row_start
            .checked_add(layout.row_bytes)
            .ok_or(EncodeError::InvalidFrame)?;
        let source_row = frame
            .bgra
            .get(row_start..row_end)
            .ok_or(EncodeError::InvalidFrame)?;
        row.clear();
        row.push(0); // PNG filter 0.
        for pixel in source_row.chunks_exact(4) {
            let [blue, green, red, _alpha] = pixel else {
                return Err(EncodeError::InvalidFrame);
            };
            row.extend_from_slice(&[*red, *green, *blue]);
        }
        zlib.write_all(&row)
            .map_err(|_| EncodeError::CompressionFailed)?;
    }
    let compressed = zlib.finish().map_err(|_| EncodeError::CompressionFailed)?;

    let [width_0, width_1, width_2, width_3] = frame.width.to_be_bytes();
    let [height_0, height_1, height_2, height_3] = frame.height.to_be_bytes();
    let ihdr = [
        width_0, width_1, width_2, width_3, height_0, height_1, height_2, height_3, 8, 2, 0, 0, 0,
    ];
    let mut png = Vec::new();
    png.try_reserve_exact(PNG_SIGNATURE.len())
        .map_err(|_| EncodeError::AllocationFailed)?;
    png.extend_from_slice(&PNG_SIGNATURE);
    push_png_chunk(&mut png, b"IHDR", &ihdr)?;
    push_png_chunk(&mut png, b"IDAT", &compressed)?;
    push_png_chunk(&mut png, b"IEND", &[])?;
    Ok(png)
}

fn push_png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<(), EncodeError> {
    let length = u32::try_from(data.len()).map_err(|_| EncodeError::PngTooLarge)?;
    let chunk_size = data.len().checked_add(12).ok_or(EncodeError::PngTooLarge)?;
    png.try_reserve(chunk_size)
        .map_err(|_| EncodeError::AllocationFailed)?;
    png.extend_from_slice(&length.to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    png.extend_from_slice(&crc.sum().to_be_bytes());
    Ok(())
}

#[cfg(windows)]
pub(crate) struct GdiScreenSource;

#[cfg(windows)]
impl ScreenSource for GdiScreenSource {
    fn copy_rect(&self, rect: &Rect) -> Result<RawFrame, CopyError> {
        let stride = rect
            .width
            .checked_mul(4)
            .ok_or_else(|| CopyError::new(CopyErrorKind::DimensionLimit, None))?;
        let layout = checked_frame_layout(rect.width, rect.height, stride)
            .map_err(|_| CopyError::new(CopyErrorKind::DimensionLimit, None))?;
        let source_x = i32::try_from(rect.x)
            .map_err(|_| CopyError::new(CopyErrorKind::InvalidRectangle, None))?;
        let source_y = i32::try_from(rect.y)
            .map_err(|_| CopyError::new(CopyErrorKind::InvalidRectangle, None))?;
        let width = i32::try_from(rect.width)
            .map_err(|_| CopyError::new(CopyErrorKind::DimensionLimit, None))?;
        let height = i32::try_from(rect.height)
            .map_err(|_| CopyError::new(CopyErrorKind::DimensionLimit, None))?;

        let screen = ScreenDc::acquire()?;
        let mut memory = MemoryDc::new(screen.0)?;
        let bitmap = DibSection::new(memory.handle(), width, height)?;
        let selected = SelectedBitmap::new(&mut memory, bitmap.handle)?;

        // SAFETY: both DC handles are live RAII guards; the destination DIB is selected, and the
        // source rectangle uses virtual-screen coordinates, including valid negative origins.
        unsafe {
            BitBlt(
                selected.handle(),
                0,
                0,
                width,
                height,
                Some(screen.0),
                source_x,
                source_y,
                ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
            )
        }
        .map_err(|error| CopyError::new(CopyErrorKind::BitBltFailed, Some(error.code().0)))?;

        // SAFETY: GdiFlush has no pointer preconditions and the memory DC is still alive.
        if !unsafe { GdiFlush() }.as_bool() {
            return Err(CopyError::new(
                CopyErrorKind::GdiFlushFailed,
                last_error_code(),
            ));
        }
        if bitmap.bits.is_null() {
            return Err(CopyError::new(CopyErrorKind::DibUnavailable, None));
        }

        let mut bgra = Vec::new();
        bgra.try_reserve_exact(layout.raw_bytes)
            .map_err(|_| CopyError::new(CopyErrorKind::BufferAllocationFailed, None))?;
        // SAFETY: CreateDIBSection returned this non-null pointer for a top-down 32-bit DIB whose
        // checked stride*height is `layout.raw_bytes`; the bitmap is alive and selected until the
        // borrowed slice has been copied into the owned Vec.
        let dib_bytes =
            unsafe { std::slice::from_raw_parts(bitmap.bits.cast::<u8>(), layout.raw_bytes) };
        bgra.extend_from_slice(dib_bytes);
        selected.restore()?;
        let stride = u32::try_from(layout.row_bytes)
            .map_err(|_| CopyError::new(CopyErrorKind::DimensionLimit, None))?;
        Ok(RawFrame {
            width: rect.width,
            height: rect.height,
            stride,
            bgra,
        })
    }

    fn exclusive_fullscreen(&self) -> Option<bool> {
        use windows::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN,
        };

        // SAFETY: SHQueryUserNotificationState takes no pointers or caller-owned handles.
        unsafe { SHQueryUserNotificationState() }
            .ok()
            .map(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
    }
}

#[cfg(windows)]
use windows::Win32::Foundation::GetLastError;
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ, ROP_CODE, SRCCOPY,
};

#[cfg(windows)]
fn last_error_code() -> Option<i32> {
    // SAFETY: GetLastError has no preconditions and returns the current thread's numeric status.
    let code = unsafe { GetLastError() }.0;
    (code != 0).then_some(code as i32)
}

#[cfg(windows)]
struct ScreenDc(HDC);

#[cfg(windows)]
impl ScreenDc {
    fn acquire() -> Result<Self, CopyError> {
        // SAFETY: a null HWND requests the desktop screen DC; no borrowed memory is passed.
        let hdc = unsafe { GetDC(None) };
        if hdc.is_invalid() {
            Err(CopyError::new(
                CopyErrorKind::ScreenDcUnavailable,
                last_error_code(),
            ))
        } else {
            Ok(Self(hdc))
        }
    }
}

#[cfg(windows)]
impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: this exact HDC was acquired with GetDC(NULL) and is released on the same thread.
        let _ = unsafe { ReleaseDC(None, self.0) };
    }
}

#[cfg(windows)]
struct MemoryDc(Option<HDC>);

#[cfg(windows)]
impl MemoryDc {
    fn new(compatible: HDC) -> Result<Self, CopyError> {
        // SAFETY: `compatible` is a live screen DC guard for the duration of this call.
        let hdc = unsafe { CreateCompatibleDC(Some(compatible)) };
        if hdc.is_invalid() {
            Err(CopyError::new(
                CopyErrorKind::MemoryDcUnavailable,
                last_error_code(),
            ))
        } else {
            Ok(Self(Some(hdc)))
        }
    }

    fn handle(&self) -> HDC {
        self.0.unwrap_or_default()
    }

    fn close(&mut self) {
        if let Some(hdc) = self.0.take() {
            // SAFETY: this HDC was returned by CreateCompatibleDC and is owned by this guard.
            let _ = unsafe { DeleteDC(hdc) };
        }
    }
}

#[cfg(windows)]
impl Drop for MemoryDc {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(windows)]
struct DibSection {
    handle: HBITMAP,
    bits: *mut std::ffi::c_void,
}

#[cfg(windows)]
impl DibSection {
    fn new(memory: HDC, width: i32, height: i32) -> Result<Self, CopyError> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: `memory` is live, `info` is initialized for a 32-bit top-down DIB, and `bits`
        // points to writable stack storage for CreateDIBSection's output pointer.
        let handle =
            unsafe { CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) }
                .map_err(|error| {
                    CopyError::new(CopyErrorKind::DibUnavailable, Some(error.code().0))
                })?;
        let section = Self { handle, bits };
        if section.bits.is_null() {
            return Err(CopyError::new(CopyErrorKind::DibUnavailable, None));
        }
        Ok(section)
    }
}

#[cfg(windows)]
impl Drop for DibSection {
    fn drop(&mut self) {
        // SAFETY: this HBITMAP was returned by CreateDIBSection and is owned by this guard.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.handle.0)) };
    }
}

#[cfg(windows)]
struct SelectedBitmap<'a> {
    memory: &'a mut MemoryDc,
    previous: HGDIOBJ,
    restored: bool,
}

#[cfg(windows)]
impl<'a> SelectedBitmap<'a> {
    fn new(memory: &'a mut MemoryDc, bitmap: HBITMAP) -> Result<Self, CopyError> {
        // SAFETY: the memory DC and bitmap are live; SelectObject installs the DIB in that DC.
        let previous = unsafe { SelectObject(memory.handle(), HGDIOBJ(bitmap.0)) };
        if previous.is_invalid() {
            return Err(CopyError::new(
                CopyErrorKind::BitmapSelectionFailed,
                last_error_code(),
            ));
        }
        Ok(Self {
            memory,
            previous,
            restored: false,
        })
    }

    fn handle(&self) -> HDC {
        self.memory.handle()
    }

    fn restore(mut self) -> Result<(), CopyError> {
        // SAFETY: `previous` is the live object returned by selecting this bitmap in the same DC.
        let restored_object = unsafe { SelectObject(self.memory.handle(), self.previous) };
        self.restored = true;
        if restored_object.is_invalid() {
            self.memory.close();
            Err(CopyError::new(
                CopyErrorKind::BitmapSelectionFailed,
                last_error_code(),
            ))
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
impl Drop for SelectedBitmap<'_> {
    fn drop(&mut self) {
        if !self.restored {
            // SAFETY: `previous` is the live object returned by selecting this bitmap in the same DC.
            let restored_object = unsafe { SelectObject(self.memory.handle(), self.previous) };
            if restored_object.is_invalid() {
                self.memory.close();
            }
            self.restored = true;
        }
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::{CopyError, CopyErrorKind, RawFrame, ScreenSource};
    use crate::lab::ui_evidence::model::Rect;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Debug, PartialEq)]
    pub(crate) enum FakeEvent {
        Copy(Rect),
        Clock(u64),
    }

    #[derive(Clone)]
    pub(crate) struct FakeScreenSource {
        results: Arc<Mutex<VecDeque<Result<RawFrame, CopyError>>>>,
        fullscreen: Option<bool>,
        events: Arc<Mutex<Vec<FakeEvent>>>,
    }

    impl FakeScreenSource {
        pub(crate) fn new(
            results: impl IntoIterator<Item = Result<RawFrame, CopyError>>,
            fullscreen: Option<bool>,
        ) -> Self {
            Self {
                results: Arc::new(Mutex::new(results.into_iter().collect())),
                fullscreen,
                events: Arc::new(Mutex::new(Vec::new())),
            }
        }

        pub(crate) fn events(&self) -> Vec<FakeEvent> {
            self.events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }

        pub(crate) fn record_clock(&self, value: u64) {
            self.events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(FakeEvent::Clock(value));
        }
    }

    impl ScreenSource for FakeScreenSource {
        fn copy_rect(&self, rect: &Rect) -> Result<RawFrame, CopyError> {
            self.events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(FakeEvent::Copy(rect.clone()));
            self.results
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .pop_front()
                .unwrap_or_else(|| Err(CopyError::new(CopyErrorKind::SourceUnavailable, None)))
        }

        fn exclusive_fullscreen(&self) -> Option<bool> {
            self.fullscreen
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{FakeEvent, FakeScreenSource};
    use super::*;
    use crate::lab::ui_evidence::model::{ArtifactMethod, ArtifactRecord};
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    fn rect(x: i64, y: i64, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn raw_frame(width: u32, height: u32, stride: u32, pixels: &[(u8, u8, u8, u8)]) -> RawFrame {
        let byte_len = usize::try_from(stride)
            .ok()
            .and_then(|stride| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| stride.checked_mul(height))
            })
            .expect("test frame size fits");
        let mut bgra = vec![0xa5; byte_len];
        let mut pixel_index = 0;
        for y in 0..height {
            for x in 0..width {
                let offset = usize::try_from(y * stride + x * 4).expect("test offset fits");
                let (red, green, blue, alpha) = pixels[pixel_index % pixels.len()];
                bgra[offset] = blue;
                bgra[offset + 1] = green;
                bgra[offset + 2] = red;
                bgra[offset + 3] = alpha;
                pixel_index += 1;
            }
        }
        RawFrame {
            width,
            height,
            stride,
            bgra,
        }
    }

    fn expected_rgb(frame: &RawFrame) -> Vec<u8> {
        let row_bytes = usize::try_from(frame.width * 4).expect("test row fits");
        let stride = usize::try_from(frame.stride).expect("test stride fits");
        let height = usize::try_from(frame.height).expect("test height fits");
        let mut rgb = Vec::new();
        for y in 0..height {
            let start = y * stride;
            for pixel in frame.bgra[start..start + row_bytes].chunks_exact(4) {
                rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
            }
        }
        rgb
    }

    fn decode_test_png(png: &[u8]) -> (u32, u32, Vec<u8>) {
        assert_eq!(
            png.get(..PNG_SIGNATURE.len()),
            Some(PNG_SIGNATURE.as_slice())
        );
        let mut offset = PNG_SIGNATURE.len();
        let mut width = None;
        let mut height = None;
        let mut idat = Vec::new();
        let mut saw_iend = false;
        while offset < png.len() {
            let length_bytes: [u8; 4] = png[offset..offset + 4].try_into().unwrap();
            let length = usize::try_from(u32::from_be_bytes(length_bytes)).unwrap();
            let type_start = offset + 4;
            let data_start = type_start + 4;
            let data_end = data_start + length;
            let crc_end = data_end + 4;
            let chunk_type = &png[type_start..data_start];
            let data = &png[data_start..data_end];
            let expected_crc = u32::from_be_bytes(png[data_end..crc_end].try_into().unwrap());
            let mut crc = Crc::new();
            crc.update(chunk_type);
            crc.update(data);
            assert_eq!(crc.sum(), expected_crc);

            if chunk_type == b"IHDR" {
                assert_eq!(data.len(), 13);
                width = Some(u32::from_be_bytes(data[..4].try_into().unwrap()));
                height = Some(u32::from_be_bytes(data[4..8].try_into().unwrap()));
                assert_eq!(&data[8..], &[8, 2, 0, 0, 0]);
            } else if chunk_type == b"IDAT" {
                idat.extend_from_slice(data);
            } else if chunk_type == b"IEND" {
                assert!(data.is_empty());
                saw_iend = true;
            }
            offset = crc_end;
            if saw_iend {
                break;
            }
        }
        assert!(saw_iend);
        assert_eq!(offset, png.len());
        let width = width.expect("IHDR exists");
        let height = height.expect("IHDR exists");
        let row_bytes = usize::try_from(width).unwrap() * 3;
        let mut decoder = ZlibDecoder::new(idat.as_slice());
        let mut filtered = Vec::new();
        decoder.read_to_end(&mut filtered).unwrap();
        assert_eq!(
            filtered.len(),
            (row_bytes + 1) * usize::try_from(height).unwrap()
        );

        let mut decoded = Vec::with_capacity(row_bytes * usize::try_from(height).unwrap());
        let mut previous = vec![0; row_bytes];
        for row_index in 0..usize::try_from(height).unwrap() {
            let row_start = row_index * (row_bytes + 1);
            let filter = filtered[row_start];
            let row = &filtered[row_start + 1..row_start + row_bytes + 1];
            let mut current = Vec::with_capacity(row_bytes);
            for (index, filtered_byte) in row.iter().copied().enumerate() {
                let left = if index >= 3 {
                    current.get(index - 3).copied().unwrap_or(0)
                } else {
                    0
                };
                let above = previous.get(index).copied().unwrap_or(0);
                let above_left = if index >= 3 {
                    previous.get(index - 3).copied().unwrap_or(0)
                } else {
                    0
                };
                let predictor = match filter {
                    0 => 0,
                    1 => left,
                    2 => above,
                    3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
                    4 => test_paeth(left, above, above_left),
                    _ => panic!("unsupported PNG filter"),
                };
                current.push(filtered_byte.wrapping_add(predictor));
            }
            decoded.extend_from_slice(&current);
            previous = current;
        }
        (width, height, decoded)
    }

    fn test_paeth(left: u8, above: u8, above_left: u8) -> u8 {
        let left = i32::from(left);
        let above = i32::from(above);
        let above_left = i32::from(above_left);
        let estimate = left + above - above_left;
        let left_distance = (estimate - left).abs();
        let above_distance = (estimate - above).abs();
        let above_left_distance = (estimate - above_left).abs();
        if left_distance <= above_distance && left_distance <= above_left_distance {
            left as u8
        } else if above_distance <= above_left_distance {
            above as u8
        } else {
            above_left as u8
        }
    }

    #[test]
    fn pixel_check_uses_rgb_ignores_alpha_and_padding_and_handles_small_frames() {
        let black = raw_frame(2, 1, 8, &[(0, 0, 0, 0), (0, 0, 0, 255)]);
        assert_eq!(
            pixel_check(&black).unwrap(),
            PixelCheck {
                all_black: true,
                single_colour: true,
            }
        );

        let solid = raw_frame(2, 1, 8, &[(7, 17, 27, 0), (7, 17, 27, 255)]);
        assert_eq!(
            pixel_check(&solid).unwrap(),
            PixelCheck {
                all_black: false,
                single_colour: true,
            }
        );

        let one_pixel = raw_frame(1, 1, 4, &[(9, 19, 29, 3)]);
        assert_eq!(
            pixel_check(&one_pixel).unwrap(),
            PixelCheck {
                all_black: false,
                single_colour: true,
            }
        );

        let padded = raw_frame(1, 2, 8, &[(13, 23, 33, 0), (13, 23, 33, 200)]);
        assert_eq!(
            pixel_check(&padded).unwrap(),
            PixelCheck {
                all_black: false,
                single_colour: true,
            }
        );

        let different_pixel = raw_frame(2, 1, 8, &[(7, 17, 27, 1), (7, 17, 28, 1)]);
        assert_eq!(
            pixel_check(&different_pixel).unwrap(),
            PixelCheck {
                all_black: false,
                single_colour: false,
            }
        );
    }

    #[test]
    fn all_black_failure_takes_precedence_over_single_colour() {
        let copied = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Ok(raw_frame(1, 1, 4, &[(0, 0, 0, 99)])),
            captured_mono_ms: 4,
        };
        assert_eq!(
            finish_frame(copied).unwrap_err().reason,
            UnavailableReason::FrameAllBlack
        );
    }

    #[test]
    fn png_round_trips_varied_sizes_padding_alpha_and_crc() {
        let frames = [
            raw_frame(1, 1, 4, &[(71, 82, 93, 0)]),
            raw_frame(
                3,
                2,
                16,
                &[
                    (11, 21, 31, 0),
                    (12, 22, 32, 64),
                    (13, 23, 33, 255),
                    (14, 24, 34, 17),
                    (15, 25, 35, 128),
                    (16, 26, 36, 250),
                ],
            ),
            raw_frame(257, 129, 257 * 4, &[(1, 2, 3, 0), (20, 30, 40, 255)]),
        ];
        for frame in frames {
            let png = encode_png(&frame).unwrap();
            let (width, height, decoded) = decode_test_png(&png);
            assert_eq!((width, height), (frame.width, frame.height));
            assert_eq!(decoded, expected_rgb(&frame));
        }
    }

    #[test]
    fn encoder_accepts_5120_by_1440_and_rejects_dimension_and_raw_size_limits() {
        assert!(checked_frame_layout(5_120, 1_440, 5_120 * 4).is_ok());
        assert!(matches!(
            checked_frame_layout(16_385, 1, 16_385 * 4),
            Err(FrameFailure {
                reason: UnavailableReason::EncoderDimensionLimit,
                ..
            })
        ));
        assert!(matches!(
            checked_frame_layout(16_384, 8_193, 16_384 * 4),
            Err(FrameFailure {
                reason: UnavailableReason::EncoderDimensionLimit,
                ..
            })
        ));
    }

    // Only ordering, clock samples and failure handling are observable here. That nothing is
    // encoded or hashed between two copies holds by construction: `copy_frames` never calls
    // the pixel check, the encoder or the hasher, and no test can see such a call.
    #[test]
    fn copy_frames_preserve_order_times_failures_and_skew() {
        let source = FakeScreenSource::new(
            [
                Ok(raw_frame(1, 1, 4, &[(1, 2, 3, 4)])),
                Err(CopyError::new(CopyErrorKind::BitBltFailed, Some(-7))),
                Ok(raw_frame(1, 1, 4, &[(4, 5, 6, 7)])),
            ],
            None,
        );
        let requests = [
            CopyRequest {
                role: ArtifactRole::DotaMonitor,
                rect: rect(-1920, 0, 1, 1),
            },
            CopyRequest {
                role: ArtifactRole::KohborMonitor,
                rect: rect(0, 0, 1, 1),
            },
            CopyRequest {
                role: ArtifactRole::SharedMonitor,
                rect: rect(1920, 0, 1, 1),
            },
        ];
        let ticks = std::cell::Cell::new(0_usize);
        let clock_values = [10, 110, 120];
        let frames = copy_frames(&source, &requests, &|| {
            let index = ticks.get();
            ticks.set(index + 1);
            let tick = clock_values.get(index).copied().unwrap_or(u64::MAX);
            source.record_clock(tick);
            tick
        });
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].captured_mono_ms, 10);
        assert_eq!(frames[1].captured_mono_ms, 110);
        assert_eq!(frames[2].captured_mono_ms, 120);
        assert!(frames[0].result.is_ok());
        assert_eq!(
            frames[1].result.as_ref().err().map(|error| error.kind),
            Some(CopyErrorKind::BitBltFailed)
        );
        assert!(frames[2].result.is_ok());
        assert_eq!(monitor_skew_ms(&frames), Some(110));
        assert!(skew_exceeded(monitor_skew_ms(&frames), SKEW_LIMIT_MS));
        assert_eq!(
            source.events(),
            vec![
                FakeEvent::Copy(requests[0].rect.clone()),
                FakeEvent::Clock(10),
                FakeEvent::Copy(requests[1].rect.clone()),
                FakeEvent::Clock(110),
                FakeEvent::Copy(requests[2].rect.clone()),
                FakeEvent::Clock(120),
            ]
        );
    }

    #[test]
    fn skew_limit_is_strict_and_missing_skew_does_not_exceed() {
        assert_eq!(monitor_skew_ms(&[]), None);
        let one = [CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Err(CopyError::new(CopyErrorKind::BitBltFailed, None)),
            captured_mono_ms: 8,
        }];
        assert_eq!(monitor_skew_ms(&one), None);
        assert!(!skew_exceeded(Some(100), 100));
        assert!(skew_exceeded(Some(101), 100));
        assert!(!skew_exceeded(None, 100));
    }

    #[test]
    fn finish_frame_hashes_png_and_builds_a_valid_model_artifact() {
        let mut value: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/set-two-monitor-idle-board.json")).unwrap();
        value.as_object_mut().unwrap().remove("$comment");
        let captured_mono_ms = value["mono_ms"].as_u64().unwrap();
        let copied = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Ok(raw_frame(2, 1, 8, &[(70, 80, 90, 0), (71, 81, 91, 255)])),
            captured_mono_ms,
        };
        let encoded = finish_frame(copied).unwrap();
        assert_eq!(encoded.byte_size, u64::try_from(encoded.png.len()).unwrap());
        assert_eq!(
            encoded.sha256,
            format!("{:x}", Sha256::digest(&encoded.png))
        );
        assert_eq!((encoded.pixel_width, encoded.pixel_height), (2, 1));
        assert_eq!(encoded.captured_mono_ms, captured_mono_ms);
        assert_eq!(
            encoded.pixel_check,
            PixelCheck {
                all_black: false,
                single_colour: false,
            }
        );

        let artifacts = value
            .get_mut("artifacts")
            .and_then(serde_json::Value::as_array_mut)
            .unwrap();
        let artifact_value = artifacts.first().cloned().unwrap();
        let base_artifact: ArtifactRecord = serde_json::from_value(artifact_value).unwrap();
        let produced_artifact = ArtifactRecord {
            byte_size: encoded.byte_size,
            sha256: encoded.sha256,
            pixel_width: encoded.pixel_width,
            pixel_height: encoded.pixel_height,
            captured_mono_ms: encoded.captured_mono_ms,
            pixel_check: encoded.pixel_check,
            ..base_artifact
        };
        artifacts[0] = serde_json::to_value(produced_artifact).unwrap();
        let record: super::super::model::SetRecord = serde_json::from_value(value).unwrap();
        record.validate().unwrap();
        assert_eq!(record.artifacts[0].method, ArtifactMethod::GdiBitblt);
    }

    #[test]
    fn finish_frame_maps_copy_pixel_dimension_and_encode_failures_to_closed_reasons() {
        let failed_copy = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Err(CopyError::new(CopyErrorKind::BitBltFailed, Some(-9))),
            captured_mono_ms: 1,
        };
        assert_eq!(
            finish_frame(failed_copy).unwrap_err().reason,
            UnavailableReason::ScreenCopyFailed
        );

        let dimension_copy = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Err(CopyError::new(CopyErrorKind::DimensionLimit, None)),
            captured_mono_ms: 1,
        };
        assert_eq!(
            finish_frame(dimension_copy).unwrap_err().reason,
            UnavailableReason::EncoderDimensionLimit
        );

        let black = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Ok(raw_frame(1, 1, 4, &[(0, 0, 0, 1)])),
            captured_mono_ms: 2,
        };
        assert_eq!(
            finish_frame(black).unwrap_err().reason,
            UnavailableReason::FrameAllBlack
        );

        let single = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Ok(raw_frame(2, 1, 8, &[(3, 4, 5, 0), (3, 4, 5, 255)])),
            captured_mono_ms: 3,
        };
        assert_eq!(
            finish_frame(single).unwrap_err().reason,
            UnavailableReason::FrameSingleColour
        );

        let oversized = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Ok(RawFrame {
                width: MAX_SIDE + 1,
                height: 1,
                stride: (MAX_SIDE + 1) * 4,
                bgra: Vec::new(),
            }),
            captured_mono_ms: 4,
        };
        assert_eq!(
            finish_frame(oversized).unwrap_err().reason,
            UnavailableReason::EncoderDimensionLimit
        );

        let encode_failure = CopiedFrame {
            role: ArtifactRole::DotaMonitor,
            result: Ok(raw_frame(2, 1, 8, &[(3, 4, 5, 1), (8, 9, 10, 2)])),
            captured_mono_ms: 5,
        };
        let failure =
            finish_frame_with_encoder(encode_failure, |_| Err(EncodeError::CompressionFailed))
                .unwrap_err();
        assert_eq!(failure.reason, UnavailableReason::EncodeFailed);
    }

    #[test]
    fn fullscreen_policy_skips_only_an_exact_true_hint() {
        for fullscreen in [Some(true), Some(false), None] {
            let source = FakeScreenSource::new([], fullscreen);
            assert_eq!(
                dota_monitor_skip_reason(&source),
                if fullscreen == Some(true) {
                    Some(UnavailableReason::DotaExclusiveFullscreen)
                } else {
                    None
                }
            );
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "owner runs this read-only GDI smoke check on the target Windows machine"]
    fn gdi_smoke_copies_a_small_rect() {
        let source = GdiScreenSource;
        let frame = source
            .copy_rect(&rect(0, 0, 64, 64))
            .expect("GDI should copy a small screen rectangle");
        assert_eq!(frame.width, 64);
        assert_eq!(frame.height, 64);
        assert_eq!(frame.stride, 256);
    }
}
