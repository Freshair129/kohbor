use kohbor_voice::pcm::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Log {
    opens: usize,
    closes: usize,
}

struct Fake {
    open: OpenPoll,
    pending: Vec<i16>,
    log: Rc<RefCell<Log>>,
}

impl Fake {
    fn new(open: OpenPoll, pending: Vec<i16>) -> (Self, Rc<RefCell<Log>>) {
        let log = Rc::new(RefCell::new(Log::default()));
        (
            Fake {
                open,
                pending,
                log: log.clone(),
            },
            log,
        )
    }
}

impl CaptureDevice for Fake {
    fn poll_open(&mut self) -> OpenPoll {
        self.log.borrow_mut().opens += 1;
        self.open
    }
    fn read(&mut self, out: &mut [i16]) -> usize {
        let n = out.len().min(self.pending.len());
        out[..n].copy_from_slice(&self.pending[..n]);
        self.pending.drain(..n);
        n
    }
    fn close(&mut self) {
        self.log.borrow_mut().closes += 1;
    }
}

#[test]
fn constants_match_requirement_text() {
    assert_eq!(MAX_PCM_BYTES, 480_000);
    assert_eq!(SAMPLE_RATE_HZ, 16_000);
    assert_eq!(OPEN_TIMEOUT_MS, 2_000);
    assert_eq!(MAX_SAMPLES * 2, MAX_PCM_BYTES);
}

#[test]
fn opens_when_device_ready() {
    let (d, _) = Fake::new(OpenPoll::Ready, vec![1, 2, 3]);
    let mut c = PcmCapture::new(d, 0);
    assert_eq!(c.state(), CaptureState::Opening);
    assert_eq!(c.poll_open(10), Ok(CaptureState::Capturing));
    assert_eq!(c.pump(), CaptureState::Capturing);
    assert_eq!(c.len_bytes(), 6);
    let h = c.finish();
    assert_eq!(h.samples(), &[1, 2, 3]);
    assert_eq!(c.state(), CaptureState::Closed);
}

#[test]
fn pending_until_timeout_then_open_timeout_and_released() {
    let (d, log) = Fake::new(OpenPoll::Pending, vec![]);
    let mut c = PcmCapture::new(d, 1000);
    assert_eq!(c.poll_open(2999), Ok(CaptureState::Opening));
    assert_eq!(c.poll_open(3000), Err(CaptureError::OpenTimeout));
    assert_eq!(c.state(), CaptureState::Closed);
    assert_eq!(log.borrow().closes, 1);
    assert_eq!(c.poll_open(3001), Err(CaptureError::OpenTimeout));
}

#[test]
fn missing_and_denied_release_stream() {
    for (p, e) in [
        (OpenPoll::Missing, CaptureError::DeviceMissing),
        (OpenPoll::Denied, CaptureError::PermissionDenied),
    ] {
        let (d, log) = Fake::new(p, vec![]);
        let mut c = PcmCapture::new(d, 0);
        assert_eq!(c.poll_open(1), Err(e));
        assert_eq!(c.state(), CaptureState::Closed);
        assert_eq!(log.borrow().closes, 1);
    }
}

#[test]
fn buffer_never_exceeds_byte_bound_and_excess_is_dropped() {
    let (d, _) = Fake::new(OpenPoll::Ready, vec![7; MAX_SAMPLES + 5000]);
    let mut c = PcmCapture::new(d, 0);
    c.poll_open(0).unwrap();
    let mut last = CaptureState::Capturing;
    for _ in 0..10_000 {
        last = c.pump();
        assert!(c.len_bytes() <= MAX_PCM_BYTES);
        if last == CaptureState::Full {
            break;
        }
    }
    assert_eq!(last, CaptureState::Full);
    assert_eq!(c.len_bytes(), MAX_PCM_BYTES);
    assert_eq!(c.pump(), CaptureState::Full);
    assert_eq!(c.len_bytes(), MAX_PCM_BYTES);
    assert_eq!(c.finish().samples().len(), MAX_SAMPLES);
}

#[test]
fn pump_before_open_reads_nothing() {
    let (d, _) = Fake::new(OpenPoll::Pending, vec![1; 10]);
    let mut c = PcmCapture::new(d, 0);
    assert_eq!(c.pump(), CaptureState::Opening);
    assert_eq!(c.len_bytes(), 0);
}

#[test]
fn cancel_closes_stream_and_drops_data() {
    let (d, log) = Fake::new(OpenPoll::Ready, vec![9; 100]);
    let mut c = PcmCapture::new(d, 0);
    c.poll_open(0).unwrap();
    c.pump();
    c.cancel();
    assert_eq!(c.state(), CaptureState::Closed);
    assert_eq!(c.len_bytes(), 0);
    assert_eq!(log.borrow().closes, 1);
    assert_eq!(c.pump(), CaptureState::Closed);
    assert_eq!(c.finish().samples().len(), 0);
}

#[test]
fn dropping_capture_releases_stream() {
    let (d, log) = Fake::new(OpenPoll::Ready, vec![]);
    {
        let mut c = PcmCapture::new(d, 0);
        c.poll_open(0).unwrap();
    }
    assert!(log.borrow().closes >= 1);
}
