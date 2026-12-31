use super::widgets::Choices as _;
use super::*;
use theo_core::{
    Content, Id as Item, Kind, Op, Value,
    sparks::{self as particles, Preset},
};

pub(super) const NAMES: [&str; 5] = ["火の粉", "水しぶき", "舞う塵", "雨", "雪"];
const PRESETS: [Preset; 5] = [
    Preset::Sparks,
    Preset::Splash,
    Preset::Dust,
    Preset::Rain,
    Preset::Snow,
];
/// 置いたコマで、もう全体に散って見えるだけ前から出し始める。
const LEAD: [f64; 5] = [0.35, 0.28, 1.8, 1., 14.];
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

fn hover(ui: &Ui, hit: &Response, index: usize) {
    if hit.hovered() && !hit.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(hover_id(), index));
    }
}
pub(super) fn sample(ui: &Ui, hit: &Response, index: usize) {
    hover(ui, hit, index);
    let r = Rect::from_center_size(
        hit.rect.right_center() - vec2(22., 0.),
        vec2(38., hit.rect.height() - 2.),
    );
    animate(ui, r, index);
}
/// 小さな枠の中で、粒を実際に動かして見せる。
fn animate(ui: &Ui, r: Rect, index: usize) {
    if !ui.is_rect_visible(r) {
        return;
    }
    ui.ctx().request_repaint_after(Duration::from_millis(50));
    let pen = ui.painter_at(r);
    pen.rect_filled(r, 2., DARK);
    let t = ui.input(|i| i.time) as f32;
    let color = [
        Color32::from_rgb(255, 170, 62),
        Color32::from_rgb(136, 210, 255),
        WHITE,
        Color32::from_rgb(190, 215, 255),
        WHITE,
    ][index];
    for i in 0..16 {
        let n = i as f32;
        let a = (n * 3.47).sin();
        if index > 2 {
            let speed = if index == 3 { 2.2 } else { 0.3 };
            let age = (t * speed + n * 0.37).fract();
            let sway = if index == 3 { -3. * age } else { (t + n).sin() };
            let p = r.center_top() + vec2(a * r.width() * 0.5 + sway, age * r.height());
            if index == 3 {
                pen.line_segment([p, p + vec2(-0.6, 5.)], Stroke::new(1., color));
            } else {
                pen.circle_filled(p, 1.2 + 0.4 * a, color);
            }
            continue;
        }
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
    /// 「追加」に並べる、動く見本。
    pub(super) fn spark_tiles(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            for index in [3, 4, 2, 0, 1] {
                let name = NAMES[index];
                let (rect, hit) = ui.allocate_exact_size(vec2(52., 63.), Sense::click());
                hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                #[cfg(feature = "replay")]
                super::replay::mark(name, &hit);
                if hit.hovered() || hit.has_focus() {
                    ui.painter().rect_filled(rect, 3, PANEL);
                }
                let picture =
                    Rect::from_center_size(rect.center_top() + vec2(0., 22.5), vec2(46., 39.));
                hover(ui, &hit, index);
                animate(ui, picture, index);
                ui.painter().text(
                    rect.center_bottom() - vec2(0., 2.),
                    Align2::CENTER_BOTTOM,
                    name,
                    FontId::proportional(12.),
                    DARK,
                );
                if hit.clicked() {
                    self.add_spark(index);
                    ui.close();
                }
            }
        });
    }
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
            Value::Number(p.workspace.time - LEAD[index]),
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
            self.state.drawing.drag = None;
            self.draw_tool("選択");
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
        widgets::setting(ui, "消え方", |ui, _| {
            for (v, name) in [(false, "薄くなる"), (true, "縮む")] {
                if ui.choice(shrink == v, name).clicked() && shrink != v {
                    self.apply_ops(vec![Op::Set(id.at("spark_shrink"), Value::Bool(v))]);
                }
            }
        });
        widgets::setting(ui, "粒の発生位置", |ui, _| {
            for (v, name) in [(1, "一点"), (2, "線上"), (3, "範囲内")] {
                if ui.choice(shape == v, name).clicked() {
                    self.state.sparks.shape = Some((id, v));
                    self.draw_tool("選択");
                }
            }
        });
        fields(self, ui, &["spark_angle", "spark_spread"]);
        ui.collapsing("粒の詳細", |ui| {
            fields(self, ui, &["spark_drag", "spark_burst", "spark_variation"]);
            let mut next = (line, stamp);
            widgets::setting(ui, "粒の形", |ui, _| {
                ui.choose(&mut next, (false, None), "丸");
                ui.choose(&mut next, (true, None), "筋");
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
                            ui.choose(&mut next, (false, Some(l.uid())), &l.name);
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
    ) -> bool {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        if !l.visible || l.fixed || self.state.playing {
            return false;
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
            return false;
        };
        let Some(Value::Points(points)) = layer.values.get("spark_origin").cloned() else {
            return false;
        };
        if points.is_empty() {
            return false;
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
            let shape = self.state.sparks.shape.filter(|s| s.0 == id);
            let tool = if tip.distance(pos) < 10. {
                Handle::Velocity
            } else if ends.iter().any(|q| q.distance(pos) < 10.) {
                Handle::Spread
            } else if let Some((_, shape)) = shape {
                Handle::Draw(shape)
            } else if c.distance(pos) < 10. {
                Handle::Move(points)
            } else {
                return false;
            };
            self.state.sparks.drag = Some(Drag {
                id,
                start: pos,
                tool,
            });
        }
        let Some(drag) = self.state.sparks.drag.as_ref() else {
            return false;
        };
        if drag.id != id
            || pen
                .ctx()
                .input(|i| !i.focused || i.key_pressed(Key::Escape))
        {
            self.state.sparks.drag = None;
            self.cancel_preview();
            return true;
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
                            return true;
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
            if let Some(Drag {
                tool: Handle::Draw(_),
                ..
            }) = self.state.sparks.drag.take()
            {
                self.state.sparks.shape = None;
            }
            self.commit_preview();
        }
        true
    }
}
