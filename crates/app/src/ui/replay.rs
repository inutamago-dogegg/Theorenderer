//! Real eframe event replay. Only observations, input events and viewport commands.
use super::*;
use std::{collections::VecDeque, time::Instant};
pub(super) fn mark(name: &str, r: &Response) {
    r.ctx
        .data_mut(|d| d.insert_temp(Id::unique(("replay", name)), r.rect));
}
#[derive(Debug, Clone, Copy)]
enum Step {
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
                Click("作品を新しく作る"),
                New,
                Shot("create"),
                Text("Alpha"),
                Click("「Alpha」を作る"),
                Check("Alpha", |d| d.editor.project().name == "Alpha"),
                Shot("new"),
                Stroke(-300),
                Check("brush", |d| ink(d, -300)),
                Shot("brush"),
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
                Click("visible"),
                Check("hide", |d| !d.editor.project().layers()[1].visible),
                Shot("hide"),
                Click("visible"),
                Check("show", |d| d.editor.project().layers()[1].visible),
                Click("down"),
                Check("down", |d| {
                    d.editor.project().layers()[0].id == d.editor.project().workspace.selected
                }),
                Shot("down"),
                Click("rename"),
                Focus,
                Press(Key::A),
                Text("Sky"),
                Press(Key::Enter),
                Check("rename", |d| d.editor.project().layers()[0].name == "Sky"),
                Shot("rename"),
                Press(Key::S),
                Check("checkpoint", |d| {
                    ready(d) && !d.dirty && d.checkpoint.layers()[0].name == "Sky"
                }),
                Shot("checkpoint"),
                Stroke(0),
                Check("extra", |d| ink(d, 0)),
                Shot("extra"),
                Click("作品を新しく作る"),
                New,
                Text("Beta"),
                Click("「Beta」を作る"),
                Check("Beta", |d| d.editor.project().name == "Beta"),
                Stroke(0),
                Check("Beta ink", |d| ink(d, 0)),
                Shot("beta"),
                Click("‹ 作品一覧に戻る"),
                Home,
                Shot("list"),
                Click("Alpha"),
                Check("resume", |d| {
                    d.editor.project().name == "Alpha" && ink(d, 0) && d.dirty
                }),
                Shot("resume"),
                Click("保存した時点に戻す"),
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
                Click("size"),
                Check("brush size", |d| {
                    d.editor.project().workspace.brush.diameter != 12.
                }),
                Shot("settings"),
                Stroke(100),
                Close,
            ]),
            "saved" => steps.extend([
                Click("Alpha"),
                Compare("edit"),
                Shot("opened"),
                Stroke(200),
                Check("published", |d| ready(d) && ink(d, 200)),
                Shot("published"),
                Kill,
            ]),
            "pending" => steps.extend([
                Click("Alpha"),
                Compare("saved"),
                Shot("recovered"),
                Stroke(300),
                Check("pending", |d| ink(d, 300) && d.waiting()),
                Shot("pending"),
                Kill,
            ]),
            "final" => steps.extend([
                Click("Alpha"),
                Compare("saved"),
                Check("rollback", |d| !ink(d, 300) && ink(d, 200)),
                Shot("rollback"),
                Close,
            ]),
            _ => panic!(),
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
                if let Event::Key { modifiers, .. } = e {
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
        assert_eq!(p.name, "Alpha");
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
                s.doc.as_ref().map(|d| &d.error)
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
                if s.dialog != Some(Dialog::New) {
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
            Click(name) => {
                let Some(r) = c.data_mut(|d| d.get_temp::<Rect>(Id::unique(("replay", name))))
                else {
                    return;
                };
                let a = if name == "size" {
                    r.left_center() + vec2(55., 0.)
                } else {
                    r.center()
                };
                self.drag(a, a, PointerButton::Primary);
            }
            Text(t) => self.queue.push_back(vec![Event::Text(t.into())]),
            Press(key) => {
                let modifiers = if matches!(key, Key::S | Key::Z | Key::Y | Key::A) {
                    Modifiers {
                        ctrl: true,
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
                if name == "list"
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
