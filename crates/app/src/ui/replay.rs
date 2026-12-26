//! Real eframe event replay. Only observations, input events and viewport commands.
use super::*;
use std::{collections::VecDeque, time::Instant};
pub(super) fn mark(name: &str, r: &Response) {
    r.ctx
        .data_mut(|d| d.insert_temp(Id::unique(("replay", name)), r.rect));
}
pub(super) fn click_position(c: &Context, name: &str, doc: Option<&Doc>) -> Option<Pos2> {
    let target = if name == "diameter" {
        if doc?.editor.project().workspace.brush.erase {
            "消しゴムの太さ"
        } else {
            "ブラシの太さ"
        }
    } else {
        name
    };
    let r = c.data_mut(|d| d.get_temp::<Rect>(Id::unique(("replay", target))))?;
    Some(match name {
        "tools-tab" => r.right_center() - vec2(10., 0.),
        "diameter" => r.right_center() - vec2(18., 0.),
        "ブラシの太さ" => r.left_center() + vec2(55., 0.),
        _ => r.center(),
    })
}
#[derive(Debug, Clone, Copy)]
enum Step {
    Double,
    Reorder,
    Fade,
    Named(&'static str),
    Color(&'static str),
    Diameter(&'static str),
    Line((i32, i32), (i32, i32)),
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
    root: PathBuf,
    phase: String,
    steps: VecDeque<Step>,
    queue: VecDeque<Vec<Event>>,
    start: Instant,
    last: Option<(Project, serde_json::Value)>,
    shot: bool,
    close: bool,
    initial: f32,
    width: f32,
    done: bool,
}
// Every mark in the landscape goes through the same controls and pointer events.
fn landscape(steps: &mut Vec<Step>) {
    fn brush(s: &mut Vec<Step>, rgb: &'static str, size: &'static str) {
        s.extend([
            Click("hex"),
            Press(Key::A),
            Text(rgb),
            Press(Key::Enter),
            Color(rgb),
            Click("diameter"),
            Press(Key::A),
            Text(size),
            Press(Key::Enter),
            Diameter(size),
        ]);
    }
    fn name(s: &mut Vec<Step>, text: &'static str) {
        s.extend([
            Double,
            Focus,
            Press(Key::A),
            Text(text),
            Press(Key::Enter),
            Named(text),
        ]);
    }
    fn path(s: &mut Vec<Step>, pts: &[(i32, i32)]) {
        for pair in pts.windows(2) {
            s.push(Line(pair[0], pair[1]));
        }
    }
    brush(steps, "536493", "500");
    steps.push(Line((-950, -335), (950, -335)));
    brush(steps, "A683A2", "420");
    steps.push(Line((-950, -120), (950, -160)));
    brush(steps, "F49676", "420");
    steps.push(Line((-950, -40), (950, -20)));
    brush(steps, "FFCE8A", "290");
    steps.push(Line((-950, 55), (950, 40)));
    brush(steps, "FFF2BC", "250");
    steps.push(Line((320, -174), (320, -174)));
    brush(steps, "FFE0AA", "14");
    steps.extend([
        Line((-740, -250), (-330, -250)),
        Line((-610, -275), (-445, -275)),
        Line((590, -335), (770, -335)),
        Line((460, -200), (710, -200)),
    ]);
    steps.push(Click("row1"));
    steps.push(Check("front", |d| d.selected_index() == 1));
    name(steps, "山");
    steps.extend([
        Press(Key::E),
        Click("diameter"),
        Press(Key::A),
        Text("180"),
        Press(Key::Enter),
        Diameter("180"),
        Line((-390, -250), (390, -250)),
        Press(Key::B),
    ]);
    brush(steps, "786483", "320");
    path(
        steps,
        &[
            (-940, 85),
            (-560, -45),
            (-120, 125),
            (75, 65),
            (380, 190),
            (760, -22),
            (940, 60),
        ],
    );
    brush(steps, "364663", "380");
    path(
        steps,
        &[
            (-950, -20),
            (-725, 10),
            (-380, 155),
            (-120, 230),
            (260, 285),
            (700, 145),
            (950, 18),
        ],
    );
    brush(steps, "19384B", "200");
    path(
        steps,
        &[(-945, 35), (-640, 136), (-185, 232), (600, 210), (945, 68)],
    );
    steps.extend([
        Click("add"),
        Check("water", |d| d.editor.project().layers().len() == 3),
    ]);
    name(steps, "湖");
    brush(steps, "387487", "500");
    steps.push(Line((-950, 338), (950, 338)));
    brush(steps, "22546A", "280");
    steps.push(Line((-950, 476), (950, 465)));
    brush(steps, "123546", "160");
    steps.push(Line((-950, 526), (950, 535)));
    brush(steps, "65A4A6", "12");
    for (x, y, length) in [
        (-810, 155, 440),
        (-585, 180, 128),
        (-180, 203, 280),
        (510, 152, 335),
        (645, 280, 190),
        (-380, 385, 290),
        (-250, 410, 165),
        (425, 418, 240),
        (-700, 250, 475),
        (566, 300, 55),
    ] {
        steps.push(Line((x, y), (x + length, y)));
    }
    steps.extend([
        Click("add"),
        Check("light", |d| d.editor.project().layers().len() == 4),
    ]);
    name(steps, "光");
    brush(steps, "FFBA74", "23");
    for (x, y, w) in [
        (198, 107, 242),
        (168, 145, 286),
        (246, 181, 124),
        (201, 222, 230),
        (284, 265, 106),
        (213, 305, 160),
        (292, 362, 61),
        (262, 413, 97),
    ] {
        steps.push(Line((x, y), (x + w, y)));
    }
    brush(steps, "FFF2BB", "10");
    for (x, y, w) in [
        (225, 108, 170),
        (298, 132, 110),
        (217, 171, 160),
        (253, 212, 108),
        (274, 253, 60),
        (311, 287, 51),
        (277, 342, 44),
    ] {
        steps.push(Line((x, y), (x + w, y)));
    }
    brush(steps, "102F3C", "120");
    path(steps, &[(-940, 287), (-705, 350), (-534, 433), (-210, 522)]);
    brush(steps, "102F3C", "20");
    for (x, y, h) in [
        (-860, 340, 520),
        (-740, 366, 400),
        (-620, 405, 290),
        (-508, 449, 190),
    ] {
        steps.push(Line((x, y), (x, y - h)));
        for i in 1..=7 {
            let yy = y - h + i * h / 10;
            let radius = i * h / 40;
            path(
                steps,
                &[
                    (x - radius, yy + h / 10),
                    (x, yy),
                    (x + radius, yy + h / 10),
                ],
            );
        }
    }
    brush(steps, "182F46", "9");
    for (x, y, w) in [(-380, -316, 43), (-283, -350, 29), (-180, -295, 36)] {
        path(steps, &[(x - w, y - 12), (x, y), (x + w, y - 14)]);
    }
    brush(steps, "FFCF87", "12");
    steps.push(Pick);
    steps.push(Check("pick", |d| {
        d.editor.project().workspace.brush.color == [255, 242, 188]
    }));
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
            "edit" => steps.extend([
                Shot("home"),
                Scale(150),
                Shot("home-150"),
                Scale(100),
                Click("新しい作品"),
                New,
                Shot("create"),
                Press(Key::Enter),
                Check("作品1", |d| d.editor.project().name == "作品1"),
                Shot("new"),
                Stroke(-300),
                Check("brush", |d| ink(d, -300)),
                Shot("brush"),
                Click("project-title"),
                Click("project-title"),
                Text("夕映えの湖"),
                Press(Key::Enter),
                Check("夕映えの湖", |d| {
                    d.editor.project().name == "夕映えの湖"
                }),
                Press(Key::CloseBracket),
                Check("larger", |d| {
                    d.editor.project().workspace.brush.diameter == 14.
                }),
                Press(Key::OpenBracket),
                Check("smaller", |d| {
                    d.editor.project().workspace.brush.diameter == 12.
                }),
                Press(Key::E),
                Check("erase tool", |d| d.editor.project().workspace.brush.erase),
                Stroke(-300),
                Check("erase", |d| !ink(d, -300)),
                Shot("erase"),
                Press(Key::Z),
                Check("undo", |d| ink(d, -300)),
                Shot("undo"),
                Press(Key::Y),
                Check("redo", |d| !ink(d, -300)),
                Shot("redo"),
                Press(Key::B),
                Check("brush tool", |d| !d.editor.project().workspace.brush.erase),
                Stroke(-200),
                Check("base", |d| ink(d, -200)),
                Click("add"),
                Check("add", |d| {
                    d.editor.project().layers().len() == 2
                        && d.editor.project().workspace.selected
                            == d.editor.project().layers()[1].id
                }),
                Stroke(-100),
                Check("layer", |d| ink(d, -100)),
                Shot("layer"),
                Click("eye1"),
                Check("underlay hidden", |d| {
                    !d.editor.project().layers()[0].visible && d.selected_index() == 1
                }),
                Stroke(-145),
                Check("line on selected", |d| {
                    d.selected_index() == 1 && ink(d, -145)
                }),
                Press(Key::K),
                Text("Undo"),
                Press(Key::Enter),
                Check("alias undo", |d| !ink(d, -145) && ink(d, -100)),
                Click("eye1"),
                Check("underlay shown", |d| d.editor.project().layers()[0].visible),
                Click("tools-tab"),
                Check("closed tools", |d| {
                    d.dock.find_tab(&doc::Tab::Tools).is_none()
                }),
                Press(Key::K),
                Text("道具を表示"),
                Press(Key::Enter),
                Check("tools restored", |d| {
                    doc::Tab::PANES.iter().all(|t| d.dock.find_tab(t).is_some())
                }),
                Click("visible"),
                Check("hide", |d| !d.editor.project().layers()[1].visible),
                Shot("hide"),
                Click("visible"),
                Check("show", |d| d.editor.project().layers()[1].visible),
                Reorder,
                Check("down", |d| {
                    d.editor.project().layers()[0].id == d.editor.project().workspace.selected
                }),
                Shot("down"),
                Double,
                Focus,
                Press(Key::A),
                Text("空"),
                Press(Key::Enter),
                Check("rename", |d| d.editor.project().layers()[0].name == "空"),
                Shot("rename"),
                Fade,
                Check("fade", |d| d.editor.project().layers()[0].opacity < 140),
                Press(Key::Z),
                Check("single undo", |d| {
                    d.editor.project().layers()[0].opacity == 255
                        && d.editor.project().layers()[0].name == "空"
                }),
                Press(Key::S),
                Check("checkpoint", |d| {
                    ready(d) && !d.dirty && d.checkpoint.layers()[0].name == "空"
                }),
                Shot("checkpoint"),
                Stroke(0),
                Check("extra", |d| ink(d, 0)),
                Shot("extra"),
                Click("新しい作品"),
                New,
                Text("朝のスケッチ"),
                Click("「朝のスケッチ」を作成"),
                Check("朝のスケッチ", |d| {
                    d.editor.project().name == "朝のスケッチ"
                }),
                Stroke(0),
                Check("朝のスケッチ ink", |d| ink(d, 0)),
                Click("hex"),
                Press(Key::A),
                Text("93C5CC"),
                Press(Key::Enter),
                Color("93C5CC"),
                Click("diameter"),
                Press(Key::A),
                Text("500"),
                Press(Key::Enter),
                Diameter("500"),
                Line((-950, -320), (950, -320)),
                Line((-950, 145), (950, 145)),
                Click("hex"),
                Press(Key::A),
                Text("FFDE96"),
                Press(Key::Enter),
                Color("FFDE96"),
                Click("diameter"),
                Press(Key::A),
                Text("285"),
                Press(Key::Enter),
                Diameter("285"),
                Line((-430, -180), (-430, -180)),
                Click("hex"),
                Press(Key::A),
                Text("457085"),
                Press(Key::Enter),
                Color("457085"),
                Click("diameter"),
                Press(Key::A),
                Text("420"),
                Press(Key::Enter),
                Diameter("420"),
                Line((-940, 230), (-170, 365)),
                Line((-170, 365), (570, -80)),
                Line((570, -80), (940, 165)),
                Line((-940, 415), (940, 415)),
                Click("hex"),
                Press(Key::A),
                Text("214758"),
                Press(Key::Enter),
                Color("214758"),
                Line((-940, 100), (-250, 450)),
                Line((-250, 450), (940, 300)),
                Shot("beta"),
                Click("‹ 作品一覧"),
                Home,
                Shot("switch"),
                Click("夕映えの湖"),
                Check("resume", |d| {
                    d.editor.project().name == "夕映えの湖" && ink(d, 0) && d.dirty
                }),
                Shot("resume"),
                Click("restore"),
                Check("restore", |d| !ink(d, 0) && ink(d, -100)),
                Shot("restore"),
                Press(Key::Z),
                Check("undo restore", |d| ink(d, 0)),
                Shot("undo-restore"),
                Scale(150),
                Shot("work-150"),
                Scale(100),
                Shot("work-100"),
                Resize,
                Zoom,
                Pan,
                Click("ブラシの太さ"),
                Check("brush size", |d| {
                    d.editor.project().workspace.brush.diameter != 12.
                }),
                Shot("settings"),
                Stroke(100),
                Close,
            ]),
            "saved" => steps.extend([
                Click("夕映えの湖"),
                Compare("edit"),
                Shot("opened"),
                Stroke(200),
                Check("published", |d| ready(d) && ink(d, 200)),
                Shot("published"),
                Kill,
            ]),
            "pending" => steps.extend([
                Click("夕映えの湖"),
                Compare("saved"),
                Shot("recovered"),
                Stroke(300),
                Check("pending", |d| ink(d, 300) && d.waiting()),
                Shot("pending"),
                Kill,
            ]),
            "final" => steps.extend([
                Click("夕映えの湖"),
                Compare("saved"),
                Check("rollback", |d| !ink(d, 300) && ink(d, 200)),
                Shot("rollback"),
                Click("‹ 作品一覧"),
                Home,
                Shot("list"),
                Click("夕映えの湖"),
                Check("list open", |d| d.editor.project().name == "夕映えの湖"),
                Close,
            ]),
            "window" => steps.extend([Shot("home"), Close]),
            _ => panic!(),
        }
        if phase == "edit" {
            let tail = steps.split_off(
                steps
                    .iter()
                    .rposition(|s| matches!(s, Step::Scale(150)))
                    .unwrap(),
            );
            landscape(&mut steps);
            steps.extend(tail);
        }
        Some(Self {
            root,
            phase,
            steps: steps.into(),
            queue: Default::default(),
            start: Instant::now(),
            last: None,
            shot: false,
            close: false,
            initial: 0.,
            width: 0.,
            done: false,
        })
    }
    pub(super) fn input(&mut self, i: &mut RawInput) {
        i.events = self.queue.pop_front().unwrap_or_default();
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
    fn snapshot(&self, s: &Studio, p: &Project, state: serde_json::Value) {
        fs::write(
            self.path("rgba"),
            s.gpu
                .as_ref()
                .unwrap()
                .renderer
                .frame(p, p.workspace.time)
                .unwrap(),
        )
        .unwrap();
        fs::write(self.path("state.json"), state.to_string()).unwrap();
    }
    fn compare(&self, s: &Studio, d: &Doc, prev: &str) {
        let p = d.editor.project();
        assert_eq!(p.name, "夕映えの湖");
        let frame = s
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(p, p.workspace.time)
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
    }
    pub(super) fn tick(&mut self, s: &Studio, c: &Context) {
        c.request_repaint_after(Duration::from_millis(15));
        if s.quit && self.steps.is_empty() {
            fs::write(self.path("close"), "").unwrap();
        }
        if self.done {
            return;
        }
        if let Some((p, state)) = self.last.take() {
            self.snapshot(s, &p, state);
        }
        let Some(&step) = self.steps.front() else {
            return;
        };
        if self.start.elapsed() > Duration::from_secs(6) {
            panic!(
                "timeout {step:?} {} {:?}",
                s.error,
                s.doc
                    .as_ref()
                    .map(|d| (&d.error, d.renaming, &d.editor.project().workspace.brush))
            );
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
            Home => {
                if doc.is_some() || s.dialog.is_some() {
                    return;
                }
                let info = s.gpu.as_ref().unwrap().state.adapter.get_info();
                fs::write(self.path("gpu"), &info.name).unwrap();
                assert!(matches!(
                    info.device_type,
                    wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
                ));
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
            Double => {
                if self.start.elapsed() < Duration::from_millis(350) {
                    return;
                }
                let Some(r) = c.data_mut(|d| d.get_temp::<Rect>(Id::unique(("replay", "row"))))
                else {
                    return;
                };
                for _ in 0..2 {
                    self.drag(r.center(), r.center(), PointerButton::Primary);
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
                    (l + vec2(132., 0.), l + vec2(52., 0.))
                };
                self.drag(a, b, PointerButton::Primary);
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
                self.drag(a, a, PointerButton::Primary);
            }
            Text(t) => {
                if matches!(t, "Undo" | "道具を表示")
                    && (s.dialog != Some(Dialog::Commands) || s.focus)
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
                if d.editor.project().workspace.zoom <= self.initial {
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
                if name.starts_with("work-") && !doc.is_some_and(ready) {
                    return;
                }
                if let Some(d) = doc
                    && d.thumbs.images.len() != d.editor.project().layers().len()
                {
                    return;
                }
                if matches!(name, "list" | "switch")
                    && (s.recent.len() != 2 || s.recent.iter().any(|r| r.preview.is_none()))
                {
                    return;
                }
                let file = self.path(&format!("{name}.png"));
                if !self.shot {
                    c.request_screenshot(move |image| {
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
                self.compare(s, d, prev);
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
                self.snapshot(s, d.editor.project(), self.state(d));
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
