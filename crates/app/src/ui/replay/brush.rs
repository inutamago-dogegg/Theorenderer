use super::*;
use serde_json::json;
use std::{cell::Cell, sync::OnceLock};

const CONDITIONS: usize = 21;
const SHORT: [usize; 6] = [1, 4, 3, 2, 19, 20];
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
thread_local! {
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
fn notify(status: u8, at: Instant, rate: u32) {
    if status == 1 {
        RATE.set(rate);
    } else {
        STATUS.set(status);
        if status == 0 {
            PRESENT.set(Some(at));
        }
    }
}
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) fn accepted() {
    ACCEPTED.set(INDEX.get());
}
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) struct Timer(usize, Instant, Option<f64>);
#[cfg(not(feature = "brush-plain"))]
pub(in crate::ui) fn timer(part: usize) -> Timer {
    Timer(
        part,
        Instant::now(),
        (part == 0).then(theo_core::priority::cpu_ms).flatten(),
    )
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
        if self.0 == 1 {
            SHOWN.set(ACCEPTED.get());
        }
    }
}

struct Sample {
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
                    "regionCpu":w.region_cpu,"region":c.region.as_secs_f64()*1000.,
                    "send":c.send.as_secs_f64()*1000.,
                    "write":w.write.as_secs_f64()*1000.,
                    "commands":(c.send-w.write-w.submit).as_secs_f64()*1000.,
                    "submit":w.submit.as_secs_f64()*1000.,
                    "gpu":c.gpu.get().map(|d| d.as_secs_f64()*1000.),
                    "tiles":c.tiles,"branch":c.branch
                })
            })
            .collect();
        json!({
            "interval":f.elapsed,"point":f.point,"processCpu":f.cpu.map(|v|v[0]),"threadCpu":f.cpu.map(|v|v[1]),
            "changed":changed.len(),"uploads":uploads,"rebuilt":rebuilt.len()+repeats,"repeats":repeats,"dispatches":dispatches,
            "compositions":compositions,
            "input":ms(f.input),"phase":f.phase,"present":f.present.map(ms),"hidden":f.hidden,"accepted":f.accepted,
            "gpu":f.done.get().copied().map(ms),"status":f.status,"shown":f.shown,
            "penCpu":f.pen_cpu,"pen":f.cost[0],"compose":f.cost[1],"panes":f.cost[2]
        })
    }
}

#[derive(Default, PartialEq)]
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
    trial: usize,
    short: bool,
    legacy: bool,
    initialized: bool,
    last_cpu: Option<[u64; 2]>,
    journal: Option<std::sync::mpsc::Sender<(usize, Instant, Arc<Sample>)>>,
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
    hidden: bool,
    poller: Option<std::sync::mpsc::Sender<()>>,
}

impl Bench {
    pub(super) fn new() -> Self {
        Self {
            short: std::env::var_os("BRUSH_SHORT").is_some(),
            legacy: !PLAIN && std::env::var_os("BRUSH_POLL").is_some(),
            ..Self::default()
        }
    }
    fn index(&self) -> usize {
        if self.short {
            SHORT[self.trial]
        } else {
            self.trial % CONDITIONS
        }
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
        let start = self.frames.first().map(|f| f.input).unwrap_or(now);
        let present = PRESENT.take();
        let status = STATUS.replace(4);
        let cost = COST.take();
        let pen_cpu = PEN_CPU.take();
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
            f.compositions = compositions;
            f.shown = SHOWN.get();
            if let Some(tx) = &self.journal {
                tx.send((self.trial, start, self.frames.last().unwrap().clone()))
                    .unwrap();
            }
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
                if t >= 2. && self.frames.len() > 1 {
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
        let hidden = c.input(|i| {
            let view = i.viewport();
            view.minimized == Some(true) || view.occluded == Some(true)
        });
        if self.hidden != hidden {
            self.hidden = hidden;
            fs::write(
                root.join("brush-window"),
                if hidden {
                    "最小化または遮蔽"
                } else {
                    "再表示"
                },
            )
            .unwrap();
        }
        if !self.initialized {
            self.initialized = true;
            let file = root.join("frames.jsonl");
            let (sender, receiver) = std::sync::mpsc::channel();
            self.journal = Some(sender);
            std::thread::spawn(move || {
                use std::io::Write;
                let mut file = fs::File::create(file).unwrap();
                for (trial, start, frame) in receiver {
                    writeln!(file, "{}", json!([trial, frame.json(start)])).unwrap();
                }
            });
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
        let total = if self.short {
            SHORT.len()
        } else {
            CONDITIONS * 3
        };
        let (w, h, layers, diameter, actual, batch) = self.condition();
        let masked = self.index() == 19;
        let surface = self.index() == 20;
        let repeat = self.trial / CONDITIONS;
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
                let mut d = Doc::new(s.projects.join(format!("waves-{}", self.trial)), p, false);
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
            ws.brush.color = [[231, 38, 62], [12, 42, 87], [255, 207, 45]][self.trial % 3];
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
                c.data_mut(|data| {
                    data.insert_temp(Id::unique("brush-present"), notify as Hook);
                    data.insert_temp(Id::unique("brush-monitor"), Some(notify as Hook));
                });
            }
            fs::write(
                root.join("brush-step"),
                format!("{} / {total}", self.trial + 1),
            )
            .unwrap();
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
            if self.trial == 0 || masked {
                self.before = p.layers()[d.selected_index()].pixel(w / 2, h / 2);
            }
            return false;
        }
        if self.stage == Stage::Drain {
            if self.frames.iter().any(|f| {
                (f.present.is_some() && f.done.get().is_none())
                    || f.compositions.iter().any(|c| c.gpu.get().is_none())
            }) {
                return false;
            }
            let start = self.frames[0].input;
            let ms = |t: Instant| t.duration_since(start).as_secs_f64() * 1000.;
            let frames: Vec<_> = self.frames.iter().map(|f| f.json(start)).collect();
            let mut output = json!({
                "width":w,"height":h,"layers":layers,"diameter":diameter,"actual":actual,
                "zoom":self.zoom,"batch":batch,"repeat":repeat+1,"masked":masked,"surface":surface,"condition":self.index(),"frames":frames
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
            fs::rename(pending, root.join(format!("trial-{}.json", self.trial))).unwrap();
            self.trial += 1;
            self.frames.clear();
            self.saved = None;
            self.thumbnail = None;
            self.stage = Stage::Setup;
            if self.trial == total {
                return true;
            }
            let next = self.condition();
            if masked || self.index() == 19 || (next.0, next.1, next.2) != (w, h, layers) {
                s.leave(Exit::Home);
            }
            return false;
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
                if self.trial == 0 || masked {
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
