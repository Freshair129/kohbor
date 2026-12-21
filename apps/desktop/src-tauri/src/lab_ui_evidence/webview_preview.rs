//! Windows/Tauri adapter for M2 WebView2 preview capture of the `control` window only.

use super::view_capture::{
    is_evidence_worker_thread, monotonic_ms, CaptureCompletion, CaptureGate, ViewError,
    ViewOutcome, ViewSource, MAX_VIEW_PNG_BYTES,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::WebviewWindow;
use webview2_com::CapturePreviewCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
};
use windows062::Win32::System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
use windows062::Win32::UI::Shell::SHCreateMemStream;

static CONTROL_CAPTURE_GATE: OnceLock<CaptureGate> = OnceLock::new();

fn control_capture_gate() -> &'static CaptureGate {
    CONTROL_CAPTURE_GATE.get_or_init(CaptureGate::new)
}

fn failed(detail: impl Into<String>) -> ViewOutcome {
    ViewOutcome {
        result: Err(ViewError::StartFailed(detail.into())),
        main_thread_us: None,
        finished_mono_ms: monotonic_ms(),
    }
}

struct PreviewMessage {
    result: Result<Vec<u8>, ViewError>,
    main_thread_us: Option<u64>,
    finished_mono_ms: u64,
}

impl ViewSource for WebviewWindow {
    fn capture_png(&self, timeout_ms: u64) -> ViewOutcome {
        if !is_evidence_worker_thread(std::thread::current().name()) {
            return failed("view capture must run on the evidence worker thread");
        }

        let gate = control_capture_gate();
        if !gate.may_start_capture() {
            return failed("previous captures are stalled; refusing another view capture");
        }
        let Some(_permit) = gate.try_acquire() else {
            return failed("a WebView2 preview capture is already in flight");
        };
        if !gate.may_start_capture() {
            return failed("previous captures are stalled; refusing another view capture");
        }

        let unsupported = |detail: &str| ViewOutcome {
            result: Err(ViewError::Unsupported(detail.to_owned())),
            main_thread_us: None,
            finished_mono_ms: monotonic_ms(),
        };
        if self.label() != "control" {
            return unsupported("M2 preview capture is restricted to the control window");
        }
        match self.is_minimized() {
            Ok(true) => return unsupported("the control window is minimized"),
            Ok(false) => {}
            Err(_) => return unsupported("the control window minimized state is unavailable"),
        }
        match self.is_visible() {
            Ok(true) => {}
            Ok(false) => return unsupported("the control window is hidden"),
            Err(_) => return unsupported("the control window visibility is unavailable"),
        }

        let started = Instant::now();
        let cancelled = Arc::new(AtomicBool::new(false));
        let closure_ran = Arc::new(AtomicBool::new(false));
        let ui_thread_us = Arc::new(AtomicU64::new(0));
        let completion = gate.begin_request();
        let (sender, receiver) = mpsc::channel::<PreviewMessage>();
        let worker_cancelled = Arc::clone(&cancelled);
        let worker_closure_ran = Arc::clone(&closure_ran);
        let worker_ui_thread_us = Arc::clone(&ui_thread_us);
        let worker_completion = Arc::clone(&completion);

        let dispatch = self.with_webview(move |webview| {
            if worker_cancelled.load(Ordering::Acquire) {
                worker_completion.mark_completed();
                return;
            }
            let closure_started = Instant::now();
            let start_result = start_preview(
                webview.controller(),
                sender.clone(),
                Arc::clone(&worker_ui_thread_us),
                worker_completion,
            );
            let closure_us = duration_us(closure_started.elapsed());
            worker_ui_thread_us.store(closure_us, Ordering::Release);
            worker_closure_ran.store(true, Ordering::Release);
            if let Err(error) = start_result {
                let _ = sender.send(PreviewMessage {
                    result: Err(error),
                    main_thread_us: Some(closure_us),
                    finished_mono_ms: monotonic_ms(),
                });
            }
        });

        if dispatch.is_err() {
            return ViewOutcome {
                result: Err(ViewError::StartFailed(
                    "Tauri could not post the preview closure to the UI thread".to_owned(),
                )),
                main_thread_us: None,
                finished_mono_ms: monotonic_ms(),
            };
        }

        let timeout = Duration::from_millis(timeout_ms);
        let remaining = timeout.saturating_sub(started.elapsed());
        match receiver.recv_timeout(remaining) {
            Ok(message) => ViewOutcome {
                result: message.result,
                main_thread_us: message.main_thread_us,
                finished_mono_ms: message.finished_mono_ms,
            },
            Err(RecvTimeoutError::Timeout) => {
                cancelled.store(true, Ordering::Release);
                completion.mark_timed_out();
                let main_thread_us = if closure_ran.load(Ordering::Acquire) {
                    Some(ui_thread_us.load(Ordering::Acquire))
                } else {
                    None
                };
                ViewOutcome {
                    result: Err(ViewError::Timeout),
                    main_thread_us,
                    finished_mono_ms: monotonic_ms(),
                }
            }
            Err(RecvTimeoutError::Disconnected) => ViewOutcome {
                result: Err(ViewError::StartFailed(
                    "the WebView2 preview request ended without a result".to_owned(),
                )),
                main_thread_us: if closure_ran.load(Ordering::Acquire) {
                    Some(ui_thread_us.load(Ordering::Acquire))
                } else {
                    None
                },
                finished_mono_ms: monotonic_ms(),
            },
        }
    }
}

