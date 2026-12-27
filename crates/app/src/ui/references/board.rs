use super::*;
fn fit(area: Rect, size: Vec2) -> Rect {
    Rect::from_center_size(
        area.center(),
        size * (area.width() / size.x).min(area.height() / size.y),
    )
}
fn xy(r: Rect, p: Pos2) -> [f64; 2] {
    let v = (r.clamp(p) - r.min) / r.size();
    [v.x as f64, v.y as f64]
}
pub(super) fn swatch(d: &mut Doc, ui: &mut Ui, c: [f64; 4]) {
    let [r, g, b, _] = c.map(|x| (x * 255.).round() as u8);
    let (rect, _) = ui.allocate_exact_size(vec2(30., 20.), Sense::hover());
    ui.painter()
        .rect_filled(rect, 3., Color32::from_rgb(r, g, b));
    if ui.button("描画色に").clicked() {
        d.editor.workspace().brush.color = [r, g, b]
    }
    let mats: Vec<_> = d.editor.project().items(K::Material).cloned().collect();
    if !mats.is_empty() {
        ui.menu_button("材質の色に", |ui| {
            for m in mats {
                if ui
                    .button(format!("材質 {}　{}", m.id.1, text(&m, "name")))
                    .clicked()
                {
                    d.apply_ops(vec![Op::Set(m.id.at("color"), V::Color(c))]);
                    ui.close()
                }
            }
        });
    }
}
pub(super) fn show(d: &mut Doc, s: &mut State, i: &Item, ui: &mut Ui) {
    media::update(d, s, i, ui);
    ui.horizontal_wrapped(|ui| {
        ui.strong(text(i, "name"));
        ui.separator();
        ui.selectable_value(&mut s.free, false, "四角で囲む");
        ui.selectable_value(&mut s.free, true, "自由に囲む");
        if ui.button("全体を表示").clicked() {
            s.zoom = 1.;
            s.pan = Vec2::ZERO
        }
        for (j, label) in ["資料だけ", "左右に並べる", "作品に重ねる"]
            .iter()
            .enumerate()
        {
            ui.selectable_value(&mut s.compare, j, *label);
        }
    });
    study::controls(d, s, i, ui);
    let Some(f) = &s.frame else {
        if s.request.is_some() {
            ui.spinner();
        } else {
            ui.label(&s.message);
        }
        media::original(d, s, i, ui);
        return;
    };
    let (area, res) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            (ui.available_height()
                - if s.study.showing_results() {
                    252.
                } else {
                    212.
                })
            .max(176.),
        ),
        Sense::click_and_drag(),
    );
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 3., DARK);
    let mut left = area.shrink(8.);
    let mut right = left;
    if s.compare == 1 {
        left.max.x = area.center().x - 4.;
        right.min.x = area.center().x + 4.;
    }
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    if s.compare != 0
        && let Some(id) = s.study.work_texture().or(d.texture)
    {
        let (w, h) = d.editor.project().size();
        let work = fit(right, vec2(w as f32, h as f32));
        painter.image(id, work, uv, Color32::WHITE);
        if s.compare == 1 {
            s.study.work_overlay(&painter, work);
            if res.clicked()
                && let Some(pt) = res.interact_pointer_pos()
                && work.contains(pt)
            {
                s.study.trace(d, xy(work, pt), f.time);
            }
        }
    }
    if res.hovered() && res.hover_pos().is_some_and(|pos| left.contains(pos)) {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0. {
            let old = s.zoom;
            s.zoom = (old * (scroll * 0.004).exp()).clamp(1., 20.);
            let delta = res.hover_pos().unwrap_or(left.center()) - left.center();
            s.pan = delta - (delta - s.pan) * (s.zoom / old);
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.);
        }
    }
    if res.dragged_by(PointerButton::Secondary) {
        s.pan += res.drag_delta()
    }
    let base = fit(left, f.texture.resolution_vec2());
    let r = Rect::from_center_size(base.center() + s.pan, base.size() * s.zoom);
    let p = painter.with_clip_rect(left.intersect(ui.clip_rect()));
    p.image(
        s.study.texture().unwrap_or(f.texture.id()),
        r,
        uv,
        if s.compare == 2 {
            Color32::from_white_alpha(135)
        } else {
            Color32::WHITE
        },
    );
    s.study.overlay(&p, r);
    if !s.study.mirrored()
        && let Some(pos) = res.interact_pointer_pos()
    {
        if res.clicked() && left.contains(pos) && r.contains(pos) {
            let pt = xy(r, pos);
            s.draft.points = vec![pt];
            let (w, h) = f.pixels.dimensions();
            let col = f.pixels.get_pixel(
                ((pt[0] * w as f64) as u32).min(w - 1),
                ((pt[1] * h as f64) as u32).min(h - 1),
            );
            s.draft.color = Some(col.0.map(|x| x as f64 / 255.));
        }
        if res.drag_started_by(PointerButton::Primary)
            && let Some(a) = ui.input(|i| i.pointer.press_origin())
            && left.contains(a)
            && r.contains(a)
        {
            s.drag = Some(s.draft.clone());
            s.draft.points = vec![xy(r, a)];
            s.draft.color = None;
        }
        if s.drag.is_some() {
            if !s.free {
                s.draft.points.truncate(1)
            }
            s.draft.points.push(xy(r, pos));
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        s.drag = None;
    }
    let mut points: Vec<_> = s
        .draft
        .points
        .iter()
        .map(|a| r.min + r.size() * vec2(a[0] as f32, a[1] as f32))
        .collect();
    if s.study.mirrored() {
        for point in &mut points {
            point.x = r.left() + r.right() - point.x
        }
    }
    for stroke in [
        Stroke::new(4., Color32::BLACK),
        Stroke::new(2., Color32::from_rgb(255, 219, 100)),
    ] {
        match points.as_slice() {
            [] => (),
            [a] => {
                p.circle_stroke(*a, 6., stroke);
            }
            [a, b, ..] if !s.free => {
                p.rect_stroke(Rect::from_two_pos(*a, *b), 0., stroke, StrokeKind::Middle);
            }
            _ => {
                p.add(Shape::closed_line(points.clone(), stroke));
            }
        }
    }
    if f.duration > 0. {
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if s.play { "一時停止" } else { "再生" })
                .clicked()
            {
                s.play = !s.play;
                if s.play
                    && (f.time >= f.duration
                        || (text(i, "type") != "sequence" && f.time + f.interval >= f.duration))
                {
                    s.at = 0.;
                }
            }
            for (label, step) in [("前のコマ", -1), ("次のコマ", 1)] {
                if ui.button(label).clicked() {
                    s.play = false;
                    s.step = step;
                }
            }
            ui.label(format!("{:.3} 秒", f.time));
            if ui.button("ここから").clicked() {
                s.draft.start = Some(f.time);
                s.draft.end = None
            }
            if ui.button("ここまで").clicked() {
                s.play = false;
                s.draft.end = Some(f.time)
            }
            if ui.button("この瞬間").clicked() {
                s.play = false;
                s.draft.start = Some(f.time);
                s.draft.end = Some(f.time)
            }
        });
        let (line, t) =
            ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::click_and_drag());
        let x = |v: f64| line.left() + line.width() * (v / f.duration) as f32;
        let y = line.center().y;
        ui.painter().hline(line.x_range(), y, (3., DARK));
        ui.painter().line_segment(
            [
                s.draft.start.unwrap_or(f.time),
                s.draft.end.unwrap_or(f.time),
            ]
            .map(|v| pos2(x(v), y)),
            (6., RED),
        );
        ui.painter().circle_filled(pos2(x(f.time), y), 6., RED);
        if (t.clicked() || t.dragged())
            && let Some(pos) = t.interact_pointer_pos()
        {
            s.play = false;
            s.at = xy(line, pos)[0] * f.duration;
        }
    }
    study::results(d, s, ui);
    ui.horizontal_wrapped(|ui| {
        if !s.study.mirrored() {
            ui.label("資料をクリックして色を拾う　ホイールで拡大　右ドラッグで移動");
        }
        media::original(d, s, i, ui);
    });
}
