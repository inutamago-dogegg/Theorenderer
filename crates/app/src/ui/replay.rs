//! Real eframe input replay. Brush also prepares its own large test documents.
use super::*;
use std::{collections::VecDeque, time::Instant};
thread_local! {
    static CHECKING_IME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn reject_ime_action(action: &str) {
    assert!(!CHECKING_IME.get(), "変換中に{action}が実行されました");
}

pub(super) fn count_sample(ctx: &Context) {
    ctx.data_mut(|data| {
        let id = Id::unique("pen-samples");
        if let Some(n) = data.get_temp::<usize>(id) {
            data.insert_temp(id, n + 1);
        }
    });
}

pub(super) fn field(name: &'static str, r: &Response, value: &str) {
    mark(name, r);
    if r.has_focus() {
        r.ctx
            .data_mut(|d| d.insert_temp(Id::unique("input-field"), (name, value.to_owned())));
    }
}

pub(super) fn mark(name: &str, r: &Response) {
    let hovered = r.hovered();
    r.ctx.data_mut(|d| {
        d.insert_temp(Id::unique(("replay", name)), r.rect);
        d.insert_temp(Id::unique(("replay-hover", name)), hovered);
    });
}
pub(super) fn click_position(c: &Context, name: &str, doc: Option<&Doc>) -> Option<Pos2> {
    let target = if name == "diameter" {
        if doc?.editor.project().workspace.brush.erase {
            "消しゴムの太さ"
        } else {
            "筆の太さ"
        }
    } else {
        name
    };
    let r = c.data_mut(|d| d.get_temp::<Rect>(Id::unique(("replay", target))))?;
    Some(match name {
        "tools-tab" => r.right_center() - vec2(10., 0.),
        "案の濃さ" => r.left_center() + vec2(57., 0.),
        "diameter" => r.right_center() - vec2(18., 0.),
        "筆の太さ" => r.left_center() + vec2(55., 0.),
        _ => r.center(),
    })
}
#[derive(Debug, Clone, Copy)]
enum Step {
    #[cfg(windows)]
    Input(input::Action),
    #[cfg(windows)]
    Walk(walk::Action),
    Double(&'static str),
    PasteReference,
    /// 画面の言葉で押す所を探す。
    Tap(&'static str),
    Slide(&'static str, f32),
    /// 名前の無い所を、窓の中の位置で押して引く。
    Point(Pos2, Pos2, PointerButton),
    /// 右クリックで一覧を開く。
    Right(&'static str),
    Bring(&'static str),
    Keep,
    Same,
    Reorder,
    Fade,
    Named(&'static str),
    ProjectName(&'static str),
    Color(&'static str),
    Diameter(&'static str),
    Line((i32, i32), (i32, i32)),
    Ink(&'static str),
    Pick,
    Click(&'static str),
    Text(&'static str),
    Press(Key),
    Stroke(i32),
    Check(&'static str, fn(&Doc) -> bool),
    Shot(&'static str),
    Scale(u32),
    Zoom,
    Pan,
    AskSize(u32, u32),
    Resize,
    Close,
    Compare(&'static str),
    Kill,
    Home,
    New,
    Focus,
}
use Step::*;
fn ink(d: &Doc, y: i32) -> bool {
    let p = d.editor.project();
    let (w, h) = p.size();
    p.layers()
        .iter()
        .find(|l| l.id == p.workspace.selected)
        .unwrap()
        .pixel(w / 2, (h as i32 / 2 + y) as u32)[3]
        > 0
}
fn ready(d: &Doc) -> bool {
    !d.waiting() && !d.needs_write && !d.painting && !d.failed
}
pub(super) struct Run {
    play: Option<play::Bench>,
    brush: Option<brush::Bench>,
    root: PathBuf,
    phase: String,
    steps: VecDeque<Step>,
    queue: VecDeque<Vec<Event>>,
    double_time: Option<f64>,
    start: Instant,
    last: Option<(Project, serde_json::Value)>,
    shot: bool,
    close: bool,
    initial: f32,
    settled: (f32, u32),
    aim: Option<Rect>,
    files: Vec<PathBuf>,
    played: Vec<Instant>,
    width: f32,
    done: bool,
    followed: usize,
    #[cfg(windows)]
    probe: input::Probe,
    #[cfg(windows)]
    gate: input::Gate,
    #[cfg(windows)]
    walk: walk::State,
}
// Every mark in the landscape goes through the same controls and pointer events.
#[cfg(not(test))]
mod ask;
pub(super) mod brush;
pub(super) mod compare;
mod craft;
mod drawing;
#[cfg(windows)]
mod input;
mod motion;
mod nodes;
mod p0;
mod piece;
mod play;
mod references;
pub(super) mod research;
mod scene;
#[cfg(windows)]
mod walk;

fn new_work(steps: &mut Vec<Step>) {
    steps.extend([
        Click("新しい作品"),
        New,
        Press(Key::Enter),
        Check("作品1", |d| {
            let project = d.editor.project();
            ready(d) && project.name == "作品1" && project.layers().len() == 1
        }),
    ]);
}

impl Run {
    pub(super) fn new() -> Option<Self> {
        let root = PathBuf::from(env::var_os("THEORENDERER_REPLAY")?);
        let log = root.join("panic.txt");
        std::panic::set_hook(Box::new(move |info| {
            let _ = fs::write(&log, info.to_string());
        }));
        let phase = env::var("REPLAY_PHASE").unwrap();
        let mut steps = vec![Scale(100), Home];
        match phase.as_str() {
            "brush" | "play" => steps.push(Close),
            #[cfg(windows)]
            "input" => input::steps(&mut steps),
            #[cfg(windows)]
            "walk" => walk::steps(&mut steps),
            "scene" => scene::steps(&mut steps),
            "drawing" => drawing::steps(&mut steps),
            "motion" => motion::steps(&mut steps),
            "craft" => craft::steps(&mut steps),
            "piece" => {
                steps.push(AskSize(1280, 800));
                piece::steps(&mut steps)
            }
            "nodes" => nodes::steps(&mut steps),
            "research" => research::steps(&mut steps),
            "references" => references::steps(&mut steps),
            "compare" => compare::steps(&mut steps),
            #[cfg(not(test))]
            "ask" => ask::steps(&mut steps),
            _ => steps = p0::steps(&phase, steps),
        }
        Some(Self {
            brush: (phase == "brush").then(brush::Bench::new),
            play: (phase == "play").then(play::Bench::new),
            root,
            phase,
            steps: steps.into(),
            queue: Default::default(),
            double_time: None,
            start: Instant::now(),
            last: None,
            shot: false,
            close: false,
            initial: 0.,
            settled: (0., 0),
            aim: None,
            files: vec![],
            played: vec![],
            width: 0.,
            done: false,
            followed: 0,
            #[cfg(windows)]
            probe: Default::default(),
            #[cfg(windows)]
            gate: Default::default(),
            #[cfg(windows)]
            walk: Default::default(),
        })
    }
    #[cfg(windows)]
    pub(super) fn is_input_probe(&self) -> bool {
        matches!(self.phase.as_str(), "input" | "walk")
    }
    pub(super) fn input(&mut self, i: &mut RawInput) {
        #[cfg(windows)]
        if self.is_input_probe() {
            if self.probe.native {
                self.probe.receive(i);
                return;
            }
            // 前面になるまで操作を取り出さず、実際の入力も混ぜない。
            if !self.gate.ready || input::active_test_window().is_none() {
                i.events.clear();
                return;
            }
            if !self.gate.started && !self.queue.is_empty() {
                self.input_time("最初の操作");
                self.gate.started = true;
            }
        }
        i.events = self.queue.pop_front().unwrap_or_default();
        i.dropped_files.extend(
            self.files
                .drain(..)
                .map(|p| std::sync::Arc::new(incoming::Pasted(p)) as _),
        );
        if let Some(b) = &mut self.play {
            b.input();
        }
        if let Some(b) = &mut self.brush {
            b.input(i);
        }
        if let Some(previous) = self.double_time {
            let time = click_time(previous, i.time);
            i.time = Some(time);
            self.double_time = (!self.queue.is_empty()).then_some(time);
        }
        let mods = i
            .events
            .iter()
            .find_map(|e| {
                if let Event::Key { modifiers, .. } | Event::PointerButton { modifiers, .. } = e {
                    Some(*modifiers)
                } else {
                    None
                }
            })
            .unwrap_or_default();
        i.events.insert(0, Event::ModifiersChanged(mods));
        i.focused = true;
        if self.close {
            i.viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .events
                .push(ViewportEvent::Close);
            self.close = false;
        }
    }
    fn drag(&mut self, a: Pos2, b: Pos2, button: PointerButton) {
        self.queue.push_back(vec![Event::PointerMoved(a)]);
        for pressed in [true, false] {
            let pos = if pressed { a } else { b };
            if !pressed && a != b {
                self.queue.push_back(vec![Event::PointerMoved(b)]);
            }
            self.queue.push_back(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
    fn path(&self, s: &str) -> PathBuf {
        self.root.join(format!("{}-{s}", self.phase))
    }
    fn state(&self, d: &Doc) -> serde_json::Value {
        let mut w = d.editor.project().workspace.clone();
        let panes = d.dock.iter_all_nodes().filter_map(|(_,node)| {
 let r=node.rect()?;
 Some(serde_json::json!({"tabs":node.tabs(),"rect":[r.left(),r.top(),r.width(),r.height()]}))
}).collect::<Vec<_>>();
        w.layout = serde_json::json!({"hand":d.hand,"panes":panes});
        serde_json::to_value(w).unwrap()
    }
    fn snapshot(&self, s: &Studio, p: &Project, state: &serde_json::Value) -> Option<()> {
        fs::write(
            self.path("rgba"),
            s.gpu
                .as_ref()
                .unwrap()
                .renderer
                .try_frame(p, p.workspace.time)?
                .unwrap(),
        )
        .unwrap();
        fs::write(self.path("state.json"), state.to_string()).unwrap();
        Some(())
    }
    fn compare(&self, s: &Studio, d: &Doc, prev: &str) -> Option<()> {
        let p = d.editor.project();
        assert_eq!(p.name, "夕映えの湖");
        let frame = s
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .try_frame(p, p.workspace.time)?
            .unwrap();
        assert!(
            frame == fs::read(self.root.join(format!("{prev}-rgba"))).unwrap(),
            "composite"
        );
        let old: serde_json::Value = serde_json::from_slice(
            &fs::read(self.root.join(format!("{prev}-state.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(old, self.state(d));
        let file = self.path("cli.png");
        let result = std::process::Command::new(env::current_exe().unwrap())
            .env_remove("THEORENDERER_REPLAY")
            .arg("render")
            .arg(&d.path)
            .args(["--time", "0", "--out"])
            .arg(&file)
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result);
        let mut png = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()))
            .read_info()
            .unwrap();
        let mut bytes = vec![0; frame.len()];
        let info = png.next_frame(&mut bytes).unwrap();
        assert_eq!((info.width, info.height), p.size());
        assert!(frame == bytes, "CLI pixels");
        fs::write(self.path("matched"), frame.len().to_string()).unwrap();
        Some(())
    }
    pub(super) fn tick(&mut self, s: &mut Studio, c: &Context) {
        #[cfg(windows)]
        if self.phase == "walk" {
            self.walk_tick(s, c);
            return;
        }
        self.advance(s, c);
    }
    fn advance(&mut self, s: &mut Studio, c: &Context) {
        if self.play.as_ref().is_none_or(|b| !b.running()) {
            c.request_repaint_after(Duration::from_millis(15));
        }
        if s.quit && self.steps.is_empty() {
            fs::write(self.path("close"), "").unwrap();
        }
        if self.done {
            return;
        }
        if let Some((p, state)) = &self.last {
            if self.snapshot(s, p, state).is_none() {
                return;
            }
            self.last = None;
        }
        if self.phase == "piece"
            && self.queue.is_empty()
            && matches!(self.steps.front(), Some(Close))
            && let Some(more) = piece::follow(&mut self.followed)
        {
            if more.is_empty() {
                motion::listen(c);
                let _ = fs::write(self.path("step"), "続きを待つ");
                let _ = fs::write(self.path("words.txt"), motion::places(c));
                self.start = Instant::now();
                return;
            }
            self.steps.pop_front();
            self.steps.extend(more);
            self.steps.push_back(Close);
            self.start = Instant::now();
        }
        let Some(&step) = self.steps.front() else {
            return;
        };
        if matches!(
            self.phase.as_str(),
            "motion" | "references" | "craft" | "piece" | "ask"
        ) {
            motion::listen(c);
        }
        if self.phase == "motion" {
            if s.doc.as_ref().is_some_and(|d| d.state.playing) {
                self.played.push(Instant::now());
            } else if !self.played.is_empty() {
                fs::write(self.path("pace"), motion::pace(&self.played)).unwrap();
                self.played.clear();
            }
        }
        if matches!(step, Close)
            && let Some(b) = &mut self.play
        {
            if !b.tick(s, c, &self.root) {
                return;
            }
            self.play = None;
            self.start = Instant::now();
        }
        if matches!(step, Close)
            && let Some(b) = &mut self.brush
        {
            c.request_repaint();
            if !b.tick(s, c, &self.root) {
                return;
            }
            self.brush = None;
            self.start = Instant::now();
        }
        #[cfg(windows)]
        if self.is_input_probe() && !self.ensure_front() {
            return;
        }
        // 本物のCodexの返事と書き出しは、一度に五分まで待つ。
        let limit = if let Ok(limit) = env::var("REPLAY_LIMIT") {
            limit.parse().unwrap()
        } else if matches!(self.phase.as_str(), "ask" | "craft" | "piece") {
            300
        } else {
            60
        };
        if env::var_os("REPLAY_FOLLOW").is_some()
            && self.start.elapsed() > Duration::from_secs(limit)
        {
            // 押せなかった所を記録し、次の行へ進む。
            let error = s.doc.as_ref().map(|d| d.error.clone());
            let _ = fs::write(self.path("missed"), format!("{step:?} {error:?}"));
            self.shot = false;
            self.steps.pop_front();
            self.start = Instant::now();
            return;
        }
        if self.phase != "research" && self.start.elapsed() > Duration::from_secs(limit) {
            panic!(
                "timeout {step:?} {} {:?} {:?}",
                s.error,
                motion::words(c),
                s.doc.as_ref().map(|d| (
                    &d.error,
                    d.renaming,
                    &d.editor.project().workspace.brush,
                    d.editor
                        .project()
                        .layers()
                        .iter()
                        .map(|l| &l.name)
                        .collect::<Vec<_>>()
                ))
            );
        }
        #[cfg(windows)]
        if let Some(expected) = self.probe.tool {
            let d = s.doc.as_ref().unwrap();
            // 資料の言葉は、変換が終わるとメモになり、作品の版が一つ進む。
            let noted = matches!(step, Input(input::Action::Verify("資料の言葉")))
                && !s.ime
                && d.revision == expected.3 + 1;
            assert_eq!(
                expected,
                (
                    d.state.drawing.mode,
                    d.editor.project().workspace.brush.erase,
                    d.state.playing,
                    d.revision - u64::from(noted)
                )
            );
            if let Input(input::Action::Verify(label)) = step {
                let active = c.data_mut(|data| {
                    data.get_temp::<(&'static str, String)>(Id::unique("input-field"))
                });
                assert_eq!(active.as_ref().map(|f| f.0), Some(label));
                if s.ime {
                    let (rect, cursor) = c.output(|o| {
                        let ime = o.ime.as_ref().unwrap();
                        (ime.rect, ime.cursor_rect)
                    });
                    assert!(rect.expand(2.).contains(cursor.center()));
                    if !self.probe.recorded {
                        self.log_input(format!("{label} 変換中 欄={rect:?} 候補位置={cursor:?}"));
                        self.probe.recorded = true;
                    }
                }
            }
        }
        if !self.queue.is_empty() {
            return;
        }
        let doc = s.doc.as_ref();
        if !self.shot && !matches!(step, Close) {
            fs::write(
                self.path("step"),
                if let Check(label, _) = step {
                    label.to_string()
                } else {
                    format!("{step:?}")
                },
            )
            .unwrap();
        }
        match step {
            #[cfg(windows)]
            Walk(action) => {
                if !self.walk_step(action, s, c) {
                    return;
                }
            }
            #[cfg(windows)]
            Input(action) => {
                if !self.input_step(action, s, c) {
                    return;
                }
            }
            PasteReference => {
                self.queue.push_back(vec![
                    Event::PointerMoved(pos2(350., 240.)),
                    Event::PasteImage(std::sync::Arc::new(ColorImage::filled(
                        [320, 180],
                        Color32::from_rgb(80, 120, 180),
                    ))),
                ]);
            }
            Home => {
                if doc.is_some() || s.dialog.is_some() {
                    return;
                }
                let info = s.gpu.as_ref().unwrap().state.adapter.get_info();
                fs::write(self.path("gpu"), &info.name).unwrap();
                assert!(
                    env::var_os("BRUSH_SOFT").is_some()
                        || matches!(
                            info.device_type,
                            wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
                        )
                );
            }
            New => {
                if s.dialog != Some(Dialog::New) || s.form.pending.is_some() {
                    return;
                }
            }
            Focus => {
                if !c.memory(|m| m.has_focus(Id::unique("rename"))) {
                    return;
                }
            }
            Scale(n) => {
                let scale = n as f32 / 100.;
                if (c.pixels_per_point() - scale).abs() > 0.001 {
                    c.set_pixels_per_point(scale);
                    return;
                }
            }
            Double(name) => {
                if self.start.elapsed() < Duration::from_millis(350) {
                    return;
                }
                let Some(pos) = click_position(c, name, doc) else {
                    return;
                };
                self.double_time = Some(c.input(|i| i.time));
                for _ in 0..2 {
                    self.drag(pos, pos, PointerButton::Primary);
                }
            }
            Tap(name) | Slide(name, _) | Right(name) => {
                // 出たばかりの欄は次の描画で動くので、同じ所に二度見えてから押す。
                let seen = motion::find(c, name);
                if seen.is_none() || self.aim != seen {
                    self.aim = seen;
                    c.request_repaint();
                    return;
                }
                self.aim = None;
                let a = seen.unwrap().center();
                let b = if let Slide(_, x) = step {
                    a + vec2(x, 0.)
                } else {
                    a
                };
                self.queue.push_back(vec![Event::PointerMoved(a)]);
                let button = if matches!(step, Right(_)) {
                    PointerButton::Secondary
                } else {
                    PointerButton::Primary
                };
                self.drag(a, b, button);
                // 押した後の並びが落ち着くまで待つ。
                self.queue.extend([vec![], vec![], vec![]]);
            }
            Point(a, b, button) => {
                self.drag(a, b, button);
                self.queue.extend([vec![], vec![], vec![]]);
            }
            Bring(name) => {
                let path = if name.ends_with("mp4") {
                    craft::exported(&doc.unwrap().path, name).expect(name)
                } else {
                    let path = self.root.join(name);
                    fs::write(&path, craft::material(name)).unwrap();
                    path
                };
                self.queue
                    .push_back(vec![Event::PointerMoved(doc.unwrap().rect.center())]);
                self.files.push(path);
            }
            Keep | Same => {
                let Some(d) = doc.filter(|d| ready(d)) else {
                    return;
                };
                let p = d.editor.project();
                let gpu = s.gpu.as_ref().unwrap();
                let Some(frame) = gpu.renderer.try_frame(p, p.workspace.time) else {
                    return;
                };
                let file = self.path("rgba");
                if matches!(step, Keep) {
                    fs::write(file, frame.unwrap()).unwrap();
                } else {
                    assert!(frame.unwrap() == fs::read(file).unwrap(), "開き直した絵");
                }
            }
            Reorder | Fade => {
                let rect = |name: &str| {
                    c.data_mut(|d| d.get_temp::<Rect>(Id::unique(("replay", name))))
                        .unwrap()
                };
                let (a, b) = if matches!(step, Reorder) {
                    (
                        rect("row2").center(),
                        rect("row1").center_bottom() - vec2(0., 4.),
                    )
                } else {
                    let l = rect("レイヤーの不透明度").left_center();
                    (l + vec2(118., 0.), l + vec2(45., 0.))
                };
                self.drag(a, b, PointerButton::Primary);
            }
            ProjectName(name) => {
                let Some(d) = doc else { return };
                if !ready(d) || d.editor.project().name != name {
                    return;
                }
            }
            Named(name) => {
                let Some(d) = doc else { return };
                if d.editor.project().layers()[d.selected_index()].name != name {
                    return;
                }
            }
            Color(hex) => {
                let rgb = doc.unwrap().editor.project().workspace.brush.color;
                if format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]) != hex {
                    return;
                }
            }
            Diameter(size) => {
                if doc.unwrap().editor.project().workspace.brush.diameter
                    != size.parse::<f32>().unwrap()
                {
                    return;
                }
            }
            Ink(path) => {
                let d = doc.unwrap();
                let w = &d.editor.project().workspace;
                let values: Vec<f32> = path
                    .split_whitespace()
                    .map(|n| n.parse().unwrap())
                    .collect();
                let points: Vec<_> = values
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|v| {
                        d.rect.center()
                            + Vec2::from(w.pan)
                            + vec2(v[0] - 960., v[1] - 540.) * w.zoom / c.pixels_per_point()
                    })
                    .collect();
                self.drag(points[0], *points.last().unwrap(), PointerButton::Primary);
                let release = self.queue.split_off(2);
                self.queue.extend(
                    points[1..points.len() - 1]
                        .iter()
                        .map(|&p| vec![Event::PointerMoved(p)]),
                );
                self.queue.extend(release);
            }
            Line(a, b) => {
                let d = doc.unwrap();
                let w = &d.editor.project().workspace;
                let point = |(x, y): (i32, i32)| {
                    d.rect.center()
                        + Vec2::from(w.pan)
                        + vec2(x as f32, y as f32) * w.zoom / c.pixels_per_point()
                };
                self.drag(point(a), point(b), PointerButton::Primary);
            }
            Pick => {
                let d = doc.unwrap();
                let w = &d.editor.project().workspace;
                let pos = d.rect.center() + vec2(320., -174.) * w.zoom;
                self.queue.push_back(vec![Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    self.queue.push_back(vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::ALT,
                    }]);
                }
            }
            Click(name) => {
                let Some(a) = click_position(c, name, doc) else {
                    return;
                };
                // 画面を切り替えた直後は、パネルの配置が次の描画で変わる。
                // 今の中心に移動し、ボタン自身が反応してから押す。
                // 追加メニューも初回のサイズ計測後に表示位置が変わる。
                if matches!(self.phase.as_str(), "nodes" | "research" | "walk" | "ask")
                    || matches!(name, "layer-add-menu" | "add")
                {
                    let hovered =
                        c.data_mut(|d| d.remove_temp::<bool>(Id::unique(("replay-hover", name))));
                    if hovered != Some(true) || c.pointer_hover_pos() != Some(a) {
                        self.queue.push_back(vec![Event::PointerMoved(a)]);
                        return;
                    }
                }
                self.drag(a, a, PointerButton::Primary);
            }
            Text(t) => {
                if matches!(
                    t,
                    "Undo" | "道具を表示" | "保存時の状態に戻す" | "案を捨てる"
                ) && (s.dialog != Some(Dialog::Commands) || s.focus)
                {
                    return;
                }
                if t == "夕映えの湖" && !c.memory(|m| m.has_focus(Id::unique("project-title")))
                {
                    return;
                }
                self.queue.push_back(vec![Event::Text(t.into())])
            }
            Press(key) => {
                let modifiers = if matches!(key, Key::K | Key::S | Key::Z | Key::Y | Key::A) {
                    Modifiers {
                        ctrl: !cfg!(target_os = "macos"),
                        mac_cmd: cfg!(target_os = "macos"),
                        command: true,
                        ..Default::default()
                    }
                } else {
                    Modifiers::NONE
                };
                self.queue.push_back(
                    [true, false]
                        .into_iter()
                        .map(|pressed| Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers,
                        })
                        .collect(),
                );
            }
            Check(_, test) => {
                if !doc.is_some_and(test) || s.dialog.is_some() {
                    return;
                }
            }
            Stroke(y) => {
                let d = doc.unwrap();
                let w = &d.editor.project().workspace;
                let center = d.rect.center() + Vec2::from(w.pan) + vec2(0., y as f32 * w.zoom);
                self.drag(
                    center - vec2(110., 0.),
                    center + vec2(110., 0.),
                    PointerButton::Primary,
                );
            }
            AskSize(w, h) => {
                let size = vec2(w as f32, h as f32);
                if (c.content_rect().size() - size).length() > 0.5 {
                    c.send_viewport_cmd(ViewportCommand::InnerSize(size));
                    return;
                }
            }
            Resize => {
                let d = doc.unwrap();
                if self.width == 0. {
                    self.width = d.rect.width();
                    let a = d.rect.right_center() + vec2(3., 0.);
                    self.drag(a, a - vec2(48., 0.), PointerButton::Primary);
                    return;
                }
                if d.rect.width() >= self.width - 20. {
                    return;
                }
            }
            Zoom => {
                let d = doc.unwrap();
                if self.initial == 0. {
                    self.initial = d.editor.project().workspace.zoom;
                    self.queue.push_back(vec![
                        Event::PointerMoved(d.rect.center()),
                        Event::MouseWheel {
                            unit: MouseWheelUnit::Point,
                            phase: TouchPhase::Move,
                            source: MouseWheelSource::Wheel,
                            delta: vec2(0., 60.),
                            modifiers: Modifiers::NONE,
                        },
                    ]);
                    return;
                }
                // ホイールの残りは数枚かけて効くので、倍率が動かなくなるまで次へ進まない。
                let zoom = d.editor.project().workspace.zoom;
                if zoom <= self.initial || self.settled.0 != zoom {
                    self.settled = (zoom, 0);
                    return;
                }
                self.settled.1 += 1;
                if self.settled.1 < 20 {
                    return;
                }
            }
            Pan => {
                let d = doc.unwrap();
                let a = d.rect.center();
                if d.editor.project().workspace.pan[0] < 10. {
                    self.drag(a, a + vec2(26., 18.), PointerButton::Middle);
                    return;
                }
            }
            Shot(name) => {
                // 開いた一覧が現れきるのを待つ。
                if matches!(self.phase.as_str(), "motion" | "craft" | "piece")
                    && self.start.elapsed() < Duration::from_millis(400)
                {
                    c.request_repaint();
                    return;
                }
                if name.starts_with("work-") && !doc.is_some_and(ready) {
                    return;
                }
                // 比べる画面にはレイヤーの縮小図がなく、待っても増えない。
                if let Some(d) = doc
                    && d.state.screen != Some("compare")
                    && d.thumbs.images.len() < {
                        let p = d.editor.project();
                        p.layers_in(p.selected_stage()).count()
                    }
                {
                    return;
                }
                if matches!(name, "list" | "switch")
                    && (s.recent.len() != 2 || s.recent.iter().any(|r| r.preview.is_none()))
                {
                    return;
                }
                if name == "gallery" && !s.recent.iter().any(|r| r.preview.is_some()) {
                    return;
                }
                let file = self.path(&format!("{name}.png"));
                if !self.shot {
                    let canvas = doc
                        .filter(|_| name.starts_with("ask") && !name.contains("pair"))
                        .map(|d| d.rect);
                    let scale = c.pixels_per_point();
                    let preview = matches!(name, "ask-reply" | "ask-reply-narrow")
                        .then(|| click_position(c, "返事の絵", doc).expect("返事の絵"));
                    c.request_screenshot(move |image| {
                        if let Some(rect) = canvas {
                            let center = rect.center() * scale;
                            let mut ink = false;
                            let mut paper = false;
                            let radius = (30. * scale).ceil() as usize;
                            for y in (center.y as usize).saturating_sub(radius)
                                ..(center.y as usize + radius).min(image.height())
                            {
                                let pixel = image.pixels()[y * image.width() + center.x as usize];
                                ink |= pixel.r().max(pixel.g()).max(pixel.b()) < 180;
                                paper |= pixel.r().min(pixel.g()).min(pixel.b()) > 240;
                            }
                            assert!(ink && paper, "{name} 線と白地が見えません");
                        }
                        if let Some(center) = preview {
                            let center = center * scale;
                            let radius = (12. * scale).ceil() as usize;
                            let mut line = false;
                            let mut white = false;
                            for y in (center.y as usize).saturating_sub(radius)
                                ..(center.y as usize + radius).min(image.height())
                            {
                                let p = image.pixels()[y * image.width() + center.x as usize];
                                line |= p.b() > p.r() && p.r() < 220;
                                white |= p.r().min(p.g()).min(p.b()) > 240;
                            }
                            assert!(line && white, "{name} 案の縮小図に線と白地が見えません");
                        }
                        let mut encoder = png::Encoder::new(
                            fs::File::create(&file).unwrap(),
                            image.width() as u32,
                            image.height() as u32,
                        );
                        encoder.set_color(png::ColorType::Rgba);
                        let mut writer = encoder.write_header().unwrap();
                        writer
                            .write_image_data(
                                &image
                                    .pixels()
                                    .iter()
                                    .flat_map(|v| v.to_array())
                                    .collect::<Vec<_>>(),
                            )
                            .unwrap();
                        writer.finish().unwrap();
                        fs::write(file.with_extension("ok"), "").unwrap();
                    });
                    self.shot = true;
                    return;
                }
                if !file.with_extension("ok").exists() {
                    return;
                }
                self.shot = false;
            }
            Compare(prev) => {
                let Some(d) = doc else { return };
                if !d.dirty || !d.rect.is_positive() || d.refresh || s.dialog.is_some() {
                    return;
                }
                if self.compare(s, d, prev).is_none() {
                    return;
                }
                if self.phase == "final" {
                    assert!(
                        fs::read(self.root.join("pending-rgba")).unwrap()
                            != fs::read(self.root.join("saved-rgba")).unwrap()
                    );
                }
            }
            Kill => {
                if self.phase == "pending" && !self.root.join("publishing").exists() {
                    return;
                }
                let d = doc.unwrap();
                if self
                    .snapshot(s, d.editor.project(), &self.state(d))
                    .is_none()
                {
                    return;
                }
                fs::write(self.path("kill"), "").unwrap();
                self.done = true;
            }
            Close => {
                if self.phase == "edit" {
                    let d = doc.unwrap();
                    assert!(ink(d, 100));
                    // Tile data is shared. Defer readback and disk I/O until close has been delivered.
                    self.last = Some((d.editor.project().clone(), self.state(d)));
                }
                self.close = true;
            }
        }
        self.steps.pop_front();
        self.start = Instant::now();
    }
}

// 描画待ちが長くても、2回のボタン解放の間の3フレームを計150ms以内に収める。
fn click_time(previous: f64, now: Option<f64>) -> f64 {
    now.unwrap_or(previous + 0.05).min(previous + 0.05)
}

#[test]
fn slow_frames_keep_double_click_interval() {
    let first_release = 1.0;
    let second_release = [1.4, 1.8, 2.2]
        .into_iter()
        .fold(first_release, |prev, now| click_time(prev, Some(now)));
    assert!(second_release > first_release && second_release - first_release < 0.3);
    assert_eq!(click_time(1.0, Some(1.01)), 1.01);
}
