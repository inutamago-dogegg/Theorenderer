use super::*;
use render::scene::surface::lines::{self, Pen, Pose};
use theo_core::{Id as Obj, Item};

#[derive(Default)]
pub(in crate::ui) struct Surface {
    pub object: Option<Obj>,
    pub enabled: bool,
    pub lift: f32,
    pose: Option<(u64, u64, Obj, Pose)>,
    path: Vec<[f32; 2]>,
    preview: Vec<Vec<[f32; 2]>>,
    weights: Vec<f32>,
    selected: Option<usize>,
    drag: Option<(lines::Control, [f32; 2])>,
    whole: bool,
}

fn row(p: &Project, id: Obj) -> Option<&Item> {
    p.items(Kind::Paint)
        .find(|i| i.link("object") == Some(id) && i.values.contains_key("faceLines"))
}
pub(in crate::ui) fn backing(p: &Project, l: &Layer) -> bool {
    p.items(Kind::Paint).any(|i| {
        i.link("layer") == Some(l.uid())
            && i.values.contains_key("faceLines")
            && i.link("object").is_some_and(|id| p.item(id).is_ok())
    })
}
fn weight(b: &theo_core::Brush, pressure: Option<f32>) -> f32 {
    let pressure = if b.media.ignore_pressure {
        None
    } else {
        pressure.map(|p| p.clamp(0., 1.).powf(2f32.powf(b.media.curve)))
    };
    pressure.unwrap_or(1.)
}
fn pen(b: &theo_core::Brush, lift: f32) -> Pen {
    let [r, g, blue] = b.color;
    Pen {
        width: b.diameter.clamp(1., 500.),
        color: [r, g, blue, b.opacity],
        lift,
    }
}
impl Doc {
    pub(in crate::ui) fn face_target(&mut self, id: Option<Obj>) {
        let state = &mut self.state.drawing.surface;
        state.object = id.filter(|x| x.0 == Kind::Object);
        state.selected = None;
        state.drag = None;
        state.path.clear();
        state.pose = None;
    }
    pub(super) fn face_properties(&mut self, ui: &mut Ui) -> bool {
        let s = &mut self.state.drawing.surface;
        if s.enabled
            && s.object.is_some()
            && self.state.drawing.mode.is_empty()
            && self.editor.project().workspace.brush.erase
        {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut s.whole, true, "一本");
                ui.selectable_value(&mut s.whole, false, "なぞった所");
            });
            return true;
        }
        let (Some(id), Some(index)) = (s.object, s.selected) else {
            return false;
        };
        if !s.enabled {
            return false;
        }
        let Some(item) = row(self.editor.project(), id) else {
            return false;
        };
        let Ok(mut style) = lines::style(item, index) else {
            return false;
        };
        ui.horizontal(|ui| {
            ui.label("線の色");
            ui.color_edit_button_srgba_unmultiplied(&mut style.color);
        });
        ui.add(
            Slider::new(&mut style.width, 1.0..=500.)
                .text("線の太さ")
                .suffix(" px"),
        );
        ui.collapsing("その他", |ui| {
            ui.add(
                Slider::new(&mut style.lift, 0.0..=1.)
                    .text("面からの浮き")
                    .max_decimals(4),
            );
        });
        if let Ok(op) = lines::restyle(item, index, style)
            && let Op::Set(_, value) = &op
            && item.values.get("faceLines") != Some(value)
        {
            self.apply_ops(vec![op]);
        }
        true
    }
    pub(in crate::ui) fn face_controls(&mut self, ui: &mut Ui) {
        let s = &mut self.state.drawing.surface;
        let Some(id) = s.object else { return };
        if self.editor.project().item(id).is_err() || !self.state.drawing.mode.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.selectable_value(&mut s.enabled, false, "絵に描く");
            ui.selectable_value(&mut s.enabled, true, "物に描く");
        });
        if s.enabled {
            ui.menu_button("その他", |ui| {
                ui.add(
                    Slider::new(&mut s.lift, 0.0..=1.)
                        .text("面からの浮き")
                        .max_decimals(4),
                );
            });
        }
    }
    pub(in crate::ui) fn face_row(&mut self, ui: &mut Ui, id: Obj) {
        let Some(item) = row(self.editor.project(), id) else {
            return;
        };
        let missing = lines::missing(item).unwrap_or_default();
        let active =
            self.state.drawing.surface.object == Some(id) && self.state.drawing.surface.enabled;
        ui.horizontal(|ui| {
            ui.add_space(24.);
            let choose = ui.selectable_label(active, "物に描いた線").clicked();
            let lost = !missing.is_empty()
                && ui
                    .button("!")
                    .accessible_name("付け直せなかった線を選ぶ")
                    .on_hover_text("付け直せなかった線を選ぶ")
                    .clicked();
            if choose || lost {
                let previous = self.state.drawing.surface.selected.filter(|_| active);
                self.select([id]);
                self.state.screen = Some("scene");
                self.activate(REG.tools.iter().find(|t| t.key == Key::B).unwrap());
                self.face_target(Some(id));
                self.state.drawing.surface.enabled = true;
                if lost {
                    self.state.drawing.surface.selected = missing
                        .iter()
                        .copied()
                        .find(|&i| previous.is_none_or(|n| i > n))
                        .or_else(|| missing.first().copied());
                }
            }
        });
    }
    pub(in crate::ui) fn finish_face(&mut self) {
        let s = &mut self.state.drawing.surface;
        if s.path.is_empty() {
            return;
        }
        let path = std::mem::take(&mut s.path);
        s.preview.clear();
        let Some((rev, time, id, pose)) = &s.pose else {
            return;
        };
        let p = self.editor.project();
        if *rev != self.revision {
            return;
        }
        let stage = p.selected_stage();
        let mut ops = vec![];
        let brush = &p.workspace.brush;
        let old = p.workspace.selected;
        let result = (|| -> Result<(), String> {
            let new_item;
            let item = if let Some(item) = row(p, *id) {
                if let Some(l) = item.link("layer").and_then(|id| p.layer(id).ok())
                    && (!l.visible || l.fixed)
                {
                    return Err("線の層を表示し、固定を外してください。".into());
                }
                item
            } else {
                if brush.erase {
                    return Ok(());
                }
                let layer = p.next_id(Kind::Layer);
                let mut cache = theo_core::Cache::default();
                let f = theo_core::evaluate(p, stage, f64::from_bits(*time).into(), &mut cache)?;
                new_item = lines::begin(pose.scene(), f, p.next_id(Kind::Paint), stage, layer, *id)
                    .map_err(|e| e.to_string())?;
                let at = p
                    .layers()
                    .iter()
                    .rposition(|l| l.stage == stage && l.content == Content::Scene3D)
                    .map_or(p.layers().len(), |i| i + 1);
                ops.push(Op::Layer(
                    Box::new(Layer::screen(
                        layer.1,
                        stage,
                        "物に描いた線".into(),
                        Content::Raster,
                    )),
                    at,
                ));
                ops.push(Op::Create(new_item.clone()));
                &new_item
            };
            if brush.erase {
                if let Some(op) = pose
                    .erase(item, &path, brush.diameter * 0.5, s.whole)
                    .map_err(|e| e.to_string())?
                {
                    ops.push(op)
                }
            } else {
                ops.push(
                    pose.append(item, &path, &s.weights, pen(brush, s.lift))
                        .map_err(|e| e.to_string())?,
                );
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.error = e;
            return;
        }
        if !ops.is_empty() {
            match self.editor.manual(ops) {
                Err(e) => self.error = e.into(),
                Ok(()) => {
                    self.editor.workspace().selected = old;
                    self.error.clear();
                    self.changed();
                    if let Some((rev, _, _, _)) = &mut self.state.drawing.surface.pose {
                        *rev = self.revision;
                    }
                }
            }
        }
    }
    pub(in crate::ui) fn face_input(
        &mut self,
        g: &Painter,
        image: Rect,
        pos: Pos2,
        inside: bool,
        pressed: bool,
        down: bool,
    ) -> bool {
        let state = &mut self.state.drawing;
        let s = &mut state.surface;
        let Some(id) = s.object else { return false };
        if !s.enabled || !matches!(state.mode, "" | "選択") {
            return false;
        }
        let p = self.editor.project();
        if p.item(id).is_err() {
            return false;
        }
        if !inside && s.path.is_empty() && s.selected.is_none() {
            return true;
        }
        #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
        let _timer = super::super::replay::brush::timer(0);
        let time = p.workspace.time.to_bits();
        if s.path.is_empty()
            && !matches!(&s.pose,Some((r,t,i,_)) if (*r,*t,*i)==(self.revision,time,id))
        {
            s.drag = None;
            let mut cache = theo_core::Cache::default();
            let pose =
                theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
                    .map_err(str::to_owned)
                    .and_then(|f| Pose::new(p, f, id).map_err(|e| e.to_string()));
            match pose {
                Ok(pose) => s.pose = Some((self.revision, time, id, pose)),
                Err(e) => {
                    self.error = e;
                    return true;
                }
            }
        }
        let pose = &s.pose.as_ref().unwrap().3;
        let zoom = image.width() / p.size().0 as f32;
        let xy = <[f32; 2]>::from((pos - image.min) / zoom);
        let to_screen = |q: [f32; 2]| image.min + Vec2::from(q) * zoom;
        let b = &p.workspace.brush;
        let select = state.mode == "選択";
        if !select {
            s.drag = None;
        }
        if select && let Some(item) = row(p, id) {
            if item
                .link("layer")
                .and_then(|l| p.layer(l).ok())
                .is_some_and(|l| !l.visible || l.fixed)
            {
                s.cancel();
                return true;
            }
            if pressed {
                let hit = s
                    .selected
                    .and_then(|i| pose.controls(item, i).ok())
                    .into_iter()
                    .flatten()
                    .map(|c| (c, to_screen(c.xy).distance(pos)))
                    .filter(|(_, distance)| *distance < 7.)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                s.drag = hit.map(|(c, _)| (c, xy));
                if s.drag.is_none() {
                    s.selected = pose.pick(item, xy).ok().flatten();
                }
            }
            if let Some(i) = s.selected {
                let mut preview = None;
                if let Some((control, start)) = s.drag {
                    if !down {
                        s.drag = None;
                    }
                    if xy != start {
                        let delta = (Vec2::from(xy) - Vec2::from(start)).into();
                        match pose.reshape(item, i, control, delta) {
                            Ok(op @ Op::Set(..)) if !down => {
                                self.apply_ops(vec![op]);
                                g.ctx().request_repaint();
                                return true;
                            }
                            Ok(Op::Set(_, value)) => {
                                preview = Some(item.clone().with("faceLines", value));
                            }
                            Err(e) => self.error = e.to_string(),
                            _ => {}
                        }
                    }
                }
                let shown = preview.as_ref().unwrap_or(item);
                if preview.is_some()
                    && let Ok(path) = pose.outline(shown, i)
                {
                    g.add(Shape::line(
                        path.into_iter().map(to_screen).collect(),
                        Stroke::new(1.5, RED),
                    ));
                }
                if let Ok(controls) = pose.controls(shown, i) {
                    for c in &controls {
                        let a = to_screen(c.xy);
                        if c.handle == 0 {
                            g.circle_filled(a, 4., WHITE);
                            g.circle_stroke(a, 4., Stroke::new(1.5, RED));
                        } else {
                            g.line_segment([to_screen(c.anchor), a], Stroke::new(1., RED));
                            g.circle_filled(a, 3., RED);
                        }
                    }
                }
            }
        }
        if select {
            return true;
        }
        if pressed {
            s.selected = None;
            s.path = vec![xy];
            s.preview.clear();
            if pose.touches(xy) {
                s.preview.push(vec![xy]);
            }
            s.weights = vec![weight(b, self.pressure)];
        }
        if let Some(i) = s.selected
            && let Some(item) = row(p, id)
            && let Ok(path) = pose.outline(item, i)
        {
            for q in path {
                g.circle_filled(to_screen(q), 2., RED);
            }
        }
        let mut pen = pen(b, s.lift);
        if !s.path.is_empty() && !b.erase {
            pen.width = (pen.width * weight(b, self.pressure)).max(1.);
        }
        if inside && let Some(ring) = pose.ring(xy, pen.width * 0.5) {
            let ring: Vec<_> = ring.into_iter().map(to_screen).collect();
            for (width, color) in [(3., Color32::BLACK), (1., Color32::WHITE)] {
                g.add(Shape::closed_line(ring.clone(), Stroke::new(width, color)));
            }
        }
        if !s.path.is_empty() {
            if let Some(&prev) = s.path.last()
                && prev != xy
            {
                let a = Vec2::from(prev);
                let b = Vec2::from(xy);
                let steps = (b - a).length().ceil().clamp(1., 65536.) as usize;
                for k in 1..=steps {
                    let q = <[f32; 2]>::from(a + (b - a) * (k as f32 / steps as f32));
                    if pose.touches(q) {
                        if s.preview.is_empty() {
                            s.preview.push(vec![]);
                        }
                        s.preview.last_mut().unwrap().push(q);
                    } else if s.preview.last().is_some_and(|v| !v.is_empty()) {
                        s.preview.push(vec![]);
                    }
                }
                s.path.push(xy);
                s.weights.push(weight(b, self.pressure));
            }
            #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
            super::super::replay::brush::accepted();
            if !down {
                self.finish_face();
                g.ctx().request_repaint();
                self.pressure = None;
                return true;
            }
            let [r, gc, bv, a] = pen.color;
            let color = if b.erase {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(r, gc, bv, a)
            };
            for run in &s.preview {
                if let [q] = run.as_slice() {
                    g.circle_filled(to_screen(*q), pen.width * zoom * 0.5, color);
                } else if !run.is_empty() {
                    g.add(Shape::line(
                        run.iter().copied().map(to_screen).collect(),
                        Stroke::new(pen.width * zoom, color),
                    ));
                }
            }
        }
        true
    }
}

impl Surface {
    pub(in crate::ui) fn drawing(&self) -> bool {
        !self.path.is_empty()
    }
    pub(in crate::ui) fn cancel(&mut self) {
        self.drag = None;
        self.path.clear();
        self.selected = None;
    }
}
