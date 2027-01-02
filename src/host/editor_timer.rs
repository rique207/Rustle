//! WinMM timer resolution is per process on modern Windows. The helper owns
//! the native editor, so request it here, and release it between editor sessions.
use std::cell::Cell;

const DESTROY: u32 = 0x8001;
const SHOW: u32 = 0x8002;
const HIDE: u32 = 0x8003;

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}
type Callback = unsafe extern "system" fn(isize, u32, isize, i32, i32, u32, u32);
#[link(name = "user32")]
extern "system" {
    fn SetWinEventHook(
        first: u32,
        last: u32,
        module: isize,
        callback: Callback,
        pid: u32,
        thread: u32,
        flags: u32,
    ) -> isize;
    fn UnhookWinEvent(hook: isize) -> i32;
}

// Each helper hosts one editor. Out-of-context events are dispatched on the
// installing thread by the helper's existing Win32 message loop.
thread_local! {
    static ACTIVE: Cell<isize> = const { Cell::new(0) };
}

fn release() {
    if ACTIVE.replace(0) != 0 {
        unsafe {
            timeEndPeriod(1);
        }
    }
}

unsafe extern "system" fn changed(
    _: isize,
    event: u32,
    window: isize,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if window == 0 || object != 0 || child != 0 {
        return;
    }
    match event {
        SHOW if ACTIVE.get() == 0 && super::is_editor_window(window) => {
            if timeBeginPeriod(1) == 0 {
                ACTIVE.set(window);
            }
        }
        HIDE | DESTROY if ACTIVE.get() == window => release(),
        _ => {}
    }
}

// Opening a plug-in touches a lot of memory that it never looks at again. Windows gets that
// back, and what is still needed comes again by itself.
fn give_back() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessWorkingSetSize(process: isize, least: usize, most: usize) -> i32;
    }
    for wait in [12, 60] {
        std::thread::sleep(std::time::Duration::from_secs(wait));
        // Not while it plays: fetching the memory again could hold up the sound.
        for _ in 0..600 {
            let before = worked();
            std::thread::sleep(std::time::Duration::from_secs(1));
            if worked() - before < 30_000 {
                break;
            }
        }
        unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }
}
// Time that the processor spent on this plug-in, in steps of 100 nanoseconds.
fn worked() -> u64 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(process: isize, made: *mut u64, ended: *mut u64, system: *mut u64, own: *mut u64) -> i32;
    }
    let mut t = [0u64; 4];
    let [a, b, c, d] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) };
    t[2] + t[3]
}
pub fn run_helper() {
    let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(give_back);
    // Limit notifications to windows belonging to this helper's UI thread.
    let hook = unsafe {
        SetWinEventHook(
            DESTROY,
            HIDE,
            0,
            changed,
            std::process::id(),
            GetCurrentThreadId(),
            0,
        )
    };
    vst3_host::process_isolation::run_helper_process();
    if hook != 0 {
        unsafe {
            UnhookWinEvent(hook);
        }
    }
    release();
}
