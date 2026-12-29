use super::*;
use theo_core::{
    Content, Id as Item, Kind, Op, Value,
    sparks::{self as particles, Preset},
};

pub(super) const NAMES: [&str; 3] = ["火の粉", "水しぶき", "舞う塵"];
const PRESETS: [Preset; 3] = [Preset::Sparks, Preset::Splash, Preset::Dust];
type Point = [f64; 2];

#[derive(Default)]
pub(super) struct State {
    hover: Option<usize>,
    pub(super) draft: bool,
    shape: Option<(Item, usize)>,
    pub(super) drag: Option<Drag>,
}
pub(super) struct Drag {
    id: Item,
    start: Pos2,
    tool: Handle,
}
enum Handle {
    Velocity,
    Spread,
    Move(Vec<Point>),
    Draw(usize),
}

fn hover_id() -> Id {
    Id::unique("spark-hover")
}

pub(super) fn sample(ui: &Ui, hit: &Response, index: usize) {
    if hit.hovered() && !hit.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(hover_id(), index));
    }
    if !ui.is_rect_visible(hit.rect) {
        return;
    }
    ui.ctx().request_repaint_after(Duration::from_millis(50));
    let r = Rect::from_center_size(
        hit.rect.right_center() - vec2(22., 0.),
        vec2(38., hit.rect.height() - 2.),
    );
    let pen = ui.painter_at(r);
    pen.rect_filled(r, 2., DARK);
    let t = ui.input(|i| i.time) as f32;
    let color = [
        Color32::from_rgb(255, 170, 62),
        Color32::from_rgb(136, 210, 255),
        WHITE,
    ][index];
    for i in 0..16 {
        let n = i as f32;
        let a = (n * 3.47).sin();
        let age = match index {
            0 => (t * 1.4 + n * 0.19).fract(),
            1 => (t * 0.95 + n * 0.006).fract(),
            _ => (t * 0.32 + n * 0.31).fract(),
        };
        let x = if index == 2 {
            a * 13. + age * 4.
        } else {
            a * age * 16.
        };
        let y = if index == 1 {
            4. * age * (1. - age)
        } else {
            age
        };
        let p = r.center_bottom()
            + vec2(
                x,
                -2. - y * (r.height() - 4.) * (0.68 + 0.32 * (n * 1.3).cos()),
            );
        if index == 0 {
            pen.line_segment([p, p + vec2(-a, 2.)], Stroke::new(1.2, color));
        } else {
            pen.circle_filled(p, if index == 1 { 1.3 } else { 0.85 }, color);
        }
    }
}
impl Doc {
    pub(super) fn spark_menu(&mut self, ui: &mut Ui) {
        for (index, name) in NAMES.iter().enumerate() {
            let hit = ui.add(
                Button::new(*name)
                    .right_text("")
                    .min_size(vec2(ui.available_width(), 26.)),
            );
            sample(ui, &hit, index);
            if hit.clicked() {
                self.add_spark(index);
                ui.close();
            }
        }
    }
    fn spark_op(&self, index: usize) -> Op {
        let p = self.editor.project();
        let i = self.selected_index();
        let (w, h) = p.size();
        let mut l = particles::layer(
            p,
            p.layers()[i].stage,
            [w as f64 / 2., h as f64 / 2.],
            PRESETS[index],
        );
        l.values.insert(
            "spark_start".into(),
            Value::Number(p.workspace.time - [0.35, 0.28, 1.8][index]),
        );
        Op::Layer(Box::new(l), i + 1)
    }
    pub(super) fn add_spark(&mut self, index: usize) {
        self.cancel_preview();
        self.state.sparks.hover = None;
        let n = self.editor.project().layers().len();
        self.apply_ops(vec![self.spark_op(index)]);
        self.refresh = true;
        if self.editor.project().layers().len() > n {
            self.state.selection.clear();
            self.state.screen = None;
            self.state.tool = None;
            self.state.drawing.drag = None;
            self.state.drawing.mode = "";
            self.hand = false;
            self.color_open = false;
            self.reveal = true;
        }
    }
    pub(super) fn spark_selected(&self) -> bool {
        self.screen_id() == "canvas"
            && particles::enabled(&self.editor.project().layers()[self.selected_index()])
    }
    pub(super) fn spark_refresh(&mut self, ctx: &Context) {
        let hover = ctx.data_mut(|d| d.remove_temp::<usize>(hover_id()));
        let draft = (self.state.playing || self.previewing())
            && self.displayed().layers().iter().any(particles::enabled);
        if hover != self.state.sparks.hover || draft != self.state.sparks.draft {
            // メニューを閉じた直後も試し表示の解除まで描く。
            if hover.is_some() {
                ctx.request_repaint();
            }
            self.state.sparks.hover = hover;
            self.state.sparks.draft = draft;
            self.refresh = true;
        }
        if self.state.sparks.drag.is_some()
            && (!self.spark_selected() || self.state.playing || self.hand)
        {
            self.state.sparks.drag = None;
            self.cancel_preview();
        }
    }
    pub(super) fn spark_trial(&self) -> Option<Project> {
        let index = self.state.sparks.hover?;
        let mut e = Editor::new(self.editor.project().clone());
        e.manual(vec![self.spark_op(index)]).ok()?;
        Some(e.project().clone())
    }
    pub(super) fn spark_settings(&mut self, ui: &mut Ui) {
        let l = &self.editor.project().layers()[self.selected_index()];
        let id = l.uid();
        let Value::Points(points) = &l.values["spark_origin"] else {
            return;
        };
        let shape = self
            .state
            .sparks
            .shape
            .filter(|s| s.0 == id)
            .map_or(points.len().min(3), |s| s.1);
        let shrink = l.values.get("spark_shrink") == Some(&Value::Bool(true));
        let line = l.values.get("spark_line") == Some(&Value::Bool(true));
        let stamp = l.values.get("spark_stamp").and_then(Value::id);
        let rows = self.rows_for(vec![id]);
        let fields = |d: &mut Doc, ui: &mut Ui, names: &[&str]| {
            for name in names {
                if let Some(row) = rows.iter().find(|r| r.field.name == *name) {
                    d.show_row(ui, row, &REG);
                }
            }
        };
        fields(
            self,
            ui,
            &[
                "spark_rate",
                "spark_speed",
                "spark_life",
                "spark_size",
                "spark_color",
                "spark_gravity",
            ],
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("消え方");
            for (v, name) in [(false, "薄くなる"), (true, "縮む")] {
                if ui.selectable_label(shrink == v, name).clicked() && shrink != v {
                    self.apply_ops(vec![Op::Set(id.at("spark_shrink"), Value::Bool(v))]);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("出る所");
            for (v, name) in [(1, "点"), (2, "線"), (3, "囲み")] {
                if ui.selectable_label(shape == v, name).clicked() {
                    self.state.sparks.shape = Some((id, v));
                }
            }
        });
        fields(self, ui, &["spark_angle", "spark_spread"]);
        ui.collapsing("粒の詳細", |ui| {
            fields(self, ui, &["spark_drag", "spark_burst", "spark_variation"]);
            let mut next = (line, stamp);
            ui.horizontal_wrapped(|ui| {
                ui.label("粒の形");
                ui.selectable_value(&mut next, (false, None), "丸");
                ui.selectable_value(&mut next, (true, None), "筋");
                let layers = self.editor.project().layers();
                let name = layers
                    .iter()
                    .find(|l| Some(l.uid()) == stamp)
                    .map_or("絵や形", |l| l.name.as_str());
                ComboBox::from_id_salt("spark_stamp")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for l in layers.iter().filter(|l| {
                            !particles::enabled(l)
                                && matches!(
                                    l.content,
                                    Content::Raster | Content::Vector(_) | Content::Shape
                                )
                        }) {
                            ui.selectable_value(&mut next, (false, Some(l.uid())), &l.name);
                        }
                    });
            });
            if next != (line, stamp) {
                self.apply_ops(vec![
                    Op::Set(id.at("spark_line"), Value::Bool(next.0)),
                    Op::Set(id.at("spark_stamp"), Value::Ref(next.1)),
                ]);
            }
        });
    }

    pub(super) fn spark_canvas(
        &mut self,
        pen: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
    ) {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        if !l.visible || l.fixed || self.state.playing {
            return;
        }
        let id = l.uid();
        let zoom = image.width() / p.size().0 as f32;
        let screen = |a: Point| image.min + vec2(a[0] as f32, a[1] as f32) * zoom;
        let local = |q: Pos2| {
            let v = (q - image.min) / zoom;
            [v.x as f64, v.y as f64]
        };
        let rows = self.rows_for(vec![id]);
        let number = |key: &str| {
            rows.iter()
                .find(|r| r.field.name == key)
                .and_then(|r| r.value.number().ok())
                .unwrap_or_default() as f32
        };
        let Ok(layer) = self.displayed().layer(id) else {
            return;
        };
        let Some(Value::Points(points)) = layer.values.get("spark_origin").cloned() else {
            return;
        };
        if points.is_empty() {
            return;
        }
        let center = |pts: &[Point]| {
            image.min
                + pts
                    .iter()
                    .fold(Vec2::ZERO, |v, &pt| v + (screen(pt) - image.min))
                    / pts.len() as f32
        };
        let c = center(&points);
        let angle = number("spark_angle").to_radians();
        let half = number("spark_spread").to_radians() / 2.;
        let len = 20. + 32. * (1. + number("spark_speed") / 80.).ln();
        let tip = c + Vec2::angled(angle) * len;
        let rim = |a: f32| c + Vec2::angled(a) * (len + 18.);
        let ends = [rim(angle - half), rim(angle + half)];
        let stroke = Stroke::new(1.5, RED);
        for pair in points.windows(2) {
            pen.line_segment([screen(pair[0]), screen(pair[1])], stroke);
        }
        if points.len() > 2 {
            pen.line_segment(
                [screen(points[0]), screen(points[points.len() - 1])],
                stroke,
            );
        }
        let mut prev = c;
        for i in 0..=40 {
            let next = rim(angle - half + 2. * half * i as f32 / 40.);
            pen.line_segment([prev, next], Stroke::new(1., RED));
            prev = next;
        }
        pen.line_segment([prev, c], stroke);
        pen.arrow(c, tip - c, Stroke::new(2., RED));
        for q in [c, tip, ends[0], ends[1]] {
            pen.circle(q, 4., WHITE, stroke);
        }
        if pressed {
            let shape = self
                .state
                .sparks
                .shape
                .filter(|s| s.0 == id)
                .map_or(points.len().min(3), |s| s.1);
            let tool = if tip.distance(pos) < 10. {
                Handle::Velocity
            } else if ends.iter().any(|q| q.distance(pos) < 10.) {
                Handle::Spread
            } else if c.distance(pos) < 10. && shape == points.len().min(3) {
                Handle::Move(points)
            } else {
                Handle::Draw(shape)
            };
            self.state.sparks.drag = Some(Drag {
                id,
                start: pos,
                tool,
            });
        }
        let Some(drag) = self.state.sparks.drag.as_ref() else {
            return;
        };
        if drag.id != id
            || pen
                .ctx()
                .input(|i| !i.focused || i.key_pressed(Key::Escape))
        {
            self.state.sparks.drag = None;
            self.cancel_preview();
            return;
        }
        let mut ops = vec![];
        let v = pos - c;
        let set = |key: &str, x: f32| Op::Set(id.at(key), Value::Number(x as f64));
        match &drag.tool {
            Handle::Velocity => {
                if v.length() > 1. {
                    ops.push(set("spark_angle", v.angle().to_degrees()));
                }
                ops.push(set(
                    "spark_speed",
                    (80. * (((v.length() - 20.) / 32.).exp() - 1.)).clamp(0., 4096.),
                ));
            }
            Handle::Spread => {
                let a = v.angle() - angle;
                ops.push(set(
                    "spark_spread",
                    (2. * a.sin().atan2(a.cos()).abs().to_degrees()).min(360.),
                ));
            }
            tool => {
                let a = local(drag.start);
                let b = local(pos);
                let pts = match tool {
                    Handle::Move(old) => old
                        .iter()
                        .map(|q| [q[0] + b[0] - a[0], q[1] + b[1] - a[1]])
                        .collect(),
                    Handle::Draw(3) if (a[0] - b[0]).abs() > 0.01 && (a[1] - b[1]).abs() > 0.01 => {
                        vec![a, [b[0], a[1]], b, [a[0], b[1]]]
                    }
                    Handle::Draw(2) if a != b => vec![a, b],
                    _ => vec![b],
                };
                let mut surface = None;
                let p = self.editor.project();
                if !down && p.items(Kind::Object).next().is_some() {
                    let uv = (center(&pts) - image.min) / image.size();
                    let mut cache = theo_core::Cache::default();
                    match theo_core::evaluate(
                        p,
                        p.selected_stage(),
                        p.workspace.time.into(),
                        &mut cache,
                    )
                    .and_then(|f| render::spark_scene(p, f))
                    {
                        Ok(scene) => surface = scene.pick(uv.x, uv.y),
                        Err(e) => {
                            self.error = e.into();
                            self.cancel_preview();
                            self.state.sparks.drag = None;
                            return;
                        }
                    }
                }
                ops.push(Op::Set(id.at("spark_origin"), Value::Points(pts)));
                ops.push(Op::Set(id.at("spark_surface"), Value::Ref(surface)));
            }
        }
        if let Some(ops) = motion::transform(self, ops) {
            self.preview_ops(ops);
        }
        if !down {
            self.state.sparks.drag = None;
            self.commit_preview();
        }
    }
}
