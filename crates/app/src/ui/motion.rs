use super::*;
use crate::ui::widgets::Choices as _;
use registry::Row;
use theo_core::{Addr, Curve, Key as Point, Kind, Op, Time, Value, fields::lookup};
pub(super) mod bands;
pub(in crate::ui) mod path;
pub(super) mod space;
pub(super) use path::layer_point;
mod beats;
mod cuts;
pub(super) mod fixed;
mod markers;
pub(super) mod preset;
mod tracks;
pub(super) use tracks::picture_end;
use tracks::*;
pub(super) use tracks::{add_motion, additions};
#[derive(Default)]
pub struct State {
    marker: Option<markers::Edit>,
    fixed: fixed::State,
    bands: bands::State,
    pub open: bool,
    pub(super) auto: bool,
    #[cfg(test)]
    pub(super) beat_label: Option<Pos2>,
    #[cfg(test)]
    pub(super) exposure: Option<Rect>,
    beats: bool,
    beat_name: String,
    pose_name: String,
    pose: Option<PosePreview>,
    anchor: Option<(f64, f64)>,
    /// 再生を始めた時刻。流しながら動きを足す時は、ここから付ける。
    from: f64,
    pub(super) range: Option<[f64; 2]>,
    selected: Vec<u64>,
    retouch: Option<(u64, f64)>,
    reveal: Option<Addr>,
    copy: Vec<Point>,
    copied_fix: Option<(u64, f64, f64)>,
    zoom: f32,
    offset: f32,
    graph: usize,
    drag: Option<Drag>,
    options: bool,
    requested: Option<&'static str>,
    view: path::View,
}
struct PosePreview {
    revision: u64,
    time: f64,
    target: theo_core::Id,
    name: String,
    project: Project,
}

