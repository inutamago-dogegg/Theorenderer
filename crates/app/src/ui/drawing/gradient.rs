use super::*;
use crate::ui::widgets::Choices as _;
use theo_core::gradient::{Gradient, STOPS};

impl Doc {
    pub(in crate::ui) fn gradient_input(
        &mut self,
        ui: &mut Ui,
        painter: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
    ) {
        let index = self.selected_index();
        let layer = &self.editor.project().layers()[index];
        let id = layer.uid();
        let fixed = layer.fixed;
        let zoom = image.width() / self.editor.project().size().0 as f32;
        let view = self.state.compare.view.mode();
        let xy = <[f32; 2]>::from((view.point(image, pos) - image.min) / zoom).map(f64::from);
        // 動かした後も、端の印は見えている色の端に置く。
        let pose = layer
            .is_gradient()
            .then(|| theo_core::drawing::pose(self.editor.project(), layer, None));
        let screen = |p: XY| {
            let p = pose.map_or(p, |pose| pose.screen(p));
            view.point(image, image.min + vec2(p[0] as f32, p[1] as f32) * zoom)
        };
        let grip = pose.map_or(xy, |pose| pose.local(xy));
        let ends = if layer.is_gradient() {
            let rows = self.rows_for(vec![id]);
            Gradient::read(|k| rows.iter().find(|r| r.field.name == k).map(|r| &r.value))
                .map(|g| g.ends)
        } else {
            None
        };
        if pressed {
            let hit =
                ends.and_then(|points| points.iter().position(|&p| screen(p).distance(pos) <= 9.));
            if hit.is_some() && fixed {
                return;
            }
            self.state.drawing.gradient_drag = Some((xy, hit));
        }
        let drag = self.state.drawing.gradient_drag;
        let mut points = ends;
        if let Some((start, handle)) = drag {
            if let Some(i) = handle {
                if let Some(pair) = &mut points {
                    pair[i] = grip;
                }
            } else {
                points = Some([start, xy].map(|p| pose.map_or(p, |pose| pose.local(p))));
            }
        }
        if let Some(pair) = points {
            let line = pair.map(screen);
            painter.line_segment(line, Stroke::new(3., Color32::BLACK));
            painter.line_segment(line, Stroke::new(1., WHITE));
            for (i, p) in line.into_iter().enumerate() {
                let label = ["始点", "終点"][i];
                let mark = ui
                    .interact(
                        Rect::from_center_size(p, Vec2::splat(18.)),
                        ui.unique_id().with(("gradient_end", i)),
                        Sense::hover(),
                    )
                    .on_hover_text(label);
                mark.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
                let color = if drag.is_some_and(|(_, h)| h.unwrap_or(1) == i) {
                    RED
                } else if p.distance(pos) <= 9. {
                    RED.gamma_multiply(0.6)
                } else {
                    WHITE
                };
                painter.circle_filled(p, 6., Color32::BLACK);
                painter.circle_filled(p, 4.5, color);
            }
        }
        let Some((start, handle)) = drag else { return };
        if !down {
            self.state.drawing.gradient_drag = None;
        }
        if start == xy
            || (handle.is_none()
                && (start[0] - xy[0]).hypot(start[1] - xy[1]) * f64::from(zoom) < 2.)
        {
            self.cancel_preview();
            return;
        }
        if let Some(i) = handle {
            let key = ["gradient_start", "gradient_end"][i];
            if let Some(ops) = motion::transform(self, vec![Op::Set(id.at(key), Value::Vec2(grip))])
            {
                self.preview_ops(ops);
            }
        } else {
            let p = self.editor.project();
            let base = &p.layers()[index];
            let mut l = Layer::screen(
                p.next_id(Kind::Layer).1,
                base.stage,
                "グラデーション".into(),
                Content::Shape,
            );
            l.parent = base.parent;
            l.gradient_area = self
                .editor
                .selection
                .as_ref()
                .filter(|area| area.size() == p.size())
                .cloned()
                .map(Into::into);
            let [r, g, b] = p
                .workspace
                .brush
                .color
                .map(|x| f64::from(ecolor::linear_f32_from_gamma_u8(x)));
            l.values.insert("gradient_start".into(), Value::Vec2(start));
            l.values.insert("gradient_end".into(), Value::Vec2(xy));
            l.values
                .insert("gradient_circle".into(), Value::Bool(false));
            for (i, (on, color, t)) in STOPS.into_iter().take(2).enumerate() {
                l.values.insert(on.into(), Value::Bool(true));
                l.values
                    .insert(color.into(), Value::Color([r, g, b, 1. - i as f64]));
                l.values.insert(t.into(), Value::Number(i as f64 * 100.));
            }
            // 空のレイヤーを選んで引いた時は、そのレイヤーに入れる。
            let ops = p.drawing_ops(l, index + 1);
            self.preview_ops(ops);
        }
        if !down {
            self.commit_preview();
            if handle.is_none() {
                // 始点は描画色になっている。次に選ぶのは終点の色。
                self.state.drawing.gradient_stop = 1;
                self.state.selection.clear();
                self.reveal = true;
            }
        }
    }

