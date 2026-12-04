//! Pure core of the microphone capture (VOICE-001/004): format conversion to mono 16 kHz i16,
//! the 480000-byte bound, the hand-off mailbox between the capture thread and the reader, and
//! the mapping of open failures. No Windows API, no device, no clock: everything here is tested
//! with synthetic sample buffers. Nothing here prints, stores or names audio or devices.

use std::sync::Mutex;

/// VOICE-004: output rate.
pub const TARGET_RATE_HZ: u32 = 16_000;
/// VOICE-004: PCM bounded to 480000 bytes.
pub const MAX_CAPTURE_BYTES: usize = 480_000;
pub const MAX_CAPTURE_SAMPLES: usize = MAX_CAPTURE_BYTES / 2;
/// Largest channel count accepted from a mix format.
pub const MAX_CHANNELS: u16 = 32;
/// Largest input rate accepted from a mix format.
pub const MAX_INPUT_RATE_HZ: u32 = 768_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    F32,
    I16,
}

impl SampleFormat {
    pub fn bytes_per_sample(self) -> usize {
        match self {
            Self::F32 => 4,
            Self::I16 => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub format: SampleFormat,
}

/// A device format this module cannot convert. Carries no data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    SampleRate,
    Channels,
}

/// Why opening failed, closed. Format problems count as `Missing`: no usable device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenFailure {
    Missing,
    Denied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenState {
    Pending,
    Ready,
    Missing,
    Denied,
}

/// Clamp and round a float sample to i16. NaN is silence.
pub fn f32_to_i16(x: f32) -> i16 {
    if x.is_nan() {
        return 0;
    }
    (x * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16
}

pub fn i16_to_f32(x: i16) -> f32 {
    f32::from(x) / 32_768.0
}

/// Map a Windows HRESULT from enumerating, activating or initializing the default capture
/// endpoint. Only access denied is a permission error; everything else means no usable device.
pub fn classify_open_error(hresult: i32) -> OpenFailure {
    // E_ACCESSDENIED (HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)).
    if hresult as u32 == 0x8007_0005 {
        OpenFailure::Denied
    } else {
        OpenFailure::Missing
    }
}

/// Overwrite with zeros in a way the optimizer may not elide.
pub fn zero_i16(buf: &mut [i16]) {
    for v in buf.iter_mut() {
        // SAFETY: `v` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(v, 0) };
    }
}

pub fn zero_f32(buf: &mut [f32]) {
    for v in buf.iter_mut() {
        // SAFETY: as above.
        unsafe { std::ptr::write_volatile(v, 0.0) };
    }
}

pub fn zero_u8(buf: &mut [u8]) {
    for v in buf.iter_mut() {
        // SAFETY: as above.
        unsafe { std::ptr::write_volatile(v, 0) };
    }
}

/// Streaming downmix (mean of channels) and box-filter resample to mono 16 kHz i16. Stateful
/// across packets so chunking never changes the result.
pub struct Converter {
    format: InputFormat,
    ratio: f64,
    acc: f64,
    filled: f64,
}

impl Converter {
    pub fn new(format: InputFormat) -> Result<Self, FormatError> {
        if format.sample_rate == 0 || format.sample_rate > MAX_INPUT_RATE_HZ {
            return Err(FormatError::SampleRate);
        }
        if format.channels == 0 || format.channels > MAX_CHANNELS {
            return Err(FormatError::Channels);
        }
        Ok(Self {
            format,
            ratio: f64::from(format.sample_rate) / f64::from(TARGET_RATE_HZ),
            acc: 0.0,
            filled: 0.0,
        })
    }

    /// Feed one mono input sample; emits an output sample at each box boundary.
    fn push_mono(&mut self, x: f32, out: &mut Vec<i16>) {
        let x = if x.is_nan() { 0.0 } else { x.clamp(-8.0, 8.0) };
        let x = f64::from(x);
        let mut remaining = 1.0f64;
        while remaining > 1e-12 {
            let take = (self.ratio - self.filled).min(remaining);
            self.acc += x * take;
            self.filled += take;
            remaining -= take;
            if self.filled >= self.ratio - 1e-9 {
                out.push(f32_to_i16((self.acc / self.ratio) as f32));
                self.acc = 0.0;
                self.filled = 0.0;
            }
        }
    }

    pub fn format(&self) -> InputFormat {
        self.format
    }

    /// Interleaved little-endian samples as delivered by the device. Whole frames only: bytes
    /// of a trailing partial frame are ignored.
    pub fn push_bytes(&mut self, bytes: &[u8], out: &mut Vec<i16>) {
        let channels = usize::from(self.format.channels);
        let width = self.format.format.bytes_per_sample();
        for frame in bytes.chunks_exact(channels * width) {
            let mut sum = 0.0f32;
            for sample in frame.chunks_exact(width) {
                sum += match self.format.format {
                    SampleFormat::F32 => {
                        f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]])
                    }
                    SampleFormat::I16 => i16_to_f32(i16::from_le_bytes([sample[0], sample[1]])),
                };
            }
            self.push_mono(sum / f32::from(self.format.channels), out);
        }
    }

    /// Interleaved f32 frames. A trailing partial frame is ignored.
    pub fn push_f32(&mut self, interleaved: &[f32], out: &mut Vec<i16>) {
        let channels = usize::from(self.format.channels);
        for frame in interleaved.chunks_exact(channels) {
            let sum: f32 = frame
                .iter()
                .map(|&v| if v.is_nan() { 0.0 } else { v })
                .sum();
            self.push_mono(sum / f32::from(self.format.channels), out);
        }
    }

    /// Interleaved i16 frames. A trailing partial frame is ignored.
    pub fn push_i16(&mut self, interleaved: &[i16], out: &mut Vec<i16>) {
        let channels = usize::from(self.format.channels);
        for frame in interleaved.chunks_exact(channels) {
            let sum: f32 = frame.iter().map(|&v| i16_to_f32(v)).sum();
            self.push_mono(sum / f32::from(self.format.channels), out);
        }
    }
}