pub(super) fn pose(d: &Doc) -> Option<&Project> {
    if let Some(p) = fixed::preview(d) {
        return Some(p);
    }
    if let Some(p) = bands::preview(d) {
        return Some(p);
    }
    let m = &d.state.motion;
    let preview = m.pose.as_ref()?;
    let current = d.editor.project();
    (m.open
        && m.beats
        && d.selection().as_slice() == [preview.target]
        && preview.revision == current.revision
        && preview.time == current.workspace.time)
        .then_some(&preview.project)
}
fn timeline(d: &Doc) -> &Project {
    if d.previewing() {
        d.displayed()
    } else {
        d.editor.project()
    }
}
pub(super) fn register(r: &mut Registry) {
    r.row_action("motion", diamond);
    r.mark(registry::Mark {
        id: "motion.position",
        order: 0,
        paint: guide,
        hit: path::hit,
        input: path::input,
    })
}
pub(super) fn save(d: &Doc, l: &mut serde_json::Value) {
    let m = &d.state.motion;
    if !m.beat_name.is_empty() || !m.pose_name.is_empty() {
        l["motionNames"] = serde_json::json!((&m.beat_name, &m.pose_name));
    }
    l["motionView"] = serde_json::json!(d.state.motion.view);
    if let Some(range) = d.state.motion.range {
        l["repeat"] = serde_json::json!(range)
    }
}
pub(super) fn fps(p: &Project) -> f64 {
    p.fps.map_or(30., Time::seconds)
}
pub(super) fn duration(p: &Project) -> f64 {
    p.stage_duration(p.selected_stage())
}
/// キー、コマ、火花、モデルの動き、時刻で変わる計算のどれかがある。
pub(super) fn moves(p: &Project) -> bool {
    if !p.motion_keys().is_empty()
        || p.layers()
            .iter()
            .any(|l| drawing::animated_layer(l) || l.is_cut() || theo_core::sparks::enabled(l))
        || p.items(Kind::Object)
            .any(|i| matches!(theo_core::motion_mix::read(i), Ok(Some(_))))
    {
        return true;
    }
    if p.items(Kind::Wire).next().is_none() {
        return false;
    }
    let end = duration(p);
    let at = |t: f64| {
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(p, p.selected_stage(), t.into(), &mut cache).ok()?;
        Some(
            f.values
                .iter()
                .filter(|(a, _)| a.0.0 != Kind::Node)
                .map(|(a, r)| (a.clone(), r.value.clone()))
                .collect::<Vec<_>>(),
        )
    };
    let first = at(0.);
    [0.13, 0.37, 0.71].iter().any(|t| at(end * t) != first)
}
pub(super) fn seek(d: &mut Doc, time: f64) {
    d.editor.workspace().time = time.max(0.);
    fixed::sync_time(d);
    d.state.motion.anchor = None;
    d.refresh = true;
}
fn jump(d: &mut Doc, key: Key) {
    let p = d.editor.project();
    let t = p.workspace.time;
    let f = fps(p);
    // 再生や書き出しと同じく、秒への換算誤差で終端の一枚を足さない。
    let last = (duration(p) * f - 1e-9).ceil().max(1.) - 1.;
    let times = || points(p).map(|k| key_time(p, k));
    let next = match key {
        Key::J => times()
            .filter(|x| *x < t)
            .max_by(f64::total_cmp)
            .unwrap_or(t),
        Key::K => times()
            .filter(|x| *x > t)
            .min_by(f64::total_cmp)
            .unwrap_or(t),
        Key::Home => 0.,
        Key::End => last / f,
        Key::ArrowLeft => ((t * f - 1e-8).ceil() - 1.).rem_euclid(last + 1.) / f,
        _ => ((t * f + 1e-8).floor() + 1.).rem_euclid(last + 1.) / f,
    };
    d.state.playing = false;
    seek(d, next)
}
pub(super) fn play(d: &mut Doc) {
    if d.state.motion.pose.take().is_some() {
        d.refresh = true;
    }
    d.state.playing = !d.state.playing;
    if d.state.playing {
        d.state.motion.from = d.editor.project().workspace.time;
    }
    d.state.motion.anchor = None;
}
impl State {
    pub(super) fn selected_keys(&self) -> bool {
        self.open && (!self.selected.is_empty() || self.retouch.is_some())
    }
    pub(super) fn can_paste(&self) -> bool {
        self.open && (!self.copy.is_empty() || self.copied_fix.is_some())
    }
}
pub(super) fn keyboard(d: &mut Doc, id: &str) {
    match id {
        "copy" => {
            tracks::copy_selected(d);
        }
        "paste" => tracks::paste(d),
        "play" => play(d),
        "previous-key" => jump(d, Key::J),
        "next-key" => jump(d, Key::K),
        "start" => jump(d, Key::Home),
        "end" => jump(d, Key::End),
        "previous-frame" => jump(d, Key::ArrowLeft),
        "next-frame" => jump(d, Key::ArrowRight),
        "ease" => curve(d, EASE),
        "delete" => delete(d),
        _ => unreachable!("操作表に実行先がありません: {id}"),
    }
}
pub(super) fn tick(d: &mut Doc, ui: &Ui) {
    if let Some((id, dt)) = d.state.motion.retouch
        && (!d.state.motion.selected.is_empty()
            || !points(d.editor.project())
                .any(|k| k.id == id && k.accent.as_ref().is_some_and(|ac| ac.span(dt).is_some())))
    {
        d.state.motion.retouch = None;
    }
    fixed::sync_time(d);
    fixed::poll(d, ui);
    bands::tick(d, ui);
    if d.state.motion.pose.is_some() && pose(d).is_none() {
        d.state.motion.pose = None;
        d.refresh = true;
    }
    if d.screen_id() == "references" || d.previewing() {
        d.state.motion.anchor = None;
        return;
    }
    if !d.state.playing {
        return;
    }
    let p = d.editor.project();
    let f = fps(p);
    let len = duration(p);
    let [a, b] = d
        .state
        .motion
        .range
        .filter(|[_, b]| *b <= len)
        .unwrap_or([0., len]);
    let now = ui.input(|i| i.time);
    let t = p.workspace.time;
    let (start, at) = *d
        .state
        .motion
        .anchor
        .get_or_insert((now, if t >= a && t < b { t } else { a }));
    let frame = (((at - a) + (now - start)) * f + 1e-9)
        .floor()
        .rem_euclid((((b - a) * f) - 1e-9).ceil().max(1.));
    let next = a + frame / f;
    if t != next {
        d.editor.workspace().time = next;
        fixed::sync_time(d);
        d.refresh = true
    }
    ui.ctx()
        .request_repaint_after(Duration::from_secs_f64((1. / f).min(1.)));
}
const GRAPHS: [&str; 3] = ["キー", "値", "速さ"];
fn graph(m: &mut State, i: usize) {
    m.graph = i;
    m.options = false;
    m.beats = false;
    m.view.open = false;
}
fn auto(m: &mut State) {
    m.auto = !m.auto;
    m.open = true;
}
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    if d.state.motion.open {
        path::choices(d, out);
        beats::choices(d, out);
        let (lo, hi) = bounds(d.editor.project(), &selected(d));
        let len = duration(d.editor.project());
        if lo < hi && hi < len {
            out.selected(
                "選んだキーを繰り返す",
                "loop 選択範囲",
                move |d| {
                    let f = fps(d.editor.project());
                    d.state.motion.range = Some([lo, (hi + 1. / f).min(len)]);
                    d.state.motion.anchor = None;
                    seek(d, lo);
                },
            );
        }
        out.run("時間軸　全体", "timeline fit", |d| {
            d.state.motion.zoom = 1.;
            d.state.motion.offset = 0.;
        });
        out.edit("時間軸を拡大", "timeline zoom", |d, ui, focus| {
            ui.label("時間軸を拡大");
            let r = ui.add(
                DragValue::new(&mut d.state.motion.zoom)
                    .range(1.0..=64.)
                    .update_while_editing(false),
            );
            if focus {
                r.request_focus()
            }
        });
        if d.state.motion.beats {
            out.run(
                "キーの編集に戻る",
                "キーとポーズ 節目",
                |d| d.state.motion.beats = false,
            );
        }
    }
    if d.state.motion.open && d.state.motion.selected_keys() {
        tracks::curve_choices(d, out);
    }
    out.run(
        if d.state.motion.open {
            "時間を閉じる"
        } else {
            "時間"
        },
        "タイムライン timeline",
        |d| d.state.motion.open = !d.state.motion.open,
    );
    out.run("自動記録", "auto key オートキー", |d| {
        auto(&mut d.state.motion)
    });
    for (i, name) in GRAPHS.into_iter().enumerate() {
        out.run(&format!("時間　{name}"), "グラフ graph", move |d| {
            let m = &mut d.state.motion;
            m.open = true;
            graph(m, i);
        });
    }
    out.run(
        "区間を繰り返す",
        "loop ループ 繰り返し",
        |d| {
            let len = duration(d.editor.project());
            let m = &mut d.state.motion;
            m.range = if m.range.is_some() {
                None
            } else {
                Some([0., len])
            };
            m.anchor = None;
            m.open = true;
            graph(m, 0);
            m.options = true;
        },
    );
    for (name, key) in [
        ("長さと繰り返し", ""),
        ("長さ", "duration"),
        ("1秒あたりの枚数", "fps"),
        ("移動経路", "path"),
        ("キーとポーズ", "beats"),
        ("繰り返しの始まり", "from"),
        ("繰り返しの終わり", "to"),
    ] {
        if matches!(key, "from" | "to") && d.state.motion.range.is_none() {
            continue;
        }
        out.run(&format!("時間　{name}"), key, move |d| {
            let m = &mut d.state.motion;
            m.open = true;
            graph(m, 0);
            m.view.open = key == "path";
            m.beats = key == "beats";
            m.options = !m.view.open && !m.beats;
            m.requested = matches!(key, "duration" | "fps" | "from" | "to").then_some(key);
        });
    }
}
fn record_button(m: &mut State, ui: &mut Ui, color: Color32) {
    let record = ui.allocate_response(vec2(24., 24.), Sense::click());
    record.widget_info(|| WidgetInfo::labeled(Role::Button, true, "自動記録"));
    ui.painter()
        .circle_filled(record.rect.center(), 5.5, if m.auto { RED } else { color });
    if record.on_hover_text("自動記録").clicked() {
        auto(m);
    }
}
fn close_timeline(d: &mut Doc) {
    markers::finish(d);
    d.state.motion.drag = None;
    if !d.warping() && !d.previewing_range() {
        d.finish_field_change();
    }
}
pub(super) fn toggle(d: &mut Doc, ui: &mut Ui) {
    let m = &mut d.state.motion;
    let toggle = ui.add(
        Button::new(
            RichText::new(if m.open {
                "タイムラインを閉じる"
            } else {
                "タイムライン"
            })
            .color(WHITE),
        )
        .fill(Color32::from_gray(76)),
    );
    #[cfg(feature = "replay")]
    crate::ui::replay::mark("タイムライン", &toggle);
    if toggle.clicked() {
        m.open = !m.open;
        if !m.open {
            close_timeline(d);
        }
    }
    let m = &mut d.state.motion;
    if m.auto {
        ui.colored_label(Color32::LIGHT_RED, "自動記録中");
    }
    if !m.open
        && d.state.playing
        && !(d.state.screen == Some("scene") && d.state.scene.has_motion())
        && d.state.screen != Some("compare")
        && !d.state.compare.view.mode().active()
        && ui.button(RichText::new("停止").color(DARK)).clicked()
    {
        play(d)
    }
}
pub(super) fn key_time(p: &Project, k: &Point) -> f64 {
    k.time.seconds() / p.motion_factor(k.target, "motion.speed")
}
fn put(p: &Project, a: Addr, mut v: Value) -> Op {
    let t = p.workspace.time * p.motion_factor(a.0, "motion.speed");
    if matches!(a.0.0, Kind::Layer | Kind::Object)
        && let Value::Number(x) = &mut v
    {
        match a.1.as_str() {
            "position.x" => *x -= p.motion_factor(a.0, "motion.x"),
            "position.y" => *x -= p.motion_factor(a.0, "motion.y"),
            "position.z" => *x -= p.motion_factor(a.0, "motion.z"),
            "scale.x" | "scale.y" | "scale.z" => *x /= p.motion_factor(a.0, "motion.size"),
            _ => {}
        }
    }
    if let Value::Number(x) = &v
        && let Some(k) = p.retouch(
            &a,
            t.into(),
            *x,
            6. * p.motion_factor(a.0, "motion.speed") / fps(p),
        )
    {
        return Op::PutKey(k);
    }
    let mut k = p
        .keys(&a)
        .iter()
        .find(|k| k.time.seconds() == t)
        .cloned()
        .unwrap_or_else(|| Point::new(0, a, t.into(), v.clone()));
    k.value = v;
    Op::PutKey(k)
}
/// 途中のコマで変えた値を記録する。初めての記録なら、変える前の値も先頭に残す。
/// 今のコマだけに置くと、全体が新しい値のまま動かない。
fn puts(p: &Project, a: Addr, v: Value) -> Vec<Op> {
    let mut ops = vec![];
    if p.keys(&a).is_empty()
        && p.workspace.time >= 0.5 / fps(p)
        && let Ok(old) = p.read_value(&a)
    {
        ops.push(Op::PutKey(Point::new(0, a.clone(), Time::from(0.), old)));
    }
    ops.push(put(p, a, v));
    ops
}
fn whole(p: &Project, auto: bool, a: &Addr, v: &Value) -> Option<Vec<Op>> {
    (!auto).then(|| preset::shift(p, a, v)).flatten()
}
pub(super) fn opacity(d: &mut Doc, v: u8) {
    let p = d.editor.project();
    let a = p.layers()[d.selected_index()].uid().at("opacity");
    if d.state.motion.auto || !p.keys(&a).is_empty() {
        d.apply_ops(puts(p, a, Value::Number(v.into())))
    } else {
        d.edit(Edit::Opacity(v))
    }
}
pub(super) fn record(d: &mut Doc, row: &Row, ops: Vec<Op>) -> Option<Vec<Op>> {
    if row.field.correction && row.source != "置いた値" && row.source != "キー" {
        return transform(d, ops);
    }
    let p = d.editor.project();
    Some(
        ops.into_iter()
            .zip(&row.values)
            .flat_map(|(op, old)| {
                if let Op::Set(a, v) = &op
                    && row.field.key
                    && (d.state.motion.auto || !p.keys(a).is_empty())
                {
                    return if v == old {
                        vec![]
                    } else if let Some(ops) = whole(p, d.state.motion.auto, a, v) {
                        ops
                    } else {
                        puts(p, a.clone(), v.clone())
                    };
                }
                vec![op]
            })
            .collect(),
    )
}
/// 今のコマに打ってあるキー。
fn key_here(p: &Project, a: &Addr) -> Option<u64> {
    let t = p.workspace.time;
    p.keys(a)
        .iter()
        .find(|k| (key_time(p, k) - t).abs() < 0.5 / fps(p))
        .map(|k| k.id)
}
fn diamond(d: &mut Doc, ui: &mut Ui, row: &Row) {
    if !row.field.key {
        return;
    }
    let p = d.editor.project();
    #[cfg(test)]
    if row.field.name == "position.y" {
        d.height_record_clip = ui.clip_rect();
    }
    let addresses = || row.ids.iter().map(|id| id.at(row.field.name));
    let on = addresses().all(|a| !p.keys(&a).is_empty());
    let here: Vec<_> = addresses().map(|a| key_here(p, &a)).collect();
    let drop = here.iter().all(Option::is_some);
    let label = if drop {
        "キーを消す"
    } else {
        "キーを足す"
    };
    let b = ui
        .add(
            Button::new(RichText::new(if drop { "◆" } else { "◇" }).color(if on {
                RED
            } else {
                DARK
            }))
            .frame_when_inactive(false),
        )
        .on_hover_text(label);
    b.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            true,
            format!("{}の{}", row.field.label, label),
        )
    });
    #[cfg(feature = "replay")]
    crate::ui::replay::mark(&format!("{}の{}", row.field.label, label), &b);
    if b.clicked() {
        let revision = p.revision;
        let mut started = Vec::new();
        let ops = addresses()
            .zip(&row.values)
            .zip(&here)
            .filter_map(|((a, v), key)| match key {
                // 最後の一つを消すと、見えている値のまま止まる。
                Some(_) if drop && p.keys(&a).len() == 1 => {
                    Some(Op::Stop(a, p.workspace.time.into()))
                }
                Some(id) if drop => Some(Op::DropKey(*id)),
                Some(_) => None,
                None => {
                    started.push(a.clone());
                    Some(put(p, a, v.clone()))
                }
            })
            .collect();
        d.apply_ops(ops);
        let p = d.editor.project();
        if p.revision == revision {
            return;
        }
        d.state.motion.open = true;
        if !drop {
            let m = &mut d.state.motion;
            m.retouch = None;
            m.selected = started.iter().filter_map(|a| key_here(p, a)).collect();
            m.reveal = started.into_iter().next();
            m.graph = 0;
        }
    }
    b.context_menu(|ui| {
        if on && ui.button("この項目のキーをすべて消す").clicked() {
            let t = d.editor.project().workspace.time;
            d.apply_ops(
                row.ids
                    .iter()
                    .map(|id| Op::Stop(id.at(row.field.name), t.into()))
                    .collect(),
            );
            ui.close();
        }
        nodes::drive(d, ui, row);
        if row.field.kind == Kind::Object && row.field.name == "position.y" {
            nodes::height(d, ui, row);
        }
    });
}
pub(super) fn panel(d: &mut Doc, ui: &mut Ui) {
    if d.state.motion.auto && d.solo {
        ui.painter().text(
            ui.max_rect().left_top() + vec2(8., 8.),
            Align2::LEFT_TOP,
            "自動記録中",
            FontId::proportional(14.),
            RED,
        );
    }
    d.follow_reel();
    if !d.state.motion.open || d.solo {
        return;
    }
    let height = if d.state.motion.beats {
        244.
    } else if d.state.motion.view.open {
        230.
    } else if d.state.motion.graph > 0 {
        220.
    } else {
        168.
    };
    let height = if d.state.motion.graph == 0 && bands::prepare(d).is_some() {
        height + 48.
    } else {
        height
    };
    let delay = nodes::delay_node(d);
    let height = if delay.is_some() {
        height + 27.
    } else {
        height
    };
    let strips = usize::from(d.reel().is_some()) + usize::from(d.has_cuts());
    let height = height + strips as f32 * 31.;
    let height = if d.state.motion.graph == 0 && markers::shown(d) {
        height + 27.
    } else {
        height
    };
    // 絵が見えなくなるほどは広げない。
    let most = (ui.available_height() * 0.6 - height).max(0.);
    let height = height + d.state.motion.view.tall.clamp(0., most);
    let panel = Panel::bottom("motion")
        .resizable(false)
        .exact_size(height)
        .frame(Frame::new().fill(PAPER).inner_margin(6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4., 3.);
            ui.spacing_mut().interact_size.y = 24.;
            ui.spacing_mut().button_padding = vec2(6., 2.);
            ui.horizontal(|ui| {
                for (name, binding, key) in [
                    ("初め", "start", Some(Key::Home)),
                    ("前のキー", "previous-key", Some(Key::J)),
                    ("←", "previous-frame", Some(Key::ArrowLeft)),
                    (if d.state.playing { "停止" } else { "再生" }, "play", None),
                    ("→", "next-frame", Some(Key::ArrowRight)),
                    ("次のキー", "next-key", Some(Key::K)),
                    ("終わり", "end", Some(Key::End)),
                ] {
                    let hit = ui.allocate_response(vec2(24., 24.), Sense::click());
                    let c = hit.rect.center();
                    let painter = ui.painter();
                    if hit.hovered() {
                        painter.rect_filled(hit.rect, 2, PANEL);
                    }
                    let pen = Stroke::new(1.6, DARK);
                    let dir = if matches!(key, Some(Key::Home | Key::J | Key::ArrowLeft)) {
                        -1.
                    } else {
                        1.
                    };
                    let at = |x: f32, y: f32| c + vec2(dir * x, y);
                    let line = |a, b| {
                        painter.line_segment([a, b], pen);
                    };
                    match key {
                        None if d.state.playing => {
                            for x in [-3., 3.] {
                                line(at(x, -6.), at(x, 6.));
                            }
                        }
                        None => {
                            painter.add(Shape::convex_polygon(
                                vec![at(-4., -7.), at(7., 0.), at(-4., 7.)],
                                DARK,
                                Stroke::NONE,
                            ));
                        }
                        Some(Key::J | Key::K) => {
                            for y in [-5., 5.] {
                                line(at(-8., 0.), at(-3., y));
                                line(at(-3., y), at(2., 0.));
                                line(at(4., y), at(8., 0.));
                            }
                        }
                        _ => {
                            for y in [-6., 6.] {
                                line(at(-4., y), at(3., 0.));
                            }
                            if matches!(key, Some(Key::Home | Key::End)) {
                                line(at(6., -6.), at(6., 6.));
                            }
                        }
                    }
                    let title = match key {
                        Some(Key::ArrowLeft) => "再生位置を前のコマへ",
                        Some(Key::ArrowRight) => "再生位置を次のコマへ",
                        _ => name,
                    };
                    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
                    if hit
                        .on_hover_text(bindings::hint(ui.ctx(), &format!("{title} "), binding))
                        .clicked()
                    {
                        if let Some(k) = key {
                            jump(d, k);
                        } else {
                            play(d);
                        }
                    }
                }
                let p = d.editor.project();
                let f = fps(p);
                let mut t = p.workspace.time;
                if ui
                    .add(crate::ui::widgets::number(
                        "現在の時刻",
                        DragValue::new(&mut t)
                            .speed(1. / f)
                            .fixed_decimals(2)
                            .suffix(" 秒")
                            .clamp_existing_to_range(false)
                            .range(0.0..=duration(p)),
                    ))
                    .changed()
                {
                    seek(d, t)
                }
                let mut frame = (t * f).round() as i64;
                let last = (duration(d.editor.project()) * f - 1e-9).ceil().max(1.) as i64 - 1;
                if ui
                    .add(crate::ui::widgets::number(
                        "現在のコマ",
                        DragValue::new(&mut frame)
                            .range(0..=last)
                            .clamp_existing_to_range(false)
                            .suffix(" コマ"),
                    ))
                    .changed()
                {
                    seek(d, frame as f64 / f);
                }
                ui.separator();
                record_button(&mut d.state.motion, ui, DARK);
                if motion_toggle(ui, &mut d.state.motion.options, "長さと繰り返し") {
                    d.state.motion.view.open = false;
                    d.state.motion.beats = false;
                    d.state.motion.graph = 0;
                }
                if motion_toggle(ui, &mut d.state.motion.view.open, "移動経路") {
                    d.state.motion.options = false;
                    d.state.motion.beats = false;
                    d.state.motion.graph = 0;
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    let m = &mut d.state.motion;
                    for (i, name) in GRAPHS.into_iter().enumerate() {
                        let active = m.graph == i;
                        let text = RichText::new(name).color(if active { WHITE } else { DARK });
                        let button = Button::new(text)
                            .corner_radius(0)
                            .stroke(Stroke::NONE)
                            .fill(if active { DARK } else { PANEL });
                        if ui.add_sized(vec2(42., 23.), button).clicked() {
                            graph(m, i);
                        }
                    }
                });
                d.reel_tools(ui);
            });
            if let Some(node) = delay {
                nodes::delay_band(d, ui, node);
            }
            if d.state.motion.fixed.editing() {
                fixed::tools(d, ui)
            } else if d.state.motion.beats {
                beats::tools(d, ui)
            } else if d.state.motion.view.open {
                path::tools(d, ui)
            } else if d.state.motion.options {
                settings(d, ui)
            } else {
                tools(d, ui)
            }
            draw(d, ui)
        });
    let edge = panel.response.rect;
    let grip = Rect::from_center_size(edge.center_top(), vec2(edge.width(), 8.));
    let drag = ui
        .interact(grip, Id::unique("timeline-height"), Sense::drag())
        .on_hover_and_drag_cursor(CursorIcon::ResizeVertical);
    drag.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, "タイムラインの高さを変える"));
    #[cfg(feature = "replay")]
    crate::ui::replay::mark("タイムラインの高さを変える", &drag);
    if drag.dragged() {
        let view = &mut d.state.motion.view;
        view.tall = (view.tall.clamp(0., most) - drag.drag_delta().y).clamp(0., most);
    }
}
fn motion_toggle(ui: &mut Ui, active: &mut bool, label: &str) -> bool {
    crate::ui::widgets::switch(ui, active, label).clicked()
}

