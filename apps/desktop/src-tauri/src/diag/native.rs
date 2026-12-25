//! Code addresses of a stuck or crashing thread, and the last words of a crashing process. The
//! crash path allocates nothing: it formats into a stack buffer and writes to a handle opened
//! in advance.

pub(crate) const MAX_CRASH_LINES: usize = 8;
#[cfg(all(windows, target_arch = "x86_64"))]
#[cfg(test)]
pub(crate) use imp::reserve_crash_stack;
#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) use imp::{install_crash_handler, set_stage, thread_stack, MainThread};

#[cfg(all(windows, target_arch = "x86_64"))]
mod imp {
    use super::super::Stage;
    use super::MAX_CRASH_LINES;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::fmt::Write;
    use std::os::windows::io::IntoRawHandle;
    use std::path::Path;
    use std::sync::atomic::{AtomicIsize, AtomicU8, AtomicUsize, Ordering};
    use windows::Win32::Foundation::{DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE, HMODULE};
    use windows::Win32::Storage::FileSystem::WriteFile;
    use windows::Win32::System::Diagnostics::Debug::{
        GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, SetUnhandledExceptionFilter,
        CONTEXT, CONTEXT_FULL_AMD64, EXCEPTION_POINTERS, UNW_FLAG_NHANDLER,
    };
    use windows::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, ResumeThread, SetThreadStackGuarantee, SuspendThread,
    };

    const MAX_FRAMES: usize = 24;
    const CRASH_STACK_BYTES: u32 = 64 * 1024;

    static CRASH_HANDLE: AtomicIsize = AtomicIsize::new(0);
    static STAGE: AtomicU8 = AtomicU8::new(0);
    static LINES: AtomicUsize = AtomicUsize::new(0);

    /// A line built on the stack; what does not fit is dropped.
    struct Line {
        bytes: [u8; 2048],
        len: usize,
    }

    impl Line {
        fn new() -> Self {
            Self {
                bytes: [0; 2048],
                len: 0,
            }
        }
        fn as_str(&self) -> &str {
            std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
        }
    }

    impl Write for Line {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            let end = self.len + text.len();
            if end > self.bytes.len() {
                return Err(std::fmt::Error);
            }
            self.bytes[self.len..end].copy_from_slice(text.as_bytes());
            self.len = end;
            Ok(())
        }
    }

    #[repr(align(16))]
    struct Aligned(CONTEXT);

    /// Return addresses from a captured context, innermost first. Allocates nothing.
    ///
    /// # Safety
    /// `context` must describe a thread of this process whose stack is not changing.
    unsafe fn unwind(context: &mut CONTEXT, frames: &mut [u64; MAX_FRAMES]) -> usize {
        let mut count = 0;
        while count < MAX_FRAMES && context.Rip != 0 {
            frames[count] = context.Rip;
            count += 1;
            let mut base = 0;
            let function = RtlLookupFunctionEntry(context.Rip, &mut base, None);
            if function.is_null() {
                // A leaf function: its return address is on top of the stack.
                if context.Rsp == 0 || !context.Rsp.is_multiple_of(8) {
                    break;
                }
                context.Rip = *(context.Rsp as *const u64);
                context.Rsp += 8;
            } else {
                let mut data = std::ptr::null_mut();
                let mut frame = 0;
                let _ = RtlVirtualUnwind(
                    UNW_FLAG_NHANDLER,
                    base,
                    context.Rip,
                    function,
                    context,
                    &mut data,
                    &mut frame,
                    None,
                );
            }
        }
        count
    }

    /// Writes ` module+0xoffset` (or the bare address outside any module).
    fn frame(line: &mut Line, address: u64) {
        let mut module = HMODULE::default();
        let mut path = [0_u16; 260];
        // SAFETY: the address is only looked up, never read through.
        let length = unsafe {
            if GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                windows::core::PCWSTR(address as *const u16),
                &mut module,
            )
            .is_ok()
            {
                GetModuleFileNameW(Some(module), &mut path) as usize
            } else {
                0
            }
        };
        let _ = line.write_str(" ");
        if length == 0 {
            let _ = write!(line, "0x{address:x}");
            return;
        }
        let path = &path[..length];
        let start = path
            .iter()
            .rposition(|&unit| unit == u16::from(b'\\'))
            .map_or(0, |at| at + 1);
        for symbol in char::decode_utf16(path[start..].iter().copied()) {
            let _ = line.write_char(symbol.unwrap_or('?'));
        }
        let _ = write!(line, "+0x{:x}", address - module.0 as u64);
    }

    pub(crate) struct MainThread(HANDLE);
    // SAFETY: a thread handle may be used from any thread of the process.
    unsafe impl Send for MainThread {}

    impl MainThread {
        pub(crate) fn current() -> Option<Self> {
            let mut handle = HANDLE::default();
            // SAFETY: duplicates the pseudo handle of the calling thread into a real one.
            unsafe {
                DuplicateHandle(
                    GetCurrentProcess(),
                    GetCurrentThread(),
                    GetCurrentProcess(),
                    &mut handle,
                    0,
                    false,
                    DUPLICATE_SAME_ACCESS,
                )
            }
            .ok()
            .map(|()| Self(handle))
        }
    }

    /// Frames of another thread of this process, as `module+0xoffset`, innermost first.
    pub(crate) fn thread_stack(thread: &MainThread) -> Vec<String> {
        let mut frames = [0_u64; MAX_FRAMES];
        // Nothing between suspend and resume may allocate or log: the suspended thread may hold
        // the heap or logger lock.
        // SAFETY: the thread is suspended while its context and stack are read.
        let count = unsafe {
            if SuspendThread(thread.0) == u32::MAX {
                return Vec::new();
            }
            let mut context = Aligned(std::mem::zeroed());
            context.0.ContextFlags = CONTEXT_FULL_AMD64;
            let count = if GetThreadContext(thread.0, &mut context.0).is_ok() {
                unwind(&mut context.0, &mut frames)
            } else {
                0
            };
            ResumeThread(thread.0);
            count
        };
        frames[..count]
            .iter()
            .map(|&address| {
                let mut line = Line::new();
                frame(&mut line, address);
                line.as_str().trim_start().to_owned()
            })
            .collect()
    }

    fn append(line: &Line) {
        let handle = CRASH_HANDLE.load(Ordering::Relaxed);
        if handle == 0 {
            return;
        }
        let mut written = 0;
        // SAFETY: the handle stays open for the life of the process.
        let _ = unsafe {
            WriteFile(
                HANDLE(handle as *mut _),
                Some(&line.bytes[..line.len]),
                Some(&mut written),
                None,
            )
        };
    }

    fn stage_name() -> &'static str {
        super::super::STAGES
            .get(usize::from(STAGE.load(Ordering::Relaxed)))
            .map_or("unknown", |(_, text)| text)
    }

    unsafe extern "system" fn on_fatal_exception(pointers: *const EXCEPTION_POINTERS) -> i32 {
        const CONTINUE_SEARCH: i32 = 0; // Windows Error Reporting still records the crash.
        if pointers.is_null() || LINES.fetch_add(1, Ordering::Relaxed) >= MAX_CRASH_LINES {
            return CONTINUE_SEARCH;
        }
        let pointers = &*pointers;
        if pointers.ExceptionRecord.is_null() || pointers.ContextRecord.is_null() {
            return CONTINUE_SEARCH;
        }
        let code = (*pointers.ExceptionRecord).ExceptionCode.0 as u32;
        let mut line = Line::new();
        let _ = write!(line, "crash code=0x{code:08x} stage={} at=", stage_name());
        // The header first: walking a damaged stack may itself fault.
        append(&line);
        let mut context = Aligned(*pointers.ContextRecord);
        let mut frames = [0_u64; MAX_FRAMES];
        let count = unwind(&mut context.0, &mut frames);
        let mut line = Line::new();
        for &address in &frames[..count] {
            frame(&mut line, address);
        }
        let _ = line.write_str("\n");
        append(&line);
        CONTINUE_SEARCH
    }

    fn allocation_failed(size: usize) {
        if LINES.fetch_add(1, Ordering::Relaxed) >= MAX_CRASH_LINES {
            return;
        }
        let mut line = Line::new();
        let _ = writeln!(line, "alloc_failed size={size} stage={}", stage_name());
        append(&line);
    }

    /// Rust aborts on a failed allocation with a fail-fast that no exception filter sees, so the
    /// failure is written down at the allocator.
    struct ReportingAlloc;

    // SAFETY: every call is forwarded unchanged to the system allocator.
    unsafe impl GlobalAlloc for ReportingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let pointer = System.alloc(layout);
            if pointer.is_null() {
                allocation_failed(layout.size());
            }
            pointer
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let pointer = System.alloc_zeroed(layout);
            if pointer.is_null() {
                allocation_failed(layout.size());
            }
            pointer
        }
        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            let grown = System.realloc(pointer, layout, size);
            if grown.is_null() {
                allocation_failed(size);
            }
            grown
        }
        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            System.dealloc(pointer, layout);
        }
    }

    #[global_allocator]
    static ALLOCATOR: ReportingAlloc = ReportingAlloc;

    /// Keeps enough stack on this thread for the crash handler to run after an overflow.
    pub(crate) fn reserve_crash_stack() {
        let mut bytes = CRASH_STACK_BYTES;
        // SAFETY: only raises the guaranteed stack of the calling thread.
        let _ = unsafe { SetThreadStackGuarantee(&mut bytes) };
    }

    /// From now on a fatal exception or a failed allocation is written to `file`.
    pub(crate) fn install_crash_handler(file: &Path) -> bool {
        let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
        else {
            return false;
        };
        CRASH_HANDLE.store(file.into_raw_handle() as isize, Ordering::Relaxed);
        reserve_crash_stack();
        // SAFETY: the filter has the required signature and lives for the whole process.
        unsafe { SetUnhandledExceptionFilter(Some(on_fatal_exception)) };
        true
    }

    /// The stage named by the crash handler.
    pub(crate) fn set_stage(stage: Stage) {
        STAGE.store(stage as u8, Ordering::Relaxed);
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod imp_absent {
    use super::super::Stage;
    use std::path::Path;
    pub(crate) struct MainThread;
    impl MainThread {
        pub(crate) fn current() -> Option<Self> {
            None
        }
    }
    pub(crate) fn thread_stack(_thread: &MainThread) -> Vec<String> {
        Vec::new()
    }
    pub(crate) fn reserve_crash_stack() {}
    pub(crate) fn install_crash_handler(_file: &Path) -> bool {
        false
    }
    pub(crate) fn set_stage(_stage: Stage) {}
}
#[cfg(not(all(windows, target_arch = "x86_64")))]
pub(crate) use imp_absent::*;

#[cfg(test)]
mod tests {
    use super::super::Stage;
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use std::sync::mpsc;

    #[test]
    fn a_blocked_thread_names_the_code_it_is_in() {
        let (ready, started) = mpsc::channel();
        let (release, blocked) = mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            ready.send(MainThread::current().unwrap()).unwrap();
            let _ = blocked.recv();
        });
        let handle = started.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let frames = thread_stack(&handle);
        release.send(()).unwrap();
        thread.join().unwrap();
        let exe = std::env::current_exe().unwrap();
        let exe = exe.file_name().unwrap().to_str().unwrap();
        assert!(
            frames
                .iter()
                .any(|frame| frame.starts_with(exe) && frame.contains("+0x")),
            "{frames:?}"
        );
    }

    const PROBE: &str = "KOHBOR_DIAG_PROBE_FILE";

    #[allow(unconditional_recursion)]
    fn overflow(depth: u64) -> u64 {
        let block = std::hint::black_box([depth; 512]);
        overflow(depth + 1) + block[0]
    }

    fn crash_in_a_child(probe: &str) -> String {
        let dir = super::super::tests::temp_dir(probe);
        let file = dir.join(super::super::CRASH_FILE);
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("diag::native::tests::{probe}"),
                "--ignored",
                "--test-threads=1",
            ])
            .env(PROBE, &file)
            .output()
            .unwrap();
        assert!(!output.status.success(), "the probe did not die");
        let text = fs::read_to_string(&file).unwrap_or_default();
        fs::remove_dir_all(dir).unwrap();
        text
    }

    fn arm() -> bool {
        let Some(file) = std::env::var_os(PROBE) else {
            return false;
        };
        assert!(install_crash_handler(Path::new(&file)));
        set_stage(Stage::Host);
        true
    }

    #[test]
    #[ignore = "run in a child process"]
    fn access_violation_probe() {
        if arm() {
            // SAFETY: deliberately invalid, to die with an access violation.
            unsafe { std::ptr::write_volatile(std::hint::black_box(8) as *mut u8, 1) };
        }
    }

    #[test]
    #[ignore = "run in a child process"]
    fn stack_overflow_probe() {
        if arm() {
            // The test runs on a spawned thread, which needs its own guarantee.
            reserve_crash_stack();
            std::hint::black_box(overflow(0));
        }
    }

    #[test]
    #[ignore = "run in a child process"]
    fn out_of_memory_probe() {
        if arm() {
            let huge: Vec<u8> = Vec::with_capacity(std::hint::black_box(isize::MAX as usize / 2));
            std::hint::black_box(huge);
        }
    }

    #[test]
    fn an_access_violation_leaves_the_stage_and_the_code_address() {
        let text = crash_in_a_child("access_violation_probe");
        assert!(
            text.contains("crash code=0xc0000005 stage=host at="),
            "{text:?}"
        );
        assert!(text.contains("+0x"), "{text:?}");
    }

    #[test]
    fn a_stack_overflow_leaves_the_stage() {
        let text = crash_in_a_child("stack_overflow_probe");
        assert!(
            text.contains("crash code=0xc00000fd stage=host at="),
            "{text:?}"
        );
    }

    #[test]
    fn a_failed_allocation_leaves_its_size_and_the_stage() {
        let text = crash_in_a_child("out_of_memory_probe");
        let size = isize::MAX as usize / 2;
        assert!(
            text.contains(&format!("alloc_failed size={size} stage=host")),
            "{text:?}"
        );
    }
}
