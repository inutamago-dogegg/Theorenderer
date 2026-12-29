// Changes apply only to the calling thread. Keep the guard on that thread.
#[must_use]
pub struct Drawing {
    #[cfg(any(windows, target_os = "linux"))]
    old: Option<i32>,
    #[cfg(target_os = "macos")]
    token: usize,
    owner: std::thread::ThreadId,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThread() -> *mut std::ffi::c_void;
    fn GetThreadPriority(thread: *mut std::ffi::c_void) -> i32;
    fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn getpriority(which: i32, who: u32) -> i32;
    fn setpriority(which: i32, who: u32, value: i32) -> i32;
    fn __errno_location() -> *mut i32;
}
#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn pthread_self() -> usize;
    fn pthread_override_qos_class_start_np(thread: usize, class: u32, relative: i32) -> usize;
    fn pthread_override_qos_class_end_np(token: usize) -> i32;
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}

#[cfg(target_os = "linux")]
fn nice_by(delta: i32) -> Option<i32> {
    // PRIO_PROCESS, id zero addresses the calling task on Linux.
    unsafe {
        *__errno_location() = 0;
        let old = getpriority(0, 0);
        (*__errno_location() == 0 && setpriority(0, 0, old + delta) == 0).then_some(old)
    }
}

thread_local! {
    static ACTIVE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
pub fn drawing_here() -> bool {
    ACTIVE.get() != 0
}

pub fn drawing() -> Drawing {
    ACTIVE.set(ACTIVE.get() + 1);
    Drawing {
        owner: std::thread::current().id(),
        #[cfg(windows)]
        old: unsafe {
            let thread = GetCurrentThread();
            let old = GetThreadPriority(thread);
            (old < 1 && SetThreadPriority(thread, 1) != 0).then_some(old)
        },
        #[cfg(target_os = "linux")]
        old: nice_by(-1),
        #[cfg(target_os = "macos")]
        token: unsafe { pthread_override_qos_class_start_np(pthread_self(), 0x21, 0) },
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        if self.owner != std::thread::current().id() {
            return;
        }
        ACTIVE.set(ACTIVE.get() - 1);
        #[cfg(windows)]
        if let Some(old) = self.old {
            unsafe {
                SetThreadPriority(GetCurrentThread(), old);
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(old) = self.old {
            unsafe {
                setpriority(0, 0, old);
            }
        }
        #[cfg(target_os = "macos")]
        if self.token != 0 {
            unsafe {
                pthread_override_qos_class_end_np(self.token);
            }
        }
    }
}

/// 描く途中の計算を、空いているCPUに分ける。結果は渡した順に返す。
pub fn spread<T: Send, R: Send>(
    items: Vec<T>,
    least: usize,
    work: impl Fn(T) -> R + Sync,
) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8)
        .min(items.len() / least.max(1));
    if threads < 2 {
        return items.into_iter().map(work).collect();
    }
    let count = items.len();
    let raised = drawing_here();
    let queue = std::sync::Mutex::new(items.into_iter().enumerate());
    let run = || {
        let mut out = Vec::new();
        loop {
            // 計算の間は次の人に渡せるよう、取り出したらすぐ離す。
            let next = queue.lock().unwrap().next();
            let Some((i, item)) = next else { return out };
            out.push((i, work(item)));
        }
    };
    let mut done: Vec<Option<R>> = (0..count).map(|_| None).collect();
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads)
            .map(|_| {
                scope.spawn(|| {
                    let _raised = raised.then(drawing);
                    run()
                })
            })
            .collect();
        for (i, r) in run() {
            done[i] = Some(r);
        }
        for other in others {
            match other.join() {
                Ok(out) => out.into_iter().for_each(|(i, r)| done[i] = Some(r)),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    done.into_iter().flatten().collect()
}

/// Only for dedicated worker threads, never a shared pool.
pub fn background() {
    #[cfg(windows)]
    unsafe {
        SetThreadPriority(GetCurrentThread(), -1);
    }
    #[cfg(target_os = "linux")]
    let _ = nice_by(1);
    #[cfg(target_os = "macos")]
    unsafe {
        pthread_set_qos_class_self_np(0x11, 0);
    }
}

/// このアプリの全スレッドが使ったCPU時間。ほかの処理で混んでいても、待ち時間は入らない。
#[cfg(all(feature = "replay", windows))]
pub fn app_cpu_ms() -> Option<f64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn GetProcessTimes(
            process: *mut std::ffi::c_void,
            created: *mut u64,
            exit: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let [mut created, mut exit, mut kernel, mut user] = [0u64; 4];
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    (ok != 0).then_some((kernel + user) as f64 / 10000.)
}
#[cfg(all(feature = "replay", not(windows)))]
pub fn app_cpu_ms() -> Option<f64> {
    // 終わったスレッドの分も入る。単位は100分の1秒。
    let text = std::fs::read_to_string("/proc/self/stat").ok()?;
    let mut ticks = text.rsplit_once(')')?.1.split_whitespace().skip(11);
    let mut next = || ticks.next()?.parse::<f64>().ok();
    Some((next()? + next()?) * 10.)
}
#[cfg(all(feature = "replay", windows))]
pub fn cpu_ms() -> Option<f64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetThreadTimes(
            thread: *mut std::ffi::c_void,
            created: *mut u64,
            exit: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    // FILETIME is two consecutive 32-bit words, in 100 ns units.
    let [mut created, mut exit, mut kernel, mut user] = [0u64; 4];
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    (ok != 0).then_some((kernel + user) as f64 / 10000.)
}
#[cfg(all(feature = "replay", not(windows)))]
pub fn cpu_ms() -> Option<f64> {
    None
}