fn settings(d: &mut Doc, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let p = d.editor.project();
        let mut len = duration(p);
        let mut f = fps(p);
        let stage = p.selected_stage();
        ui.label("長さ");
        if ui
            .push_id("duration", |ui| {
                registry::draft(
                    ui,
                    &mut len,
                    |ui, value| {
                        let response = ui.add(crate::ui::widgets::number(
                            "長さ",
                            DragValue::new(value)
                                .clamp_existing_to_range(false)
                                .range(0.01..=86400.)
                                .speed(0.1)
                                .suffix(" 秒"),
                        ));
                        if d.state.motion.requested == Some("duration") {
                            response.request_focus();
                            d.state.motion.requested = None;
                        }
                        response
                    },
                    false,
                )
            })
            .inner
        {
            d.apply_ops(vec![Op::Set(stage.at("duration"), Value::Time(len.into()))]);
            d.state.motion.anchor = None;
        }
        if ui
            .push_id("fps", |ui| {
                registry::draft(
                    ui,
                    &mut f,
                    |ui, value| {
                        let response = ui.add(crate::ui::widgets::number(
                            "1秒あたりの枚数",
                            DragValue::new(value)
                                .clamp_existing_to_range(false)
                                .range(1.0..=240.)
                                .suffix(" fps"),
                        ));
                        if d.state.motion.requested == Some("fps") {
                            response.request_focus();
                            d.state.motion.requested = None;
                        }
                        response
                    },
                    false,
                )
            })
            .inner
        {
            if let Err(e) = d.editor.set_fps(f.into()) {
                d.error = e.into()
            } else {
                d.state.motion.anchor = None;
                d.changed()
            }
        }
        let mut enabled = d.state.motion.range.is_some();
        let mut range = d.state.motion.range.unwrap_or([0., len]);
        ui.checkbox(&mut enabled, "区間を繰り返す");
        ui.add_enabled_ui(enabled, |ui| {
            let r = ui.add(crate::ui::widgets::number(
                "再生の開始",
                DragValue::new(&mut range[0])
                    .range(0.0..=(len - 0.001))
                    .speed(1. / f)
                    .suffix(" 秒"),
            ));
            if d.state.motion.requested == Some("from") {
                r.request_focus();
                d.state.motion.requested = None;
            }
            ui.label("から");
            let start = range[0];
            let r = ui.add(crate::ui::widgets::number(
                "再生の終了",
                DragValue::new(&mut range[1])
                    .range(start + 0.001..=len)
                    .speed(1. / f)
                    .suffix(" 秒"),
            ));
            if d.state.motion.requested == Some("to") {
                r.request_focus();
                d.state.motion.requested = None;
            }
        });
        let (lo, hi) = bounds(d.editor.project(), &selected(d));
        if ui
            .add_enabled(lo < hi && hi < len, Button::new("選択区間をループ再生"))
            .on_hover_text("最初のキーから最後のキーのコマまで")
            .clicked()
        {
            enabled = true;
            range = [lo, (hi + 1. / f).min(len)];
            seek(d, lo);
        }
        let next = enabled.then_some(range);
        if next != d.state.motion.range {
            d.state.motion.range = next;
            d.state.motion.anchor = None;
        }
    });
}