fn start_preview(
    controller: ICoreWebView2Controller,
    sender: Sender<PreviewMessage>,
    ui_thread_us: Arc<AtomicU64>,
    request_completion: Arc<CaptureCompletion>,
) -> Result<(), ViewError> {
    // SAFETY: `controller` is the live controller for this Tauri WebviewWindow, and the returned
    // COM interface is owned by the windows wrapper for the duration of this request.
    let core = match unsafe { controller.CoreWebView2() } {
        Ok(core) => core,
        Err(error) => {
            request_completion.mark_completed();
            return Err(ViewError::Unsupported(com_error(error)));
        }
    };
    // SAFETY: SHCreateMemStream creates an owned, reference-counted IStream with no borrowed input.
    let stream = match unsafe { SHCreateMemStream(None) } {
        Some(stream) => stream,
        None => {
            request_completion.mark_completed();
            return Err(ViewError::Unsupported(
                "SHCreateMemStream could not create a preview stream".to_owned(),
            ));
        }
    };
    let reader = stream.clone();
    let handler_completion = Arc::clone(&request_completion);
    let handler = CapturePreviewCompletedHandler::create(Box::new(move |completion| {
        handler_completion.mark_completed();
        let handler_started = Instant::now();
        let result = completion
            .map_err(|error| ViewError::StartFailed(com_error(error)))
            .and_then(|_| read_stream(&reader).map_err(ViewError::StartFailed));
        let handler_us = duration_us(handler_started.elapsed());
        let total_us = ui_thread_us
            .load(Ordering::Acquire)
            .saturating_add(handler_us);
        let message = PreviewMessage {
            result,
            main_thread_us: Some(total_us),
            finished_mono_ms: monotonic_ms(),
        };
        let _ = sender.send(message);
        // Each callback owns only its request's stream, sender, and completion tracker. After a
        // timeout the receiver is gone, so the late message and its PNG bytes are dropped here.
        Ok(())
    }));
    // SAFETY: `stream` and `handler` are live COM references passed to WebView2. The completion
    // closure owns a cloned stream and this request's completion tracker; no raw pointer is
    // retained by Rust.
    let capture_result = unsafe {
        core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        )
    };
    if let Err(error) = capture_result {
        request_completion.mark_completed();
        return Err(capture_api_error(error));
    }
    Ok(())
}

fn read_stream(stream: &IStream) -> Result<Vec<u8>, String> {
    let mut size = 0_u64;
    // SAFETY: `stream` is a live COM IStream owned by the completion handler; `size` is a valid
    // writable out parameter for Seek.
    unsafe { stream.Seek(0, STREAM_SEEK_END, Some(&mut size)) }.map_err(com_error)?;
    // SAFETY: the same owned stream remains alive, and the null position output is permitted.
    unsafe { stream.Seek(0, STREAM_SEEK_SET, None) }.map_err(com_error)?;
    let max_bytes = u64::try_from(MAX_VIEW_PNG_BYTES).unwrap_or(u64::MAX);
    if size == 0 {
        return Err("WebView2 returned an empty PNG stream".to_owned());
    }
    if size > max_bytes {
        return Err("WebView2 PNG stream exceeds the 64 MiB byte limit".to_owned());
    }
    let len =
        usize::try_from(size).map_err(|_| "WebView2 PNG stream length is invalid".to_owned())?;
    let request_len =
        u32::try_from(len).map_err(|_| "WebView2 PNG stream length is too large".to_owned())?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|_| "WebView2 PNG buffer could not be allocated".to_owned())?;
    bytes.resize(len, 0);
    let mut read = 0_u32;
    // SAFETY: the destination has `request_len` initialized writable bytes, the stream is alive,
    // and `read` is a valid out parameter. The call is bounded by the checked 64 MiB length.
    unsafe { stream.Read(bytes.as_mut_ptr().cast(), request_len, Some(&mut read)) }
        .ok()
        .map_err(com_error)?;
    if read != request_len {
        return Err("WebView2 PNG stream returned fewer bytes than its reported size".to_owned());
    }
    Ok(bytes)
}

fn duration_us(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

fn capture_api_error(error: windows062::core::Error) -> ViewError {
    let code = error.code().0 as u32;
    let detail = com_error(error);
    if matches!(code, 0x8000_4001 | 0x8000_4002) {
        ViewError::Unsupported(detail)
    } else {
        ViewError::StartFailed(detail)
    }
}

fn com_error(error: windows062::core::Error) -> String {
    format!(
        "WebView2 COM call failed with HRESULT 0x{:08X}",
        error.code().0 as u32
    )
}
