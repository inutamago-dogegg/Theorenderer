use super::*;
use serde_json::json;
use std::{cell::Cell, sync::OnceLock};

const CONDITIONS: usize = 21;
const PLAIN: bool = cfg!(feature = "brush-plain");

#[cfg(windows)]
fn cpu() -> Option<[u64; 2]> {
    use windows::Win32::{Foundation::FILETIME, System::Threading::*};
    let ticks = |v: FILETIME| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime);
    let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    // 現在のプロセスと、このコマを描くスレッドの疑似ハンドル。
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
        .ok()?;
        let process = ticks(kernel) + ticks(user);
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
        .ok()?;
        Some([process, ticks(kernel) + ticks(user)])
    }
}

#[cfg(not(windows))]
fn cpu() -> Option<[u64; 2]> {
    None
}

type Hook = fn(u8, Instant, u32);
type Completion = Arc<OnceLock<Instant>>;
#[derive(Clone, Copy, Default)]
struct Timing {
    pen_start: Option<(Instant, Option<f64>)>,
    calls: [usize; 3],
    present_start: Option<(Instant, Option<f64>)>,
    present_cpu: Option<f64>,
}
thread_local! {
    static TIMING: Cell<Timing> = Cell::new(Timing::default());
    static PEN_CPU: Cell<Option<f64>> = const { Cell::new(None) };
    static COST: Cell<[f64; 3]> = const { Cell::new([0.; 3]) };
    static PRESENT: Cell<Option<Instant>> = const { Cell::new(None) };
    static STATUS: Cell<u8> = const { Cell::new(4) };
    static RATE: Cell<u32> = const { Cell::new(0) };
    // 合成が入力より前なら、そこに含まれるのは前のコマまでの入力。
    static ACCEPTED: Cell<usize> = const { Cell::new(0) };
    static SHOWN: Cell<usize> = const { Cell::new(0) };
    static INDEX: Cell<usize> = const { Cell::new(0) };
}
pub(super) fn watch_present(c: &Context) {
    c.data_mut(|data| {
        data.insert_temp(Id::unique("brush-present"), notify as Hook);
    });
}

pub(super) fn take_present() -> Option<(Instant, Duration)> {
    let timing = TIMING.take();
    let at = PRESENT.take()?;
    (STATUS.get() == 0).then_some((at, at.duration_since(timing.present_start?.0)))
}

fn notify(status: u8, at: Instant, rate: u32) {
    if status == 5 {
        let mut t = TIMING.get();
        t.present_start = Some((at, theo_core::priority::cpu_ms()));
        TIMING.set(t);
    } else if status == 1 {
        RATE.set(rate);
    } else {
        STATUS.set(status);
        if status == 0 {
            PRESENT.set(Some(at));
            let mut t = TIMING.get();
            t.present_cpu = t
                .present_start
                .and_then(|(_, a)| a)
                .zip(theo_core::priority::cpu_ms())
                .map(|(a, b)| b - a);
            TIMING.set(t);
        }
    }
}
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) fn composed() {
    SHOWN.set(ACCEPTED.get());
}
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) fn accepted() {
    ACCEPTED.set(INDEX.get());
}
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) struct Timer(usize, Instant, Option<f64>);
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) fn timer(part: usize) -> Timer {
    let at = Instant::now();
    let cpu = (part == 0).then(theo_core::priority::cpu_ms).flatten();
    let mut t = TIMING.get();
    t.calls[part] += 1;
    if part == 0 {
        t.pen_start.get_or_insert((at, cpu));
    }
    TIMING.set(t);
    Timer(part, at, cpu)
}
#[cfg(not(feature = "brush-plain"))]
impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(start) = self.2
            && let Some(end) = theo_core::priority::cpu_ms()
        {
            PEN_CPU.set(Some(PEN_CPU.get().unwrap_or_default() + end - start));
        }
        let mut cost = COST.get();
        cost[self.0] += self.1.elapsed().as_secs_f64() * 1000.;
        COST.set(cost);
    }
}