pub(super) fn target(d: &mut Doc, ui: &mut Ui) {
    let p = d.editor.project();
    let mut ids: Vec<_> = p.layers_in(p.selected_stage()).map(|l| l.uid()).collect();
    for kind in [
        Kind::Object,
        Kind::Camera,
        Kind::Light,
        Kind::Sky,
        Kind::Material,
        Kind::Binding,
        Kind::Effect,
        Kind::EffectUse,
        Kind::Paint,
        Kind::Node,
    ] {
        ids.extend(
            p.items(kind)
                .filter(|x| x.stage.is_none_or(|s| s == p.selected_stage()))
                .map(|x| x.id),
        )
    }
    let current = d.selection();
    let title = |id: theo_core::Id| {
        if let Ok(Value::Text(s)) = p.read_value(&id.at("name"))
            && !s.is_empty()
        {
            return s;
        }
        let kind = match id.0 {
            Kind::Object => "物体",
            Kind::Camera => "カメラ",
            Kind::Light => "光",
            Kind::Sky => "空",
            Kind::Material | Kind::Binding => "材質",
            Kind::Effect | Kind::EffectUse => "効果",
            Kind::Paint => "加筆",
            Kind::Layer => "レイヤー",
            _ => "計算",
        };
        format!("{} {}", kind, id.1)
    };
    let mut next = None;
    let response = ComboBox::from_id_salt("motion-target")
        .width((ui.available_width() - 12.).max(60.))
        .selected_text(if current.len() == 1 {
            title(current[0])
        } else {
            format!("{} 個を選択中", current.len())
        })
        .show_ui(ui, |ui| {
            for id in ids {
                if ui.choice(current.contains(&id), title(id)).clicked() {
                    next = Some(id)
                }
            }
        });
    ui.ctx()
        .accesskit_node_builder(response.response.id, |n| n.set_label("動かす対象"));
    if let Some(id) = next {
        d.select([id])
    }
}

