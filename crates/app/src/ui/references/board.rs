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
pub(super) fn drawing_color(d: &mut Doc, c: [f64; 4]) {
    let [r, g, b, _] = c.map(|x| (x * 255.).round() as u8);
    d.editor.workspace().brush.color = [r, g, b];
}
pub(super) fn swatch(d: &mut Doc, ui: &mut Ui, c: [f64; 4]) {
    let [r, g, b, _] = c.map(|x| (x * 255.).round() as u8);
    let (rect, _) = ui.allocate_exact_size(vec2(30., 20.), Sense::hover());
    ui.painter()
        .rect_filled(rect, 3., Color32::from_rgb(r, g, b));
    if ui.button("この色で描く").clicked() {
        drawing_color(d, c)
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
const OUTLINES: [(bool, &str); 2] = [(false, "四角で囲む"), (true, "自由に囲む")];

#[derive(Clone, Copy)]
enum Clip {
    Play,
    Previous,
    Next,
    Start,
    End,
    Still,
}
fn clip_actions(playing: bool) -> [(&'static str, Clip); 6] {
    use Clip::*;
    [
        (if playing { "一時停止" } else { "再生" }, Play),
        ("前のコマ", Previous),
        ("次のコマ", Next),
        ("ここから", Start),
        ("ここまで", End),
        ("この瞬間", Still),
    ]
}
fn clip_action(s: &mut State, action: Clip, sequence: bool) {
    let Some(f) = &s.frame else { return };
    // 選んだ時刻の絵を読んでいる間に押しても、前の絵の時刻にしない。
    let now = if s.play { f.time } else { s.at };
    match action {
        Clip::Play => {
            s.play = !s.play;
            if s.play && (f.time >= f.duration || (!sequence && f.time + f.interval >= f.duration))
            {
                s.at = 0.;
            }
        }
        Clip::Previous | Clip::Next => {
            s.play = false;
            s.step = if matches!(action, Clip::Previous) {
                -1
            } else {
                1
            };
        }
        Clip::Start => {
            s.draft.start = Some(now);
            s.draft.end = None;
        }
        Clip::End => {
            s.play = false;
            s.draft.end = Some(now);
        }
        Clip::Still => {
            s.play = false;
            s.draft.start = Some(now);
            s.draft.end = Some(now);
        }
    }
}
pub(super) fn search_choices(s: &State, i: &Item, out: &mut commands::Choices) {
    if s.frame.as_ref().is_some_and(|f| f.duration > 0.) {
        let sequence = text(i, "type") == "sequence";
        for (label, action) in clip_actions(s.play) {
            out.selected(&format!("資料　{label}"), "動画 clip", move |d| {
                clip_action(&mut d.state.references, action, sequence)
            });
        }
    }

    for (free, label) in OUTLINES {
        out.selected(label, "資料 範囲", move |d| {
            d.state.references.free = free
        });
    }
    if s.compare == 2 {
        out.selected("資料を隠す", "overlay", |d| {
            let s = &mut d.state.references;
            s.hide_overlay = !s.hide_overlay;
        });
        out.edit("資料の濃さ", "opacity", |d, ui, focus| {
            ui.label("濃さ");
            let r = ui.add(
                DragValue::new(d.state.references.opacity.get_or_insert(135))
                    .range(0..=255)
                    .update_while_editing(false),
            );
            if focus {
                r.request_focus()
            }
        });
    }
}
pub(super) fn record_label(d: &Doc, s: &State) -> Option<&'static str> {
    let changed = s
        .draft
        .source
        .and_then(|id| d.editor.project().item(id).ok())
        .is_some_and(|n| {
            let original = Draft::from_note(n);
            original.points != s.draft.points
                || original.start != s.draft.start
                || original.end != s.draft.end
        });
    if s.retry_note {
        Some("記録を再試行")
    } else if changed && s.drag.is_none() {
        Some("範囲を更新")
    } else if s.study.showing_results() {
        Some("測った値を残す")
    } else if s.draft.source.is_none() {
        Some(if s.draft.color.is_some() {
            "色を残す"
        } else if s.draft.start.is_some() {
            "時間を残す"
        } else {
            "全体を残す"
        })
    } else {
        None
    }
}
pub(super) fn record_note(d: &mut Doc, s: &mut State, i: &Item) {
    let whole = s.draft == Draft::default() && !s.study.showing_results();
    let measured = s.study.showing_results();
    save(d, s, i, measured);
    if whole && !s.retry_note {
        s.draft = Draft::default();
    }
}
pub(super) fn show(d: &mut Doc, s: &mut State, i: &Item, ui: &mut Ui, below: bool) {
    media::update(d, s, i, ui);
    let mut record = false;
    ui.horizontal_wrapped(|ui| {
        ui.menu_button(
            if s.free {
                "自由に囲む"
            } else {
                "四角で囲む"
            },
            |ui| {
                for (free, label) in OUTLINES {
                    if ui.choose(&mut s.free, free, label).clicked() {
                        ui.close();
                    }
                }
            },
        )
        .response
        .on_hover_text("ドラッグで囲む　クリックで色を拾う　ホイールで拡大　右ドラッグで移動");
        ui.separator();
        let words = crate::ui::widgets::switch(ui, &mut s.writing, "メモを書く");
        if words.clicked() {
            s.begin_words = s.writing;
        }
        #[cfg(feature = "replay")]
        replay::mark("メモを書く", &words);
        if !s.writing {
            s.cancel_composition();
        }
        let label = record_label(d, s);
        if let Some(label) = label {
            let button = ui.button(label);
            #[cfg(feature = "replay")]
            replay::mark(label, &button);
            record = button.clicked();
        }
        ui.separator();
        study::actions(s, ui);
        ui.menu_button("資料の情報", |ui| {
            ui.set_width(300.);
            ui.strong(text(i, "name"));
            source(d, i, ui);
            media::original(d, s, i, ui);
        });
        if (s.zoom != 1. || s.pan != Vec2::ZERO)
            && ui
                .button("全体を表示")
                .on_hover_text(bindings::label(ui.ctx(), "fit"))
                .clicked()
        {
            s.zoom = 1.;
            s.pan = Vec2::ZERO;
        }
    });
    study::controls(d, s, i, ui);
    // コマや範囲の変更で古くなった測定値を除いてから記録する。
    if record && s.composing.is_none() {
        record_note(d, s, i);
    }
    let Some(f) = &s.frame else {
        if s.request.is_some() {
            ui.spinner();
        } else {
            ui.label(&s.message);
        }
        media::original(d, s, i, ui);
        return;
    };
    let reserve =
        if s.writing && below { 178. } else { 10. } + if f.duration > 0. { 124. } else { 0. };
    if s.compare == 2 {
        ui.horizontal(|ui| {
            crate::ui::widgets::switch(ui, &mut s.hide_overlay, "資料を隠す");
            let opacity = s.opacity.get_or_insert(135);
            let mut percent = f32::from(*opacity) * 100. / 255.;
            if ui
                .add(
                    Slider::new(&mut percent, 0.0..=100.0)
                        .suffix("%")
                        .text("資料の不透明度")
                        .fixed_decimals(0),
                )
                .changed()
            {
                *opacity = (percent * 255. / 100.).round() as u8;
            }
        });
    }
    let mut outline = None;
    let mut picked = false;
    let (area, res) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            (ui.available_height() - reserve).max(80.),
        ),
        Sense::click_and_drag(),
    );
    let res = res.on_hover_cursor(CursorIcon::Crosshair);
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 3., SURROUND);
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
        if s.compare == 2 {
            outline = Some(work);
        }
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
            Color32::from_white_alpha(if s.hide_overlay {
                0
            } else {
                s.opacity.unwrap_or(135)
            })
        } else {
            Color32::WHITE
        },
    );
    if s.compare != 2 || !s.hide_overlay {
        s.study.overlay(&p, r);
    }
    if let Some(work) = outline {
        painter.rect_stroke(work, 0., (1., Color32::WHITE), StrokeKind::Inside);
        painter.text(
            work.left_top(),
            Align2::LEFT_TOP,
            "作品",
            FontId::proportional(13.),
            Color32::WHITE,
        );
    }
    #[cfg(test)]
    {
        s.picture_rect = Some(r.intersect(left));
    }
    if !s.study.mirrored()
        && let Some(pos) = res.interact_pointer_pos()
    {
        if res.clicked() && left.contains(pos) && r.contains(pos) {
            picked = s.draft.source.is_some();
            let pt = xy(r, pos);
            if s.draft.points.len() < 2 {
                s.draft.points = vec![pt];
            }
            let (w, h) = f.pixels.dimensions();
            let col = f.pixels.get_pixel(
                ((pt[0] * w as f64) as u32).min(w - 1),
                ((pt[1] * h as f64) as u32).min(h - 1),
            );
            s.draft.color = Some(col.0.map(|x| x as f64 / 255.));
            s.writing = true;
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
    let enclosed = !ui.input(|i| i.pointer.primary_down())
        && finish_drag(&mut s.drag, &mut s.draft, s.link.is_some(), r);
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
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for (label, action) in clip_actions(s.play) {
                if matches!(action, Clip::Start) {
                    ui.label(format!("{:.3} 秒", f.time));
                }
                if ui.button(label).clicked() {
                    picked = Some(action);
                }
            }
        });
        if let Some(action) = picked {
            clip_action(s, action, text(i, "type") == "sequence");
        }
        let Some(f) = &s.frame else { return };
        let (line, t) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                if s.study.bars().is_empty() { 22. } else { 58. },
            ),
            Sense::click_and_drag(),
        );
        let x = |v: f64| line.left() + line.width() * (v / f.duration) as f32;
        let y = line.bottom() - 11.;
        let bars = s.study.bars();
        let max = bars.iter().map(|b| b.1).fold(0.1, f64::max);
        for &([a, b], value) in bars {
            ui.painter().rect_filled(
                Rect::from_two_pos(
                    pos2(x(a), y - 6.),
                    pos2(x(b), y - 6. - 34. * (value / max) as f32),
                ),
                0.,
                Color32::LIGHT_GRAY,
            );
        }
        ui.painter()
            .vline(x(f.time), line.y_range(), (1., Color32::WHITE));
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
    if picked {
        save(d, s, i, false);
    }
    if enclosed {
        s.word_session += 1;
        s.play = false;
        s.study.enclosed();
        s.writing = true;
        save(d, s, i, false);
        ui.ctx().request_repaint();
    }
    if !text(i, "path").is_empty() && !Path::new(text(i, "path")).is_file() {
        ui.label("原本を開けません。資料の情報");
    }
}

