use super::*;
use serde_json::json;
use theo_core::{Content, Id as Target, Item, Key as Point, Kind, Layer, Op, Value};

const SECONDS: f64 = 10.;

fn scene(dir: PathBuf, condition: &str) -> Doc {
    if condition == "work" {
        let p = theo_core::storage::open(&dir).unwrap();
        let mut d = Doc::new(dir, p, false);
        d.editor.workspace().time = 0.;
        d.fit();
        d.refresh = true;
        return d;
    }
    let layers = condition == "layers";
    let copies = condition == "copies";
    let p = if layers {
        Project::brush_scene(3840, 2160, 8)
    } else {
        assert!(copies || condition == "objects");
        Project::new("格子".into(), 1920, 1080).unwrap()
    };
    let stage = p.selected_stage();
    let mut ops = vec![Op::Set(stage.at("duration"), Value::Time(12.0.into()))];
    let animate = |ops: &mut Vec<Op>, id: Target, x: f64, distance: f64| {
        for (time, value) in [(0., x), (12., x + distance)] {
            ops.push(Op::PutKey(Point::new(
                0,
                id.at("position.x"),
                time.into(),
                Value::Number(value),
            )));
        }
    };
    if layers {
        // 筆の場面の合成方法を残すと、移動前に8枚が1枚にまとめられる。
        for layer in p.layers() {
            ops.push(Op::Set(
                layer.uid().at("blend"),
                Value::Choice("Normal".into()),
            ));
        }
        animate(&mut ops, p.layers()[6].uid(), 0., 960.);
        animate(&mut ops, p.layers()[7].uid(), 0., -720.);
    } else {
        let cam = Target(Kind::Camera, 1);
        let node = Target(Kind::Node, 1);
        let sky = Target(Kind::Sky, 1);
        ops.extend([
            Op::Create(
                Item::new(cam, Some(stage))
                    .with("projection", Value::Choice("orthographic".into()))
                    .with("width", Value::Number(if copies { 48. } else { 12. }))
                    .with("position.y", Value::Number(50.))
                    .with("rotation.x", Value::Number(-90.)),
            ),
            Op::Set(stage.at("camera"), Value::Ref(Some(cam))),
            Op::Create(
                Item::new(sky, Some(stage)).with("ambient", Value::Color([0.24, 0.32, 0.42, 1.])),
            ),
            Op::Set(stage.at("sky"), Value::Ref(Some(sky))),
            Op::Layer(
                Box::new(Layer::screen(2, stage, "3D".into(), Content::Scene3D)),
                1,
            ),
        ]);
        if copies {
            ops.push(Op::Create(
                Item::new(node, Some(stage))
                    .with("op", Value::Choice("array".into()))
                    .with("layout", Value::Choice("grid".into()))
                    .with("columns", Value::Number(40.))
                    .with("copies", Value::Number(1000.)),
            ));
        }
        for n in 0_u64..if copies { 1 } else { 50 } {
            let id = Target(Kind::Object, n + 1);
            let (x, z, dx) = if copies {
                (-22.5, -12., 6.)
            } else {
                let dx = if (n / 10).is_multiple_of(2) {
                    1.8
                } else {
                    -1.8
                };
                ((n % 10) as f64 - 4.5 - dx / 2., (n / 10) as f64 - 2., dx)
            };
            let mut object = Item::new(id, Some(stage))
                .with("shape", Value::Choice("box".into()))
                .with("position.z", Value::Number(z))
                .with("size", Value::Vec3([0.65; 3]));
            if copies {
                object = object.with("pattern", Value::Ref(Some(node)));
            }
            ops.push(Op::Create(object));
            animate(&mut ops, id, x, dx);
        }
    }
    let mut d = Doc::new(dir, p, false);
    d.editor.manual(ops).unwrap();
    d.fit();
    d.refresh = true;
    d
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

struct Sample {
    index: u64,
    at: Instant,
    clock: Duration,
    prepare: Duration,
    send: Duration,
    present: Duration,
    draws: Vec<Option<render::brush::Stamp>>,
}

pub(super) struct Bench {
    setup: Instant,
    start: Option<Instant>,
    fps: f64,
    seconds: f64,
    clock: Duration,
    image: Option<(f64, Duration, Duration)>,
    pending: Option<Sample>,
    shown: Vec<Sample>,
    finished: bool,
    cpu: Option<f64>,
}

impl Run {
    pub(in crate::ui) fn play_start(&self) -> Option<Instant> {
        self.play
            .as_ref()
            .filter(|b| b.running())
            .map(|_| Instant::now())
    }
    pub(in crate::ui) fn play_clock(&mut self, cost: Duration) {
        self.play.as_mut().unwrap().clock += cost;
    }
    pub(in crate::ui) fn play_image_start(&self) -> Option<Instant> {
        let start = self.play_start()?;
        theo_core::eval::measure_values(true);
        Some(start)
    }
    pub(in crate::ui) fn play_image(&mut self, time: f64, cost: Duration) {
        self.play.as_mut().unwrap().image =
            Some((time, cost, theo_core::eval::measure_values(false)));
    }
}

impl Bench {
    pub(super) fn new() -> Self {
        Self {
            setup: Instant::now(),
            start: None,
            fps: 0.,
            seconds: SECONDS,
            clock: Duration::ZERO,
            image: None,
            pending: None,
            shown: vec![],
            finished: false,
            cpu: None,
        }
    }
    pub(super) fn running(&self) -> bool {
        self.start.is_some() && !self.finished
    }

    pub(super) fn input(&mut self) {
        if !self.running() {
            return;
        }
        let shown = brush::take_present();
        theo_core::eval::measure_values(false);
        let scene = render::brush::play_frame(true);
        let work = render::brush::next_frame(true);
        let clock = std::mem::take(&mut self.clock);
        if let Some((time, wall, values)) = self.image.take() {
            let index = (time * self.fps).round() as u64;
            let send = work
                .iter()
                .map(|w| w.send)
                .sum::<Duration>()
                .saturating_sub(scene.prepare);
            let mut draws = scene.draws;
            draws.extend(work.into_iter().map(|w| w.work.timestamp));
            self.pending = Some(Sample {
                index,
                at: Instant::now(),
                clock: clock + values,
                prepare: wall.saturating_sub(values + send),
                send,
                present: Duration::ZERO,
                draws,
            });
        }
        if let Some((at, present)) = shown
            && let Some(mut f) = self.pending.take()
            && f.index > 0
            && self.shown.last().is_none_or(|old| old.index < f.index)
            && at.duration_since(self.start.unwrap()).as_secs_f64() <= self.seconds
        {
            f.at = at;
            f.present = present;
            self.shown.push(f);
        }
    }

    pub(super) fn tick(&mut self, s: &mut Studio, c: &Context, root: &std::path::Path) -> bool {
        let Some(d) = s.doc.as_mut() else {
            brush::watch_present(c);
            s.doc = Some(scene(
                s.projects.join("grid"),
                &env::var("PLAY_CONDITION").unwrap(),
            ));
            c.request_repaint();
            return false;
        };
        assert!(!d.failed && d.error.is_empty(), "{}", d.error);
        let Some(start) = self.start else {
            assert!(
                self.setup.elapsed().as_secs() < 60,
                "初めの提示を確認できません"
            );
            if brush::take_present().is_none()
                || d.refresh
                || d.texture.is_none()
                || !d.rect.is_positive()
                // 縮小図は、レイヤーの欄が見えている時だけ作られる。
                || !(d.thumbs.settled(d.revision) || self.setup.elapsed().as_secs() > 5)
            {
                return false;
            }
            self.fps = super::super::motion::fps(d.editor.project());
            // 折り返すとコマの番号が戻るので、短い作品は終わりの手前で止める。
            let end = super::super::motion::duration(d.editor.project());
            self.seconds = SECONDS.min(end - 1. / self.fps);
            super::super::motion::play(d);
            c.request_repaint();
            self.cpu = theo_core::priority::app_cpu_ms();
            self.start = Some(Instant::now());
            return false;
        };
        if start.elapsed().as_secs_f64() < self.seconds {
            return false;
        }
        if !self.finished {
            self.finished = true;
            self.cpu = self
                .cpu
                .zip(theo_core::priority::app_cpu_ms())
                .map(|(from, to)| to - from);
            super::super::motion::play(d);
            theo_core::eval::measure_values(false);
            render::brush::play_frame(false);
            render::brush::next_frame(false);
        }
        let _ = s
            .gpu
            .as_ref()
            .unwrap()
            .state
            .device
            .poll(wgpu::PollType::Poll);
        if start.elapsed().as_secs_f64() < self.seconds + 2.
            && self
                .shown
                .iter()
                .flat_map(|f| f.draws.iter().flatten())
                .any(|t| t.result.get().is_none())
        {
            c.request_repaint();
            return false;
        }
        let frames: Vec<_> = self
            .shown
            .iter()
            .map(|f| {
                let gpu: Option<f64> = f
                    .draws
                    .iter()
                    .map(|t| t.as_ref()?.result.get().copied().flatten())
                    .sum();
                json!({
                    "index": f.index - 1,
                    "at": ms(f.at.duration_since(start)),
                    "clock": ms(f.clock),
                    "prepare": ms(f.prepare),
                    "send": ms(f.send),
                    "gpu": gpu.filter(|_| !f.draws.is_empty()),
                    "present": ms(f.present)
                })
            })
            .collect();
        // 0秒の絵は準備中に提示済み。両端を除いた作品のコマを数える。
        let expected = (self.seconds * self.fps).ceil() as u64 - 1;
        let report = json!({
            "setup": ms(start.duration_since(self.setup)),
            "fps": self.fps,
            "expected": expected,
            "cpu": self.cpu,
            "cores": std::thread::available_parallelism().map_or(1, |n| n.get()),
            "frames": frames
        });
        fs::write(root.join("play.json"), report.to_string()).unwrap();
        // 測る作品は保存していない。残すと、閉じる時に保存を聞く画面で止まる。
        s.doc = None;
        true
    }
}