/// Never prints state derived from audio.
impl std::fmt::Debug for Converter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Converter")
            .field("state", &"<redacted>")
            .finish()
    }
}

/// Pending mono 16 kHz samples, never more than [`MAX_CAPTURE_SAMPLES`]. Zeroed on drop.
pub struct BoundedPcm {
    samples: Vec<i16>,
    head: usize,
}

impl Default for BoundedPcm {
    fn default() -> Self {
        Self::new()
    }
}

impl BoundedPcm {
    /// Reserves the whole bound once so no reallocation leaves unzeroed copies behind.
    pub fn new() -> Self {
        Self {
            samples: Vec::with_capacity(MAX_CAPTURE_SAMPLES),
            head: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.samples.len() - self.head
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Append up to the bound; returns how many samples were kept (the rest is dropped).
    pub fn push(&mut self, samples: &[i16]) -> usize {
        let take = samples.len().min(MAX_CAPTURE_SAMPLES - self.len());
        if take == 0 {
            return 0;
        }
        if self.samples.len() + take > MAX_CAPTURE_SAMPLES {
            // Compact in place; the vacated tail is zeroed before it is reused.
            let n = self.len();
            self.samples.copy_within(self.head.., 0);
            zero_i16(&mut self.samples[n..]);
            self.samples.truncate(n);
            self.head = 0;
        }
        self.samples.extend_from_slice(&samples[..take]);
        take
    }

    /// Move pending samples into `out` (oldest first); consumed samples are zeroed here.
    pub fn read(&mut self, out: &mut [i16]) -> usize {
        let n = out.len().min(self.len());
        out[..n].copy_from_slice(&self.samples[self.head..self.head + n]);
        zero_i16(&mut self.samples[self.head..self.head + n]);
        self.head += n;
        if self.head == self.samples.len() {
            self.samples.clear();
            self.head = 0;
        }
        n
    }

    pub fn zeroize(&mut self) {
        zero_i16(&mut self.samples);
        self.samples.clear();
        self.head = 0;
    }

    #[cfg(test)]
    fn raw_is_zero(&self) -> bool {
        self.samples.iter().all(|&s| s == 0)
    }
}

impl std::fmt::Debug for BoundedPcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BoundedPcm")
            .field("len_bytes", &(self.len() * 2))
            .field("samples", &"<redacted>")
            .finish()
    }
}

