use std::{
    cell::RefCell,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Work {
    pub send_cpu: Option<f64>,
    pub upload_bytes: usize,
    pub timestamp: Option<Stamp>,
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
    static READ: RefCell<Readback> = RefCell::new(Readback::default());
}

#[derive(Default)]
pub struct Readback {
    pub calls: usize,
    pub bytes: u64,
    pub wall: Duration,
    pub cpu: Option<f64>,
}

pub fn take_readback() -> Readback {
    READ.take()
}

pub(super) struct ReadTimer(Instant, Option<f64>, u64);

pub(super) fn read_pixels(bytes: u64) -> Option<ReadTimer> {
    start(true).map(|at| ReadTimer(at, theo_core::priority::cpu_ms(), bytes))
}

impl Drop for ReadTimer {
    fn drop(&mut self) {
        READ.with_borrow_mut(|r| {
            r.wall += self.0.elapsed();
            r.bytes += self.2;
            let previous = if r.calls == 0 { Some(0.) } else { r.cpu };
            r.cpu = previous
                .zip(self.1)
                .zip(theo_core::priority::cpu_ms())
                .map(|((sum, a), b)| sum + (b - a));
            r.calls += 1;
        });
    }
}

pub fn next_frame(active: bool) -> Vec<Composition> {
    FRAME.replace(active.then(Vec::new)).unwrap_or_default()
}

#[derive(Default)]
pub struct SceneWork {
    pub prepare: Duration,
    pub draws: Vec<Option<Stamp>>,
}

thread_local! {
    static SCENE: RefCell<Option<SceneWork>> = const { RefCell::new(None) };
}

pub fn play_frame(active: bool) -> SceneWork {
    SCENE
        .replace(active.then(SceneWork::default))
        .unwrap_or_default()
}

pub(super) fn scene_start() -> Option<Instant> {
    SCENE.with_borrow(Option::is_some).then(Instant::now)
}

pub(super) fn scene_ready(start: Option<Instant>) {
    if let Some(start) = start {
        SCENE.with_borrow_mut(|s| s.as_mut().unwrap().prepare += start.elapsed());
    }
}

pub(super) fn scene_draw(stamp: Option<Stamp>) {
    SCENE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.draws.push(stamp);
        }
    });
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

pub struct Stamp {
    query: wgpu::QuerySet,
    read: wgpu::Buffer,
    pub result: Arc<OnceLock<Option<f64>>>,
}

impl Stamp {
    pub(super) fn begin(d: &wgpu::Device, enc: &mut wgpu::CommandEncoder) -> Option<Self> {
        use wgpu::*;
        if !d
            .features()
            .contains(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        {
            return None;
        }
        let query = d.create_query_set(&QuerySetDescriptor {
            label: None,
            ty: QueryType::Timestamp,
            count: 2,
        });
        let read = d.create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.write_timestamp(&query, 0);
        Some(Self {
            query,
            read,
            result: Default::default(),
        })
    }

    pub(super) fn end(&self, d: &wgpu::Device, enc: &mut wgpu::CommandEncoder) {
        use wgpu::*;
        let resolve = d.create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        enc.write_timestamp(&self.query, 1);
        enc.resolve_query_set(&self.query, 0..2, &resolve, 0);
        enc.copy_buffer_to_buffer(&resolve, 0, &self.read, 0, 16);
    }

    pub(super) fn collect(&self, q: &wgpu::Queue) {
        let period = f64::from(q.get_timestamp_period());
        let buffer = self.read.clone();
        let result = self.result.clone();
        self.read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |status| {
                let value = status.ok().and_then(|()| {
                    let data = buffer.slice(..).get_mapped_range().ok()?;
                    let a = u64::from_le_bytes(data[..8].try_into().ok()?);
                    let b = u64::from_le_bytes(data[8..].try_into().ok()?);
                    Some(b.checked_sub(a)? as f64 * period / 1_000_000.)
                });
                let _ = result.set(value);
            });
    }
}