// 離すまで元の記録を退避し、Esc ならそのまま戻せるようにする。
fn finish_drag(drag: &mut Option<Draft>, draft: &mut Draft, linking: bool, r: Rect) -> bool {
    let Some(old) = drag.take() else { return false };
    if draft.points.len() < 2 {
        *draft = old;
        return false;
    }
    if old.source.is_some() && (linking || !inside(&old.points, draft.points[0], r)) {
        *draft = Draft {
            points: std::mem::take(&mut draft.points),
            ..Default::default()
        };
    }
    true
}
fn inside(points: &[[f64; 2]], start: [f64; 2], r: Rect) -> bool {
    let pixel = |a: &[f64; 2]| r.min + r.size() * vec2(a[0] as f32, a[1] as f32);
    let p = pixel(&start);
    match points {
        [] => true,
        [a] => pixel(a).distance(p) <= 6.,
        [a, b] => Rect::from_two_pos(pixel(a), pixel(b))
            .expand(5.)
            .contains(p),
        _ => {
            let mut a = pixel(points.last().unwrap());
            let mut hit = false;
            for b in points.iter().map(pixel) {
                let edge = b - a;
                let t = ((p - a).dot(edge) / edge.length_sq().max(f32::EPSILON)).clamp(0., 1.);
                if (a + edge * t).distance(p) <= 5. {
                    return true;
                }
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * edge.x / edge.y {
                    hit = !hit;
                }
                a = b;
            }
            hit
        }
    }
}