struct Sample {
    read: render::brush::Readback,
    timing: Timing,
    input_cpu: Option<f64>,
    elapsed: f64,
    cpu: Option<[f64; 2]>,
    point: [f32; 2],
    accepted: bool,
    hidden: bool,
    input: Instant,
    phase: &'static str,
    done: Completion,
    status: u8,
    present: Option<Instant>,
    shown: usize,
    pen_cpu: Option<f64>,
    cost: [f64; 3],
    compositions: Vec<render::brush::Composition>,
}

impl Sample {
    fn json(&self, start: Instant) -> serde_json::Value {
        let ms = |t: Instant| t.duration_since(start).as_secs_f64() * 1000.;
        let f = self;
        if PLAIN {
            return json!({"phase":f.phase,"input":ms(f.input),"interval":f.elapsed});
        }
        let mut changed = std::collections::HashSet::new();
        let mut rebuilt = std::collections::HashSet::new();
        let (mut uploads, mut repeats, mut dispatches) = (0, 0, 0);
        let compositions: Vec<_> = f
            .compositions
            .iter()
            .map(|c| {
                let w = &c.work;
                changed.extend(w.changed.iter().copied());
                for &k in &w.rebuilt {
                    if !rebuilt.insert(k) {
                        repeats += 1;
                    }
                }
                uploads += w.uploads;
                dispatches += w.dispatches;
                json!({
                    "sendCpu":w.send_cpu,"uploadBytes":w.upload_bytes,
                    "gpuDraw":w.timestamp.as_ref().and_then(|t| t.result.get().copied().flatten()),
                    "regionCpu":w.region_cpu,"region":c.region.as_secs_f64()*1000.,
                    "send":c.send.as_secs_f64()*1000.,
                    "write":w.write.as_secs_f64()*1000.,
                    "commands":(c.send-w.write-w.submit).as_secs_f64()*1000.,
                    "submit":w.submit.as_secs_f64()*1000.,
                    "completionMs":c.gpu.get().map(|d| d.as_secs_f64()*1000.),
                    "tiles":c.tiles,"branch":c.branch
                })
            })
            .collect();
        json!({
            "read":f.read.wall.as_secs_f64()*1000.,"readBytes":f.read.bytes,
            "readCpu":f.read.cpu,"readCalls":f.read.calls,
            "wake":f.timing.pen_start.map(|(at,_)|ms(at)-ms(f.input)),
            "wakeCpu":f.input_cpu.zip(f.timing.pen_start.and_then(|(_,v)|v)).map(|(a,b)|b-a),
            "penCalls":f.timing.calls[0],"composeCalls":f.compositions.len(),
            "presentMs":f.present.zip(f.timing.present_start).map(|(end,(begin,_))|ms(end)-ms(begin)),
            "presentCpu":f.timing.present_cpu,
            "interval":f.elapsed,"point":f.point,"processCpu":f.cpu.map(|v|v[0]),"threadCpu":f.cpu.map(|v|v[1]),
            "changed":changed.len(),"uploads":uploads,"rebuilt":rebuilt.len()+repeats,"repeats":repeats,"dispatches":dispatches,
            "compositions":compositions,
            "input":ms(f.input),"phase":f.phase,"present":f.present.map(ms),"hidden":f.hidden,"accepted":f.accepted,
            "completionAt":f.done.get().copied().map(ms),"status":f.status,"shown":f.shown,
            "penCpu":f.pen_cpu,"pen":f.cost[0],"compose":f.cost[1],"panes":f.cost[2]
        })
    }
}

#[derive(Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Setup,
    Aim,
    Press,
    Move,
    After,
    Last,
    Drain,
}
#[derive(Default)]
pub(super) struct Bench {
    selected: usize,
    legacy: bool,
    stroke_seconds: f32,
    initialized: bool,
    last_cpu: Option<[u64; 2]>,
    stage: Stage,
    frames: Vec<Arc<Sample>>,
    center: Pos2,
    extent: Vec2,
    last: Pos2,
    before: [u8; 4],
    zoom: f32,
    saved: Option<Instant>,
    thumbnail: Option<Instant>,
    previous: Option<Instant>,
    poller: Option<std::sync::mpsc::Sender<()>>,
    noted: Option<Instant>,
}