// 道筋の座標で描く球は、通常の再生では作品に重ねない。
fn guide(d: &Doc, painter: &Painter, image: Rect) {
    if !d.state.motion.open {
        return;
    }
    let g = painter.with_clip_rect(painter.clip_rect().intersect(image));
    path::paint(d, &g, image, true);
    d.reel_ghosts(&g, image);
    if d.state.motion.view.open && matches!(d.selection().as_slice(), [id] if id.0 == Kind::Object)
    {
        spheres(d, painter, image);
    }
    path::paint(d, &g, image, false);
}
fn spheres(d: &Doc, painter: &Painter, image: Rect) {
    let p = d.displayed();
    let stage = p.selected_stage();
    let spheres = p.items(Kind::Object).filter(|o| {
        o.stage == Some(stage)
            && matches!(o.values.get("shape"),Some(Value::Choice(s)) if s=="sphere")
    });
    let mut cache = theo_core::Cache::default();
    let mut spheres = spheres.peekable();
    if spheres.peek().is_none() {
        return;
    }
    let Ok(f) = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache) else {
        return;
    };
    let g = painter.with_clip_rect(painter.clip_rect().intersect(image));
    for o in spheres {
        if matches!(
            f.values.get(&o.id.at("visible")).map(|r| &r.value),
            Some(Value::Bool(false))
        ) {
            continue;
        }
        let Some(matrix) = f.transforms.get(&o.id) else {
            continue;
        };
        let unit = image.height() / 8.;
        let side = d.state.motion.view.side;
        let center = image.center()
            + vec2(
                matrix[if side { 2 } else { 0 }][3] as f32,
                -matrix[1][3] as f32,
            ) * unit;
        let size = match f.values.get(&o.id.at("size")).map(|r| &r.value) {
            Some(Value::Vec3(v)) => v[0] as f32,
            _ => 1.,
        };
        let radius =
            unit * size * 0.5 * (matrix[0][0].hypot(matrix[1][0]).hypot(matrix[2][0]) as f32);
        if !radius.is_finite() || radius <= 0. {
            continue;
        }
        g.circle_filled(center, radius, DARK);
        for i in 0..24 {
            let t = i as f32 / 24.;
            g.circle_filled(
                center - vec2(0.32, 0.43) * radius * t,
                radius * (1. - t),
                Color32::from_rgb(
                    (45. + 152. * t) as u8,
                    (77. + 145. * t) as u8,
                    (97. + 143. * t) as u8,
                ),
            );
        }
        g.text(
            image.left_bottom() + vec2(6., -5.),
            Align2::LEFT_BOTTOM,
            if side {
                "位置の目安（横）"
            } else {
                "位置の目安（正面）"
            },
            FontId::proportional(11.),
            DARK,
        );
    }
}

