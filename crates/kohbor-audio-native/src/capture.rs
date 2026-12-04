//! Microphone capture on WASAPI (VOICE-001/004). This is the only module that calls the
//! Windows audio API for capture; every decision that can be tested without a device lives in
//! [`crate::capture_core`].
//!
//! Privacy rules, enforced here and in the host:
//! - Nothing is opened until [`MicCapture::start`] is called, and the host calls it only from
//!   the pipeline's device opener after a consented push-to-talk press.
//! - Default console capture endpoint, shared mode, event driven. No device name, endpoint id
//!   or sample is logged, formatted or stored; nothing is written to disk.
//! - The stream stops within one 20 ms wait after [`MicCapture::close`], and the buffer is
//!   zeroed.
//!
//! The device path is compile-checked only in tests: no test opens a real microphone.

use crate::capture_core::{
    classify_open_error, zero_i16, zero_u8, CaptureMailbox, Converter, InputFormat, OpenFailure,
    OpenState, SampleFormat,
};
use std::sync::Arc;
use std::thread::JoinHandle;
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WasapiError};

/// How long the capture thread waits for device data before it re-checks the stop flag.
const WAIT_MS: u32 = 20;

/// Handle to one capture session. Create it only when a consented turn needs the microphone.
pub struct MicCapture {
    mailbox: Arc<CaptureMailbox>,
    thread: Option<JoinHandle<()>>,
}

impl MicCapture {
    /// Start opening the default input device on a dedicated thread. Returns at once; poll
    /// [`MicCapture::poll_open`]. A failed thread spawn reports `Missing`.
    pub fn start() -> Self {
        let mailbox = Arc::new(CaptureMailbox::new());
        let worker = Arc::clone(&mailbox);
        let thread = std::thread::Builder::new()
            .name("kohbor-mic".into())
            .spawn(move || run(&worker))
            .ok();
        if thread.is_none() {
            mailbox.set_open(OpenState::Missing);
        }
        Self { mailbox, thread }
    }

    pub fn poll_open(&self) -> OpenState {
        self.mailbox.state()
    }

    /// Copy mono 16 kHz samples that arrived since the last call.
    pub fn read(&self, out: &mut [i16]) -> usize {
        self.mailbox.read(out)
    }

    /// Stop the stream and zero what is pending. Idempotent. Does not wait for a thread that is
    /// still blocked inside the operating system's open call: that thread sees the stop flag
    /// the moment the call returns and releases the device at once.
    pub fn close(&mut self) {
        self.mailbox.stop();
        if let Some(thread) = self.thread.take() {
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

impl Drop for MicCapture {
    fn drop(&mut self) {
        self.close();
    }
}

impl std::fmt::Debug for MicCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MicCapture")
            .field("device", &"<redacted>")
            .finish()
    }
}

struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        wasapi::deinitialize();
    }
}

fn hresult_of(error: &WasapiError) -> i32 {
    match error {
        WasapiError::Windows(inner) => inner.code().0,
        _ => 0,
    }
}

fn fail(error: &WasapiError) -> OpenFailure {
    classify_open_error(hresult_of(error))
}

fn run(mailbox: &CaptureMailbox) {
    if wasapi::initialize_mta().is_err() {
        mailbox.set_open(OpenState::Missing);
        return;
    }
    let _com = ComGuard;
    match open_stream(mailbox) {
        Ok(()) => {}
        Err(OpenFailure::Missing) => mailbox.set_open(OpenState::Missing),
        Err(OpenFailure::Denied) => mailbox.set_open(OpenState::Denied),
    }
}

/// Open, report `Ready`, pump until stopped. Returns `Err` only for failures before `Ready`.
fn open_stream(mailbox: &CaptureMailbox) -> Result<(), OpenFailure> {
    let enumerator = DeviceEnumerator::new().map_err(|e| fail(&e))?;
    let device = enumerator
        .get_default_device(&Direction::Capture)
        .map_err(|e| fail(&e))?;
    let mut client = device.get_iaudioclient().map_err(|e| fail(&e))?;
    let mix = client.get_mixformat().map_err(|e| fail(&e))?;
    let sample_format = match (
        mix.get_subformat().map_err(|_| OpenFailure::Missing)?,
        mix.get_bitspersample(),
    ) {
        (SampleType::Float, 32) => SampleFormat::F32,
        (SampleType::Int, 16) => SampleFormat::I16,
        _ => return Err(OpenFailure::Missing),
    };
    let mut converter = Converter::new(InputFormat {
        sample_rate: mix.get_samplespersec(),
        channels: mix.get_nchannels(),
        format: sample_format,
    })
    .map_err(|_| OpenFailure::Missing)?;
    let (period_hns, _) = client.get_device_period().map_err(|e| fail(&e))?;
    client
        .initialize_client(
            &mix,
            &Direction::Capture,
            &StreamMode::EventsShared {
                autoconvert: false,
                buffer_duration_hns: period_hns,
            },
        )
        .map_err(|e| fail(&e))?;
    let event = client.set_get_eventhandle().map_err(|e| fail(&e))?;
    let capture = client.get_audiocaptureclient().map_err(|e| fail(&e))?;
    let block_align = mix.get_blockalign() as usize;
    let frames = client.get_buffer_size().map_err(|e| fail(&e))? as usize;
    if block_align == 0 || frames == 0 {
        return Err(OpenFailure::Missing);
    }
    let mut bytes = vec![0u8; frames * block_align];
    let mut converted: Vec<i16> = Vec::with_capacity(frames);
    client.start_stream().map_err(|e| fail(&e))?;
    mailbox.set_open(OpenState::Ready);

    'pump: while !mailbox.is_stopped() {
        if event.wait_for_event(WAIT_MS).is_err() {
            continue;
        }
        loop {
            match capture.get_next_packet_size() {
                Ok(Some(n)) if n > 0 => {}
                Ok(_) => break,
                Err(_) => break 'pump,
            }
            let Ok((got, info)) = capture.read_from_device(&mut bytes) else {
                break 'pump;
            };
            let used = got as usize * block_align;
            converted.clear();
            if info.flags.silent {
                zero_u8(&mut bytes[..used]);
            }
            converter.push_bytes(&bytes[..used], &mut converted);
            zero_u8(&mut bytes[..used]);
            mailbox.push(&converted);
            zero_i16(&mut converted);
            if mailbox.is_stopped() {
                break 'pump;
            }
        }
    }
    let _ = client.stop_stream();
    zero_i16(&mut converted);
    zero_u8(&mut bytes);
    Ok(())
}