impl Bench {
    pub(super) fn new() -> Self {
        Self {
            selected: std::env::var("BRUSH_CONDITION").unwrap().parse().unwrap(),
            stroke_seconds: if std::env::var_os("BRUSH_SHORT").is_some() {
                1.
            } else {
                2.
            },
            legacy: !PLAIN && std::env::var_os("BRUSH_POLL").is_some(),
            ..Self::default()
        }
    }
    fn index(&self) -> usize {
        self.selected
    }
    fn condition(&self) -> (u32, u32, usize, u32, bool, usize) {
        let n = self.index();
        let (w, h, layers) = [(3840, 2160, 8), (3840, 2160, 1), (1920, 1080, 8)][(n / 6).min(2)];
        if n == 20 {
            (1920, 1080, 2, 12, false, 1)
        } else if n == 19 {
            (3840, 2160, 8, 200, false, 1)
        } else if n == 18 {
            (3840, 2160, 8, 200, false, 8)
        } else {
            (w, h, layers, [12, 200, 500][n % 3], n % 6 >= 3, 1)
        }
    }
    pub(super) fn input(&mut self, raw: &mut RawInput) {
        let view = raw.viewport();
        let hidden = view.minimized == Some(true) || view.occluded == Some(true);
        let events = &mut raw.events;
        let now = Instant::now();
        let current = if PLAIN { None } else { cpu() };
        let present = PRESENT.take();
        let status = STATUS.replace(4);
        let cost = COST.take();
        let pen_cpu = PEN_CPU.take();
        let timing = TIMING.take();
        let read = render::brush::take_readback();
        let compositions = render::brush::next_frame(
            !PLAIN && matches!(self.stage, Stage::Press | Stage::Move | Stage::After),
        );
        if let Some(f) = self.frames.last_mut()
            && self.stage != Stage::Drain
        {
            let f = Arc::get_mut(f).unwrap();
            f.elapsed = now.duration_since(f.input).as_secs_f64() * 1000.;
            f.cpu = current.zip(self.last_cpu).map(|(end, begin)| {
                [0, 1].map(|i| end[i].saturating_sub(begin[i]) as f64 / 10000.)
            });
            f.accepted = ACCEPTED.get() == INDEX.get();
            f.present = present;
            f.status = status;
            f.cost = cost;
            f.pen_cpu = pen_cpu;
            f.timing = timing;
            f.read = read;
            f.compositions = compositions;
            f.shown = SHOWN.get();
        }
        self.last_cpu = current;
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let phase = match self.stage {
            Stage::Setup | Stage::Drain => return,
            Stage::Last => {
                self.stage = Stage::Drain;
                return;
            }
            Stage::Aim => {
                events.push(Event::PointerMoved(self.center));
                self.last = self.center;
                self.stage = Stage::Press;
                return;
            }
            Stage::Press => {
                self.previous = present;
                events.push(button(self.center, true));
                self.stage = Stage::Move;
                "first"
            }
            Stage::Move => {
                let start = self.frames[0].input;
                let t = now.duration_since(start).as_secs_f32();
                if t >= self.stroke_seconds && self.frames.len() > 1 {
                    events.push(button(self.last, false));
                    self.stage = Stage::After;
                    "release"
                } else {
                    let prev = self
                        .frames
                        .last()
                        .unwrap()
                        .input
                        .duration_since(start)
                        .as_secs_f32();
                    let count = self.condition().5;
                    for i in 1..=count {
                        let a =
                            (prev + (t - prev) * i as f32 / count as f32) * std::f32::consts::TAU;
                        self.last = self.center
                            + vec2(self.extent.x * (2. * a).sin(), self.extent.y * a.sin());
                        events.push(Event::PointerMoved(self.last));
                    }
                    "move"
                }
            }
            Stage::After => "after",
        };
        self.frames.push(Arc::new(Sample {
            timing: Timing::default(),
            read: Default::default(),
            input_cpu: current.map(|v| v[1] as f64 / 10000.),
            elapsed: 0.,
            cpu: None,
            point: [
                (self.last.x - self.center.x) / self.zoom,
                (self.last.y - self.center.y) / self.zoom,
            ],
            accepted: false,
            hidden,
            input: now,
            phase,
            done: Default::default(),
            status: 4,
            present: None,
            shown: 0,
            pen_cpu: None,
            cost: [0.; 3],
            compositions: Vec::new(),
        }));
        INDEX.set(self.frames.len());
    }