/// いま持っている道具で変える値を先に並べる。
pub(super) fn prepare(rows: &mut Vec<Row>, tool: Option<usize>) {
    rows.retain(|r| r.field.key);
    rows.sort_by_key(|r| match r.field.name {
        "rotation" if tool == Some(1) => 0,
        name if tool == Some(2) && name.starts_with("scale.") => 0,
        // 題字の大きさと色は、置いた直後に変える。
        "size" => 1,
        "color" => 2,
        "position.x" => 3,
        "position.y" => 4,
        "position.z" => 5,
        "rotation" => 6,
        "scale.x" | "scale.y" | "scale.z" => 7,
        "opacity" => 8,
        "accent_color" => 10,
        _ => 9,
    });
}
pub(super) fn image(d: &Doc, ui: &mut Ui, current: &mut Option<theo_core::Id>) -> bool {
    let p = d.editor.project();
    let before = *current;
    let name = |id: theo_core::Id| match p.read_value(&id.at("name")) {
        Ok(Value::Text(s)) if !s.is_empty() => s,
        _ => format!("画像 {}", id.1),
    };
    let response = ComboBox::from_id_salt("image")
        .selected_text(current.map_or_else(|| "なし".into(), name))
        .show_ui(ui, |ui| {
            ui.choose(current, None, "なし");
            for item in p
                .items(Kind::Asset)
                .filter(|a| matches!(a.values.get("type"),Some(Value::Choice(t)) if t=="image"))
            {
                ui.choose(current, Some(item.id), name(item.id));
            }
        });
    ui.ctx()
        .accesskit_node_builder(response.response.id, |n| n.set_label("画像を選ぶ"));
    *current != before
}
pub(super) fn visible(p: &Project, id: u64, base: bool) -> bool {
    let a = theo_core::Id(Kind::Layer, id).at("visible");
    p.keys(&a)
        .iter()
        .rev()
        .find(|k| key_time(p, k) <= p.workspace.time)
        .or_else(|| p.keys(&a).first())
        .map_or(base, |k| matches!(k.value, Value::Bool(true)))
}
pub(super) fn toggle_visibility(d: &mut Doc, id: u64) -> bool {
    let p = d.editor.project();
    let a = theo_core::Id(Kind::Layer, id).at("visible");
    if !d.state.motion.auto && p.keys(&a).is_empty() {
        return false;
    }
    let Ok(l) = p.layer(a.0) else { return false };
    let v = !visible(p, id, l.visible);
    d.apply_ops(puts(p, a, Value::Bool(v)));
    true
}

