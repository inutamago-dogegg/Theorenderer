use std::{
    cell::RefCell,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Work {
    pub region_cpu: Option<f64>,
    pub write: Duration,
    pub submit: Duration,
    pub uploads: usize,
    pub dispatches: usize,
    pub changed: Vec<u64>,
    pub rebuilt: Vec<u64>,
}

pub struct Composition {
    pub work: Work,
    pub region: Duration,
    pub send: Duration,
    pub tiles: usize,
    pub branch: &'static str,
    pub gpu: Arc<OnceLock<Duration>>,
}

thread_local! {
    static FRAME: RefCell<Option<Vec<Composition>>> = const { RefCell::new(None) };
}

pub fn next_frame(active: bool) -> Vec<Composition> {
    FRAME.replace(active.then(Vec::new)).unwrap_or_default()
}

pub(super) fn start(screen: bool) -> Option<Instant> {
    (screen && FRAME.with_borrow(Option::is_some)).then(Instant::now)
}

pub(super) fn record(
    queue: &wgpu::Queue,
    submitted: Instant,
    region: Duration,
    send: Duration,
    work: Work,
    branch: &'static str,
) {
    let gpu = Arc::new(OnceLock::new());
    let done = gpu.clone();
    queue.on_submitted_work_done(move || {
        let _ = done.set(submitted.elapsed());
    });
    FRAME.with_borrow_mut(|frame| {
        frame.as_mut().unwrap().push(Composition {
            region,
            send,
            tiles: work.changed.len(),
            work,
            branch,
            gpu,
        })
    });
}