    pub(super) fn tick(&mut self, s: &mut Studio, c: &Context, root: &std::path::Path) -> bool {
        if !self.initialized {
            self.initialized = true;
            let state = &s.gpu.as_ref().unwrap().state;
            fs::write(root.join("brush-gpu"), state.adapter.get_info().name).unwrap();
            fs::write(
                root.join("brush-warp"),
                render::is_warp(&state.adapter).to_string(),
            )
            .unwrap();
        }
        if self.legacy && self.poller.is_none() {
            let device = s.gpu.as_ref().unwrap().state.device.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            self.poller = Some(tx);
            std::thread::spawn(move || {
                while matches!(
                    rx.recv_timeout(Duration::from_millis(1)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    let _ = device.poll(wgpu::PollType::Poll);
                }
            });
        }
        if !PLAIN && !self.legacy {
            let _ = s
                .gpu
                .as_ref()
                .unwrap()
                .state
                .device
                .poll(wgpu::PollType::Poll);
        }
        assert!(self.selected < CONDITIONS);
        // 時間切れで止められても、どこで待っていたかを残す。
        if self.noted.is_none_or(|t| t.elapsed().as_secs() >= 1) {
            self.noted = Some(Instant::now());
            let doc = s.doc.as_ref();
            let waiting = |f: &&Arc<Sample>| f.present.is_some() && f.done.get().is_none();
            let note = json!({
                "stage": format!("{:?}", self.stage),
                "frames": self.frames.len(),
                "sinceInput": self.frames.last().map(|f| f.input.elapsed().as_millis() as u64),
                "phase": self.frames.last().map(|f| f.phase),
                "unfinished": self.frames.iter().filter(waiting).count(),
                "saved": self.saved.is_some(),
                "thumbnail": self.thumbnail.is_some(),
                "creating": s.creating.is_some(),
                "ready": doc.map(ready),
                "painting": doc.map(|d| d.painting),
                "refresh": doc.map(|d| d.refresh),
                "images": doc.map(|d| d.thumbs.images.len()),
            });
            fs::write(root.join("brush-waiting"), note.to_string()).unwrap();
        }
        let (w, h, layers, diameter, actual, batch) = self.condition();
        let masked = self.index() == 19;
        let surface = self.index() == 20;
        if self.stage == Stage::Setup {
            if s.creating.is_some() || s.after_save {
                return false;
            }
            if s.doc.is_none() {
                assert!(s.error.is_empty(), "{}", s.error);
                let p = if surface {
                    Project::new("面に描く".into(), w, h).unwrap()
                } else if masked {
                    Project::masked_brush_scene(w, h)
                } else {
                    Project::brush_scene(w, h, layers)
                };
                let mut d = Doc::new(s.projects.join("waves-0"), p, false);
                if surface {
                    super::super::scene::brush_trial(&mut d);
                }
                d.fit();
                d.write(Mode::Create);
                s.creating = Some(d);
                return false;
            }
            let d = s.doc.as_mut().unwrap();
            assert!(!d.failed, "{}", d.error);
            if !ready(d)
                || !d.rect.is_positive()
                || d.thumbs.images.len() != d.editor.project().layers().len()
            {
                return false;
            }
            let ws = d.editor.workspace();
            ws.brush.diameter = diameter as f32;
            ws.brush.color = [231, 38, 62];
            ws.pan = [0.; 2];
            if actual {
                ws.zoom = 1.;
            } else {
                d.fit();
            }
            self.stage = Stage::Aim;
            RATE.set(0);
            self.center = d.rect.center();
            ACCEPTED.set(0);
            SHOWN.set(0);
            INDEX.set(0);
            if !PLAIN {
                watch_present(c);
                c.data_mut(|data| {
                    data.insert_temp(Id::unique("brush-monitor"), Some(notify as Hook));
                });
            }
            fs::write(root.join("brush-step"), "1 / 1").unwrap();
            return false;
        }
        let d = s.doc.as_ref().unwrap();
        assert!(!d.failed && d.error.is_empty(), "{}", d.error);
        if self.stage == Stage::Press {
            let p = d.editor.project();
            self.zoom = p.workspace.zoom;
            self.center = d.rect.center();
            self.extent = d.rect.size().min(vec2(w as f32, h as f32) * self.zoom) * 0.38;
            if masked {
                assert_eq!(d.selected_index(), 4);
                assert!(p.layers()[5].clip && p.layers()[2].mask.is_some());
            }
            {
                self.before = p.layers()[d.selected_index()].pixel(w / 2, h / 2);
            }
            return false;
        }
        if self.stage == Stage::Drain {
            if self.frames.iter().any(|f| {
                (f.present.is_some() && f.done.get().is_none())
                    || f.compositions.iter().any(|c| {
                        c.gpu.get().is_none()
                            || c.work
                                .timestamp
                                .as_ref()
                                .is_some_and(|t| t.result.get().is_none())
                    })
            }) {
                return false;
            }
            let start = self.frames[0].input;
            let ms = |t: Instant| t.duration_since(start).as_secs_f64() * 1000.;
            let frames: Vec<_> = self.frames.iter().map(|f| f.json(start)).collect();
            let mut output = json!({
                "width":w,"height":h,"layers":layers,"diameter":diameter,"actual":actual,
                "zoom":self.zoom,"batch":batch,"repeat":1,"masked":masked,"surface":surface,"condition":self.index(),"frames":frames
            });
            if !PLAIN {
                output["refreshMilliHz"] = json!(RATE.get());
                output["vsync"] = json!(format!(
                    "{:?}",
                    egui_wgpu::WgpuConfiguration::default().surface.present_mode
                ));
                output["saved"] = json!(self.saved.map(ms));
                output["thumbnail"] = json!(self.thumbnail.map(ms));
                output["previous"] = json!(
                    self.previous
                        .map(|t| -start.duration_since(t).as_secs_f64() * 1000.)
                );
            }
            let pending = root.join("trial.tmp");
            fs::write(&pending, output.to_string()).unwrap();
            fs::rename(pending, root.join("trial-0.json")).unwrap();
            return true;
        }
        if self.stage == Stage::After {
            if ready(d) {
                self.saved.get_or_insert_with(Instant::now);
            }
            if d.thumbs.settled(d.revision) {
                self.thumbnail.get_or_insert_with(Instant::now);
            }
            if self.saved.is_some()
                && self.thumbnail.is_some()
                && self.frames.last().is_some_and(|f| f.phase == "after")
                && !d.refresh
            {
                if !surface {
                    assert_ne!(
                        self.before,
                        d.editor.project().layers()[d.selected_index()].pixel(w / 2, h / 2),
                        "線が作品に入りませんでした"
                    );
                }
                if surface {
                    assert!(d.editor.project().items(theo_core::Kind::Paint).any(|i|matches!(i.values.get("faceLines"),Some(theo_core::Value::Points(v)) if !v.is_empty())));
                }
                // このコマの表示時刻は次の入力で回収する。
                self.stage = Stage::Last;
            }
        }
        if !PLAIN && let Some(frame) = self.frames.last() {
            c.data_mut(|data| data.insert_temp(Id::unique("brush-done"), frame.done.clone()));
        }
        false
    }
}