impl Drop for BoundedPcm {
    fn drop(&mut self) {
        zero_i16(&mut self.samples);
    }
}

struct Inner {
    state: OpenState,
    stopped: bool,
    pcm: BoundedPcm,
}

/// Hand-off between the capture thread (writer) and the reader (the voice worker).
pub struct CaptureMailbox {
    inner: Mutex<Inner>,
}

impl Default for CaptureMailbox {
    fn default() -> Self {
        Self::new()
    }
}

impl CaptureMailbox {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                state: OpenState::Pending,
                stopped: false,
                pcm: BoundedPcm::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Leave `Pending` once. Later calls and calls after `stop` are ignored.
    pub fn set_open(&self, state: OpenState) {
        let mut inner = self.lock();
        if !inner.stopped && inner.state == OpenState::Pending {
            inner.state = state;
        }
    }

    pub fn state(&self) -> OpenState {
        self.lock().state
    }

    /// Accept samples only while ready and not stopped. Returns how many were kept.
    pub fn push(&self, samples: &[i16]) -> usize {
        let mut inner = self.lock();
        if inner.stopped || inner.state != OpenState::Ready {
            return 0;
        }
        inner.pcm.push(samples)
    }

    pub fn read(&self, out: &mut [i16]) -> usize {
        let mut inner = self.lock();
        if inner.stopped {
            return 0;
        }
        inner.pcm.read(out)
    }

    /// Release: zero and drop everything pending, refuse all later pushes. Idempotent.
    pub fn stop(&self) {
        let mut inner = self.lock();
        inner.stopped = true;
        inner.pcm.zeroize();
    }

