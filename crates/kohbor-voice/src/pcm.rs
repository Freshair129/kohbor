//! VOICE-004 bounded transient PCM capture behind a device trait.

use crate::Millis;

/// VOICE-004: PCM bounded to 480000 bytes.
pub const MAX_PCM_BYTES: usize = 480_000;
/// VOICE-004: mono 16 kHz i16.
pub const SAMPLE_RATE_HZ: u32 = 16_000;
pub const MAX_SAMPLES: usize = MAX_PCM_BYTES / 2;
/// VOICE-004: 2 s open timeout.
pub const OPEN_TIMEOUT_MS: Millis = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenPoll {
    Pending,
    Ready,
    Missing,
    Denied,
}

pub trait CaptureDevice {
    fn poll_open(&mut self) -> OpenPoll;
    /// Copy available samples into `out`; return the count.
    fn read(&mut self, out: &mut [i16]) -> usize;
    /// Release the stream. Must be idempotent.
    fn close(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureError {
    OpenTimeout,
    DeviceMissing,
    PermissionDenied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureState {
    Opening,
    Capturing,
    /// Buffer reached the byte bound; further samples are dropped.
    Full,
    Closed,
}

pub struct PcmCapture<D: CaptureDevice> {
    device: D,
    samples: Vec<i16>,
    started: Millis,
    state: CaptureState,
    failure: Option<CaptureError>,
}

/// Owned PCM handed to decoding. Zeroed on drop.
pub struct PcmHandoff {
    samples: Vec<i16>,
}

impl PcmHandoff {
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    pub fn len_bytes(&self) -> usize {
        self.samples.len() * 2
    }

    /// Overwrite every sample with zero now (length unchanged). Also done on drop.
    pub fn zeroize(&mut self) {
        zero(&mut self.samples);
    }

    pub fn is_zeroed(&self) -> bool {
        self.samples.iter().all(|&s| s == 0)
    }
}

/// Never prints sample data (VOICE-005: no raw speech in logs).
impl std::fmt::Debug for PcmHandoff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PcmHandoff")
            .field("len_bytes", &self.len_bytes())
            .field("samples", &"<redacted>")
            .finish()
    }
}

/// Overwrite with zeros in a way the optimizer may not elide.
fn zero(buf: &mut [i16]) {
    for v in buf.iter_mut() {
        // SAFETY: `v` is a valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(v, 0) };
    }
}

impl Drop for PcmHandoff {
    fn drop(&mut self) {
        zero(&mut self.samples);
    }
}

impl<D: CaptureDevice> PcmCapture<D> {
    pub fn new(device: D, now: Millis) -> Self {
        Self {
            device,
            samples: Vec::new(),
            started: now,
            state: CaptureState::Opening,
            failure: None,
        }
    }

    pub fn state(&self) -> CaptureState {
        self.state
    }

    pub fn len_bytes(&self) -> usize {
        self.samples.len() * 2
    }

    fn close(&mut self) {
        self.device.close();
        zero(&mut self.samples);
        self.samples.clear();
        self.state = CaptureState::Closed;
    }

    fn fail(&mut self, e: CaptureError) -> Result<CaptureState, CaptureError> {
        self.close();
        self.failure = Some(e);
        Err(e)
    }

    pub fn poll_open(&mut self, now: Millis) -> Result<CaptureState, CaptureError> {
        if let Some(e) = self.failure {
            return Err(e);
        }
        if self.state != CaptureState::Opening {
            return Ok(self.state);
        }
        match self.device.poll_open() {
            OpenPoll::Ready => {
                self.state = CaptureState::Capturing;
                Ok(self.state)
            }
            OpenPoll::Missing => self.fail(CaptureError::DeviceMissing),
            OpenPoll::Denied => self.fail(CaptureError::PermissionDenied),
            OpenPoll::Pending if now.saturating_sub(self.started) >= OPEN_TIMEOUT_MS => {
                self.fail(CaptureError::OpenTimeout)
            }
            OpenPoll::Pending => Ok(self.state),
        }
    }

    pub fn pump(&mut self) -> CaptureState {
        if self.state != CaptureState::Capturing {
            return self.state;
        }
        let mut chunk = [0i16; 1024];
        loop {
            let n = self.device.read(&mut chunk).min(chunk.len());
            if n == 0 {
                break;
            }
            let room = MAX_SAMPLES - self.samples.len();
            let take = n.min(room);
            self.samples.extend_from_slice(&chunk[..take]);
            zero(&mut chunk[..n]);
            if self.samples.len() == MAX_SAMPLES {
                self.state = CaptureState::Full;
                break;
            }
        }
        self.state
    }

    /// End capture (PTT release): close the stream and hand the PCM over.
    pub fn finish(&mut self) -> PcmHandoff {
        self.device.close();
        self.state = CaptureState::Closed;
        PcmHandoff {
            samples: std::mem::take(&mut self.samples),
        }
    }

    /// Cancelled turn: close the stream and zero the buffer.
    pub fn cancel(&mut self) {
        self.close();
    }
}

impl<D: CaptureDevice> Drop for PcmCapture<D> {
    fn drop(&mut self) {
        self.close();
    }
}