    pub(super) fn gradient_settings(&mut self, ui: &mut Ui, id: theo_core::Id) {
        let rows = self.rows_for(vec![id]);
        let Some(g) = Gradient::read(|k| rows.iter().find(|r| r.field.name == k).map(|r| &r.value))
        else {
            return;
        };
        let mut circle = g.circle;
        widgets::setting(ui, "形", |ui, _| {
            ui.choose(&mut circle, false, "直線");
            ui.choose(&mut circle, true, "円");
        });
        if circle != g.circle {
            self.apply_ops(vec![Op::Set(id.at("gradient_circle"), Value::Bool(circle))]);
        }
        let mut selected = self.state.drawing.gradient_stop;
        if !g.stops.iter().any(|s| s.0 == selected) {
            selected = g.stops[0].0;
        }
        let (rect, bar) =
            ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::click_and_drag());

        bar.widget_info(|| WidgetInfo::labeled(Role::Button, true, "色の帯"));
        let bar = bar.on_hover_text("色の帯");
        let strip = rect.shrink2(vec2(7., 8.));
        let x = |t: f64| strip.left() + strip.width() * t as f32;
        let ratio =
            |p: Pos2| f64::from(((p.x - strip.left()) / strip.width().max(1.)).clamp(0., 1.));
        let rgba = |[r, g, b, a]: [f64; 4]| {
            Color32::from_rgba_unmultiplied(
                ecolor::gamma_u8_from_linear_f32(r as f32),
                ecolor::gamma_u8_from_linear_f32(g as f32),
                ecolor::gamma_u8_from_linear_f32(b as f32),
                (a * 255.).round() as u8,
            )
        };
        for i in 0..strip.width().ceil() as usize {
            let left = strip.left() + i as f32;
            let col = Rect::from_min_size(pos2(left, strip.top()), vec2(1., strip.height()));
            ui.painter().rect_filled(col, 0., Color32::from_gray(190));
            ui.painter().rect_filled(
                Rect::from_min_max(col.min, pos2(col.right(), col.center().y)),
                0.,
                Color32::from_gray(85),
            );
            ui.painter()
                .rect_filled(col, 0., rgba(g.sample(ratio(col.center()))));
        }
        let hit = |p: Pos2| {
            g.stops
                .iter()
                .filter(|s| (x(s.1) - p.x).abs() <= 7.)
                .min_by(|a, b| (x(a.1) - p.x).abs().total_cmp(&(x(b.1) - p.x).abs()))
                .map(|s| s.0)
        };
        for &(slot, t, c) in &g.stops {
            let center = pos2(x(t), strip.bottom());
            let hovered = bar.hover_pos().and_then(hit) == Some(slot);
            let rim = if selected == slot {
                RED
            } else if hovered {
                RED.gamma_multiply(0.6)
            } else {
                WHITE
            };
            ui.painter().circle_filled(center, 7., Color32::BLACK);
            ui.painter().circle_filled(center, 6., rim);
            ui.painter()
                .circle_filled(center, 4., Color32::from_gray(140));
            ui.painter().circle_filled(center, 4., rgba(c));
            let label = format!("色{}", slot + 1);
            let mark = ui
                .interact(
                    Rect::from_center_size(center, Vec2::splat(14.)),
                    bar.id.with(slot),
                    Sense::hover(),
                )
                .on_hover_text(&label);
            mark.widget_info(|| WidgetInfo::labeled(Role::Button, true, label.clone()));
        }
        if bar.clicked()
            && let Some(p) = bar.interact_pointer_pos()
        {
            if let Some(i) = hit(p) {
                selected = i;
            } else if let Some(i) = (0..8).find(|i| !g.stops.iter().any(|s| s.0 == *i)) {
                let (on, color, t) = STOPS[i];
                let at = ratio(p);
                self.apply_ops(vec![
                    Op::Set(id.at(on), Value::Bool(true)),
                    Op::Set(id.at(color), Value::Color(g.sample(at))),
                    Op::Set(id.at(t), Value::Number(at * 100.)),
                ]);
                selected = i;
            }
        }
        if bar.drag_started() {
            self.state.drawing.drag_stop = ui.input(|i| i.pointer.press_origin()).and_then(hit);
        }
        if let Some(slot) = self.state.drawing.drag_stop
            && let Some(p) = bar.interact_pointer_pos()
        {
            selected = slot;
            let (on, color, t) = STOPS[slot];
            if !rect.contains(p) && g.stops.len() > 2 {
                self.cancel_preview();
                if bar.drag_stopped() {
                    let mut ops = vec![Op::Set(id.at(on), Value::Bool(false))];
                    for key in [color, t] {
                        ops.extend(
                            self.editor
                                .project()
                                .keys(&id.at(key))
                                .iter()
                                .map(|k| Op::DropKey(k.id)),
                        );
                    }
                    self.apply_ops(ops);
                }
            } else if (bar.dragged() || bar.drag_stopped())
                && let Some(ops) = motion::transform(
                    self,
                    vec![Op::Set(id.at(t), Value::Number(ratio(p) * 100.))],
                )
            {
                self.preview_ops(ops);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.state.drawing.drag_stop = None;
        }
        self.state.drawing.gradient_stop = selected;
        let (_, color, t) = STOPS[selected];
        for key in [color, t, "gradient_start", "gradient_end"] {
            if let Some(row) = rows.iter().find(|r| r.field.name == key) {
                self.show_row(ui, row, &REG);
            }
        }
    }
}