    pub fn is_stopped(&self) -> bool {
        self.lock().stopped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(rate: u32, channels: u16, format: SampleFormat) -> InputFormat {
        InputFormat {
            sample_rate: rate,
            channels,
            format,
        }
    }

    fn conv(rate: u32, channels: u16, format: SampleFormat) -> Converter {
        Converter::new(fmt(rate, channels, format)).unwrap()
    }

    fn f32_bytes(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    fn i16_bytes(v: &[i16]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    fn near(a: i16, b: i16, tol: i16) -> bool {
        (a as i32 - b as i32).abs() <= tol as i32
    }

    // ---- sample conversion ----

    #[test]
    fn f32_to_i16_maps_range_and_clips() {
        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(0.5), 16_384);
        assert_eq!(f32_to_i16(1.0), 32_767);
        assert_eq!(f32_to_i16(-1.0), -32_768);
        assert_eq!(f32_to_i16(3.7), 32_767);
        assert_eq!(f32_to_i16(-9.0), -32_768);
        assert_eq!(f32_to_i16(f32::INFINITY), 32_767);
        assert_eq!(f32_to_i16(f32::NEG_INFINITY), -32_768);
        assert_eq!(f32_to_i16(f32::NAN), 0);
    }

    #[test]
    fn i16_to_f32_roundtrips_every_value() {
        for v in [i16::MIN, -12_345, -1, 0, 1, 777, i16::MAX] {
            assert_eq!(f32_to_i16(i16_to_f32(v)), v, "{v}");
        }
        assert!(i16_to_f32(i16::MAX) <= 1.0);
        assert_eq!(i16_to_f32(i16::MIN), -1.0);
    }

    // ---- format validation ----

    #[test]
    fn invalid_formats_are_refused() {
        assert_eq!(
            Converter::new(fmt(0, 2, SampleFormat::F32)).unwrap_err(),
            FormatError::SampleRate
        );
        assert_eq!(
            Converter::new(fmt(48_000, 0, SampleFormat::F32)).unwrap_err(),
            FormatError::Channels
        );
        assert_eq!(
            Converter::new(fmt(48_000, MAX_CHANNELS + 1, SampleFormat::I16)).unwrap_err(),
            FormatError::Channels
        );
        assert_eq!(
            Converter::new(fmt(4_000_000, 2, SampleFormat::I16)).unwrap_err(),
            FormatError::SampleRate
        );
        assert!(Converter::new(fmt(48_000, MAX_CHANNELS, SampleFormat::I16)).is_ok());
    }

    // ---- conversion to mono 16 kHz ----

    #[test]
    fn stereo_f32_48k_becomes_mono_16k_and_keeps_level() {
        let mut c = conv(48_000, 2, SampleFormat::F32);
        let input = vec![0.5f32; 480 * 2];
        let mut out = Vec::new();
        c.push_f32(&input, &mut out);
        assert_eq!(out.len(), 160);
        assert!(out.iter().all(|&s| near(s, 16_384, 1)), "{:?}", &out[..4]);
    }

    #[test]
    fn stereo_i16_44100_gives_about_sixteen_thousand_samples_per_second() {
        let mut c = conv(44_100, 2, SampleFormat::I16);
        let input = vec![8_000i16; 44_100 * 2];
        let mut out = Vec::new();
        c.push_i16(&input, &mut out);
        assert!((15_999..=16_000).contains(&out.len()), "{}", out.len());
        assert!(out.iter().all(|&s| near(s, 8_000, 1)));
    }

    #[test]
    fn stereo_i16_48k_via_bytes_matches_direct_path() {
        let frames: Vec<i16> = (0..960).map(|i| ((i * 37) % 2000 - 1000) as i16).collect();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        conv(48_000, 2, SampleFormat::I16).push_i16(&frames, &mut a);
        conv(48_000, 2, SampleFormat::I16).push_bytes(&i16_bytes(&frames), &mut b);
        assert_eq!(a.len(), 160);
        assert_eq!(a, b);
    }

    #[test]
    fn f32_bytes_are_little_endian() {
        let mut out = Vec::new();
        conv(16_000, 1, SampleFormat::F32).push_bytes(&f32_bytes(&[0.25, -0.25]), &mut out);
        assert_eq!(out, vec![8_192, -8_192]);
    }

    #[test]
    fn channels_are_averaged() {
        let mut out = Vec::new();
        conv(16_000, 2, SampleFormat::F32).push_f32(&[1.0, -1.0, 1.0, 0.0], &mut out);
        assert_eq!(out.len(), 2);
        assert!(near(out[0], 0, 1));
        assert!(near(out[1], 16_384, 1));
    }

    #[test]
    fn sixteen_k_mono_passes_through() {
        let input: Vec<i16> = (0..100).map(|i| (i * 100) as i16).collect();
        let mut out = Vec::new();
        conv(16_000, 1, SampleFormat::I16).push_i16(&input, &mut out);
        assert_eq!(out, input);
    }

    #[test]
    fn empty_input_gives_empty_output() {
        let mut c = conv(48_000, 2, SampleFormat::F32);
        let mut out = Vec::new();
        c.push_bytes(&[], &mut out);
        c.push_f32(&[], &mut out);
        c.push_i16(&[], &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn partial_trailing_frame_is_ignored() {
        // Stereo i16 is 4 bytes per frame: 7 bytes is one frame plus 3 stray bytes.
        let mut out = Vec::new();
        conv(16_000, 2, SampleFormat::I16).push_bytes(&i16_bytes(&[100, 300, 5, 6])[..7], &mut out);
        assert_eq!(out, vec![200]);
        // Stereo f32: 8 bytes per frame; 5 bytes is no frame at all.
        let mut out = Vec::new();
        conv(16_000, 2, SampleFormat::F32).push_bytes(&[0u8; 5], &mut out);
        assert!(out.is_empty());
        // Interleaved slice with an odd sample count drops the lone sample.
        let mut out = Vec::new();
        conv(16_000, 2, SampleFormat::I16).push_i16(&[10, 20, 30], &mut out);
        assert_eq!(out, vec![15]);
    }

    #[test]
    fn odd_frame_counts_carry_over_between_packets() {
        // 481 mono frames at 48 kHz: 160 outputs, one frame carried.
        let mut c = conv(48_000, 1, SampleFormat::F32);
        let mut out = Vec::new();
        c.push_f32(&vec![0.25; 481], &mut out);
        assert_eq!(out.len(), 160);
        c.push_f32(&[0.25, 0.25], &mut out);
        assert_eq!(out.len(), 161);
        assert!(out.iter().all(|&s| near(s, 8_192, 1)));
    }

    #[test]
    fn chunking_never_changes_the_result() {
        let signal: Vec<f32> = (0..4410 * 2)
            .map(|i| ((i as f32) * 0.013).sin() * 0.7)
            .collect();
        let mut whole = Vec::new();
        conv(44_100, 2, SampleFormat::F32).push_f32(&signal, &mut whole);
        for chunk_frames in [1usize, 3, 7, 441, 1000] {
            let mut c = conv(44_100, 2, SampleFormat::F32);
            let mut parts = Vec::new();
            for chunk in signal.chunks(chunk_frames * 2) {
                c.push_f32(chunk, &mut parts);
            }
            assert_eq!(parts, whole, "chunk of {chunk_frames} frames");
        }
    }

    #[test]
    fn clipping_saturates_instead_of_wrapping() {
        let mut out = Vec::new();
        conv(16_000, 2, SampleFormat::F32).push_f32(&[2.0, 2.0, -2.0, -2.0, 1.5, 0.5], &mut out);
        assert_eq!(out, vec![32_767, -32_768, 32_767]);
    }

    #[test]
    fn nan_and_infinite_samples_do_not_poison_later_output() {
        let mut c = conv(16_000, 1, SampleFormat::F32);
        let mut out = Vec::new();
        c.push_f32(&[f32::NAN, 0.5, f32::INFINITY, 0.5], &mut out);
        assert_eq!(out, vec![0, 16_384, 32_767, 16_384]);
    }

    #[test]
    fn a_one_khz_tone_keeps_its_energy() {
        let rate = 48_000.0f32;
        let tone: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 1_000.0 * i as f32 / rate).sin() * 0.5)
            .collect();
        let mut out = Vec::new();
        conv(48_000, 1, SampleFormat::F32).push_f32(&tone, &mut out);
        let rms = (out.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        let expected = 0.5 / 2f64.sqrt() * 32_768.0;
        assert!(
            (rms / expected - 1.0).abs() < 0.1,
            "rms {rms} vs {expected}"
        );
    }

    #[test]
    fn a_tone_above_the_new_nyquist_is_attenuated_not_folded_loudly() {
        // 15 kHz at 48 kHz is above 8 kHz: the box filter must not pass it at full level.
        let tone: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 15_000.0 * i as f32 / 48_000.0).sin() * 0.5)
            .collect();
        let mut out = Vec::new();
        conv(48_000, 1, SampleFormat::F32).push_f32(&tone, &mut out);
        let rms = (out.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt();
        assert!(rms < 0.1 * 16_384.0, "rms {rms}");
    }

    #[test]
    fn sixteen_seconds_fit_the_bound_exactly() {
        let mut c = conv(48_000, 2, SampleFormat::F32);
        let mut pcm = BoundedPcm::new();
        let second = vec![0.1f32; 48_000 * 2];
        let mut out = Vec::new();
        for _ in 0..16 {
            out.clear();
            c.push_f32(&second, &mut out);
            pcm.push(&out);
        }
        assert_eq!(pcm.len(), MAX_CAPTURE_SAMPLES);
        assert_eq!(pcm.len() * 2, MAX_CAPTURE_BYTES);
    }

    // ---- bounded buffer ----

    #[test]
    fn bounded_pcm_keeps_order_and_drops_beyond_the_cap() {
        let mut pcm = BoundedPcm::new();
        assert_eq!(
            pcm.push(&vec![1; MAX_CAPTURE_SAMPLES - 2]),
            MAX_CAPTURE_SAMPLES - 2
        );
        assert_eq!(pcm.push(&[2, 3, 4, 5]), 2);
        assert_eq!(pcm.push(&[6]), 0);
        assert_eq!(pcm.len(), MAX_CAPTURE_SAMPLES);
        let mut head = vec![0i16; MAX_CAPTURE_SAMPLES - 2];
        assert_eq!(pcm.read(&mut head), MAX_CAPTURE_SAMPLES - 2);
        assert!(head.iter().all(|&s| s == 1));
        let mut tail = [0i16; 8];
        assert_eq!(pcm.read(&mut tail), 2);
        assert_eq!(&tail[..2], &[2, 3]);
        assert!(pcm.is_empty());
        // Room again after reading.
        assert_eq!(pcm.push(&[9, 9]), 2);
    }

    #[test]
    fn bounded_pcm_zeroes_what_was_read_and_what_is_released() {
        let mut pcm = BoundedPcm::new();
        pcm.push(&[31_337; 64]);
        let mut out = [0i16; 32];
        assert_eq!(pcm.read(&mut out), 32);
        assert_eq!(pcm.len(), 32);
        pcm.zeroize();
        assert!(pcm.is_empty());
        assert!(pcm.raw_is_zero());
        assert_eq!(pcm.read(&mut out), 0);
    }

    #[test]
    fn debug_output_never_shows_samples() {
        let mut pcm = BoundedPcm::new();
        pcm.push(&[31_337; 8]);
        let text = format!("{pcm:?}");
        assert!(
            !text.contains("31337") && text.contains("redacted"),
            "{text}"
        );
        let mut c = conv(48_000, 2, SampleFormat::F32);
        let mut out = Vec::new();
        c.push_f32(&[0.31337; 12], &mut out);
        let text = format!("{c:?}");
        assert!(
            !text.contains("0.31") && text.contains("redacted"),
            "{text}"
        );
    }

    // ---- mailbox ----

    #[test]
    fn mailbox_refuses_samples_until_ready() {
        let m = CaptureMailbox::new();
        assert_eq!(m.state(), OpenState::Pending);
        assert_eq!(m.push(&[1, 2, 3]), 0);
        m.set_open(OpenState::Ready);
        assert_eq!(m.state(), OpenState::Ready);
        assert_eq!(m.push(&[1, 2, 3]), 3);
        let mut out = [0i16; 8];
        assert_eq!(m.read(&mut out), 3);
        assert_eq!(&out[..3], &[1, 2, 3]);
    }

    #[test]
    fn mailbox_state_leaves_pending_only_once() {
        let m = CaptureMailbox::new();
        m.set_open(OpenState::Denied);
        m.set_open(OpenState::Ready);
        assert_eq!(m.state(), OpenState::Denied);
        assert_eq!(m.push(&[1]), 0);
        m.set_open(OpenState::Pending);
        assert_eq!(m.state(), OpenState::Denied);
    }

    #[test]
    fn mailbox_stop_drops_pending_audio_and_refuses_more() {
        let m = CaptureMailbox::new();
        m.set_open(OpenState::Ready);
        m.push(&[7; 100]);
        assert!(!m.is_stopped());
        m.stop();
        assert!(m.is_stopped());
        let mut out = [1i16; 16];
        assert_eq!(m.read(&mut out), 0);
        assert_eq!(m.push(&[7; 10]), 0);
        m.stop();
        assert_eq!(m.read(&mut out), 0);
    }

    #[test]
    fn mailbox_ignores_an_open_result_that_arrives_after_stop() {
        let m = CaptureMailbox::new();
        m.stop();
        m.set_open(OpenState::Ready);
        assert_eq!(m.push(&[1]), 0);
        assert_ne!(m.state(), OpenState::Ready);
    }

    // ---- error mapping ----

    #[test]
    fn only_access_denied_is_a_permission_error() {
        assert_eq!(
            classify_open_error(0x8007_0005u32 as i32),
            OpenFailure::Denied
        );
        for code in [
            0x8007_0490u32, // E_NOTFOUND: no endpoint
            0x8889_0004,    // AUDCLNT_E_DEVICE_INVALIDATED: unplugged
            0x8889_0008,    // AUDCLNT_E_UNSUPPORTED_FORMAT
            0x8889_000A,    // AUDCLNT_E_DEVICE_IN_USE
            0x8000_4005,    // E_FAIL
            0,
        ] {
            assert_eq!(
                classify_open_error(code as i32),
                OpenFailure::Missing,
                "{code:#x}"
            );
        }
    }
}
