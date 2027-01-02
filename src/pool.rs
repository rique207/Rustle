// Shares the tracks of one block out to several cores. Nothing here allocates or takes a
// lock that somebody else may hold for long, because the sound card waits for the result.
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, OnceLock};
use std::thread::Thread;

type Job = dyn Fn(usize) + Sync;
pub struct Pool {
    // Turn (32 bits), number of pieces (16) and the next piece to take (16).
    ticket: AtomicU64,
    job: UnsafeCell<Option<*const Job>>,
    left: AtomicU32,
    broken: AtomicBool,
    asleep: Vec<AtomicBool>,
    threads: OnceLock<Vec<Thread>>,
    one: Mutex<()>,
    turn: AtomicU32,
}
// The job is only written while no piece can be taken, and only read by those who took one.
unsafe impl Sync for Pool {}
unsafe impl Send for Pool {}

static LIVE: OnceLock<Pool> = OnceLock::new();
static QUIET: OnceLock<Pool> = OnceLock::new();
// Playback and work in the background never wait for each other.
pub fn live() -> &'static Pool {
    start(&LIVE, true)
}
pub fn background() -> &'static Pool {
    start(&QUIET, false)
}
fn start(slot: &'static OnceLock<Pool>, urgent: bool) -> &'static Pool {
    // The caller works too.
    let n = cores().clamp(1, 8) - 1;
    let pool = slot.get_or_init(|| Pool {
        ticket: AtomicU64::new(0),
        job: UnsafeCell::new(None),
        left: AtomicU32::new(0),
        broken: AtomicBool::new(false),
        asleep: (0..n).map(|_| AtomicBool::new(false)).collect(),
        threads: OnceLock::new(),
        one: Mutex::new(()),
        turn: AtomicU32::new(0),
    });
    pool.threads.get_or_init(|| {
        (0..n)
            .filter_map(|k| {
                let work = move || {
                    if urgent {
                        hurry();
                    }
                    set_flags(flags() | FLUSH);
                    pool.serve(k)
                };
                let t = std::thread::Builder::new().name("rustle-tracks".into()).spawn(work).ok()?;
                Some(t.thread().clone())
            })
            .collect()
    });
    pool
}
// Real cores. Many processors show two for each of them, but by far not all.
fn cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(|| {
        let seen = std::thread::available_parallelism().map_or(1, |n| n.get());
        real_cores().map_or(seen / 2, |n| n.min(seen)).max(1)
    })
}
fn real_cores() -> Option<usize> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalProcessorInformationEx(kind: u32, out: *mut u8, len: *mut u32) -> i32;
    }
    let mut len = 0;
    unsafe { GetLogicalProcessorInformationEx(0, std::ptr::null_mut(), &mut len) };
    let mut all = vec![0u8; len as usize];
    if len == 0 || unsafe { GetLogicalProcessorInformationEx(0, all.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    // One entry for each core: its kind, its size and more.
    let (mut at, mut n) = (0, 0);
    while let Some(size) = all.get(at + 4..at + 8) {
        at += u32::from_le_bytes(size.try_into().unwrap()).max(8) as usize;
        n += 1;
    }
    (n > 0).then_some(n)
}
// Numbers next to nothing count as zero. What fades away would cost many times more otherwise.
const FLUSH: u32 = 0x8040;
#[allow(deprecated)]
fn flags() -> u32 {
    unsafe { std::arch::x86_64::_mm_getcsr() }
}
#[allow(deprecated)]
fn set_flags(v: u32) {
    unsafe { std::arch::x86_64::_mm_setcsr(v) }
}
// Waiting awake is quicker, but with few cores it takes the time away from those who work.
fn patience() -> u32 {
    if cores() > 4 { 2000 } else { 100 }
}
#[link(name = "synchronization")]
extern "system" {
    fn WaitOnAddress(at: *const u8, seen: *const u8, size: usize, ms: u32) -> i32;
    fn WakeByAddressAll(at: *const u8);
}
pub struct Flush(u32);
impl Flush {
    pub fn new() -> Self {
        let old = flags();
        set_flags(old | FLUSH);
        Self(old)
    }
}
impl Drop for Flush {
    fn drop(&mut self) {
        set_flags(self.0);
    }
}
pub fn hurry() {
    const TIME_CRITICAL: i32 = 15;
    priority(TIME_CRITICAL);
}
// For long work that nobody hears: the sound and the window go first.
pub fn calm() {
    const BELOW_NORMAL: i32 = -1;
    priority(BELOW_NORMAL);
}
fn priority(level: i32) {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    unsafe { SetThreadPriority(GetCurrentThread(), level) };
}
impl Pool {
    fn take(&self) -> Option<usize> {
        let mut t = self.ticket.load(Acquire);
        loop {
            let (n, next) = (t >> 16 & 0xffff, t & 0xffff);
            if next >= n {
                return None;
            }
            match self.ticket.compare_exchange_weak(t, t + 1, AcqRel, Acquire) {
                Ok(_) => return Some(next as usize),
                Err(now) => t = now,
            }
        }
    }
    // Does one piece, if there is one left.
    fn help(&self) -> bool {
        let Some(k) = self.take() else { return false };
        // Whoever took a piece keeps 'run' from returning until it is counted below.
        let job = unsafe { &*(*self.job.get()).unwrap() };
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(k))).is_err() {
            self.broken.store(true, Release);
        }
        if self.left.fetch_sub(1, AcqRel) == 1 {
            unsafe { WakeByAddressAll(&self.left as *const _ as _) };
        }
        true
    }
    fn serve(&self, me: usize) {
        loop {
            let mut idle = 0;
            while idle < patience() {
                if self.help() {
                    idle = 0;
                } else {
                    idle += 1;
                    std::hint::spin_loop();
                }
            }
            self.asleep[me].store(true, SeqCst);
            // A piece may have come in just before the flag was up.
            let t = self.ticket.load(SeqCst);
            if (t & 0xffff) >= (t >> 16 & 0xffff) {
                std::thread::park();
            }
            self.asleep[me].store(false, SeqCst);
        }
    }
    // Calls the job for 0..n on several threads and returns when all are done.
    pub fn run(&self, n: usize, job: &(dyn Fn(usize) + Sync)) {
        let threads = self.threads.get().map_or(&[][..], |t| t);
        let turn = if n > 1 && n < 0xffff && !threads.is_empty() { self.one.try_lock().ok() } else { None };
        let Some(turn) = turn else {
            (0..n).for_each(job);
            return;
        };
        unsafe {
            *self.job.get() = Some(std::mem::transmute::<*const (dyn Fn(usize) + Sync + '_), *const Job>(job));
        }
        self.left.store(n as u32, Release);
        let id = self.turn.fetch_add(1, Relaxed).wrapping_add(1) as u64;
        self.ticket.store(id << 32 | (n as u64) << 16, SeqCst);
        for (t, asleep) in threads.iter().zip(&self.asleep).take(n - 1) {
            if asleep.load(SeqCst) {
                t.unpark();
            }
        }
        while self.help() {}
        let mut spins = 0;
        loop {
            let left = self.left.load(Acquire);
            if left == 0 {
                break;
            }
            spins += 1;
            if spins < patience() {
                std::hint::spin_loop();
            } else {
                // Asleep, so that a plug-in can have this core. The last piece wakes it up.
                unsafe { WaitOnAddress(&self.left as *const _ as _, &left as *const _ as _, 4, 5) };
            }
        }
        let broken = self.broken.swap(false, AcqRel);
        // A lock that is held during a panic could not be taken again.
        drop(turn);
        if broken {
            panic!("A track could not be played");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_cores_are_counted() {
        let seen = std::thread::available_parallelism().unwrap().get();
        let n = real_cores().unwrap();
        assert!(n >= 1 && n <= seen && n * 2 >= seen, "{n} of {seen}");
        let tiny = std::hint::black_box(f32::MIN_POSITIVE);
        assert!(tiny * 0.5 > 0.);
        let on = Flush::new();
        assert_eq!(std::hint::black_box(tiny) * 0.5, 0.);
        drop(on);
        assert!(std::hint::black_box(tiny) * 0.5 > 0.);
    }
    #[test]
    fn every_piece_is_done_once() {
        for turn in 0..20000usize {
            let n = 1 + turn % 13;
            let done: Vec<_> = (0..n).map(|_| AtomicUsize::new(0)).collect();
            background().run(n, &|k| {
                done[k].fetch_add(k + turn, Relaxed);
            });
            assert!(done.iter().enumerate().all(|(k, d)| d.load(Relaxed) == k + turn));
        }
    }
    #[test]
    fn a_panic_comes_back_and_the_pool_goes_on() {
        static OWN: OnceLock<Pool> = OnceLock::new();
        let pool = start(&OWN, false);
        let bad = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.run(4, &|k| assert!(k != 2))));
        assert!(bad.is_err());
        let sum = AtomicUsize::new(0);
        pool.run(5, &|k| {
            sum.fetch_add(k, Relaxed);
        });
        assert_eq!(sum.load(Relaxed), 10);
        assert!(pool.one.try_lock().is_ok());
    }
}