// 物体をつかんだときも設定欄と同じ順で、現在見えている値を直す。
pub(super) fn transform(d: &mut Doc, ops: Vec<Op>) -> Option<Vec<Op>> {
    let auto = d.state.motion.auto;
    edit_values(d, ops, auto)
}
pub(super) fn driven(p: &Project, a: &Addr) -> bool {
    p.items(Kind::Wire).any(|i| i.address("to").ok() == Some(a))
        || p.items(Kind::Correction).any(|i| {
            i.address("target").ok() == Some(a)
                && p.read_value(&i.id.at("enabled")) == Ok(Value::Bool(true))
        })
}
pub(super) fn edit_values(d: &mut Doc, ops: Vec<Op>, auto: bool) -> Option<Vec<Op>> {
    let p = d.editor.project();
    let mut result = Vec::new();
    let mut trial = None;
    for op in ops {
        let Op::Set(mut a, value) = op else {
            result.push(op);
            continue;
        };
        // 一枚ずつ描いた絵は、どの一枚を動かしても全部で動く。
        if theo_core::reel::POSE.contains(&a.1.as_str())
            && let Ok(l) = p.layer(a.0)
            && let Some(reel) = p.reel_of(l)
        {
            a.0 = reel.uid();
        }
        if driven(p, &a) {
            let e = trial.get_or_insert_with(|| Editor::new(p.clone()));
            let edits = e.edits_at(p.selected_stage(), a, p.workspace.time.into(), value, auto);
            match edits.and_then(|ops| {
                if !ops.is_empty() {
                    e.manual(ops.clone())?;
                }
                Ok(ops)
            }) {
                Ok(ops) => result.extend(ops),
                Err(err) => {
                    d.error = err.into();
                    d.cancel_preview();
                    return None;
                }
            }
        } else if (auto || !p.keys(&a).is_empty()) && lookup(&a).is_ok_and(|f| f.key) {
            match whole(p, auto, &a, &value) {
                Some(ops) => result.extend(ops),
                None => result.extend(puts(p, a, value)),
            }
        } else {
            result.push(Op::Set(a, value));
        }
    }
    Some(result)
}

#[test]
fn hiding_the_timeline_mid_move_keeps_the_key_and_unplaced_names() {
    let p = Project::new("光".into(), 64, 64).unwrap();
    let addr = p.layers()[0].uid().at("opacity");
    let mut d = Doc::new(crate::ui::tests::root().join("光"), p, false);
    d.apply_ops(vec![Op::PutKey(Point::new(
        0,
        addr.clone(),
        0.0.into(),
        Value::Number(80.),
    ))]);
    let keys = d.editor.project().keys(&addr).to_vec();
    tracks::transform(&mut d, keys, 1., None, false, true, false);
    d.state.motion.beat_name = "沈む".into();
    d.state.motion.pose_name = "伸び".into();
    close_timeline(&mut d);
    assert_eq!(d.editor.project().keys(&addr)[0].time.seconds(), 1.);
    let mut layout = serde_json::json!({});
    save(&d, &mut layout);
    let m = State::load(&layout);
    assert_eq!(m.beat_name, "沈む");
    assert_eq!(m.pose_name, "伸び");
    d.history(true);
    assert_eq!(d.editor.project().keys(&addr)[0].time.seconds(), 0.);
}
