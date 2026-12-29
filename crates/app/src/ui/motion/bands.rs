use super::*;
use render::scene::{BoneMatch, inspect_motion};
use std::{collections::HashMap, io::Read};
use theo_core::{
    Id as Obj,
    motion_mix::{self, ALL_BONES, Clip, Mix},
};

#[derive(Default)]
pub(super) struct State {
    target: Option<(Obj, u64)>,
    sources: HashMap<Option<Obj>, Arc<BoneMatch>>,
    selected: usize,
    drag: Option<Pull>,
    audition: Option<(Option<Obj>, usize, f64, Rect)>,
    display: Option<Project>,
}

struct Pull {
    index: usize,
    from: Pos2,
    before: Mix,
    edit: EditBand,
}

#[derive(Clone, Copy)]
enum EditBand {
    Move,
    Edge(bool, bool),
    Strength,
}

fn bytes(file: &storage::AssetFile) -> Option<Vec<u8>> {
    if file.bytes() > 64 << 20 {
        return None;
    }
    let mut data = Vec::new();
    file.open_verified()
        .ok()?
        .take((64 << 20) + 1)
        .read_to_end(&mut data)
        .ok()?;
    Some(data)
}

fn model(p: &Project, id: Obj) -> Option<&storage::AssetFile> {
    let Value::Ref(Some(asset)) = p.item(id).ok()?.values.get("model")? else {
        return None;
    };
    p.asset_file(*asset).ok()
}

fn load(p: &Project, id: Obj) -> Option<State> {
    let target = bytes(model(p, id)?)?;
    let mut state = State {
        target: Some((id, p.revision)),
        ..Default::default()
    };
    state
        .sources
        .insert(None, Arc::new(inspect_motion(&target, None).ok()?));
    if let Some(mix) = motion_mix::read(p.item(id).ok()?).ok()? {
        for src in mix.0.iter().filter_map(|c| c.source) {
            if state.sources.contains_key(&Some(src)) {
                continue;
            }
            let data = bytes(p.asset_file(src).ok()?)?;
            state.sources.insert(
                Some(src),
                Arc::new(inspect_motion(&target, Some(&data)).ok()?),
            );
        }
    }
    Some(state)
}

pub(in crate::ui) fn prepare(d: &mut Doc) -> Option<Obj> {
    let [id] = *d.selection().as_slice() else {
        return None;
    };
    let p = d.editor.project();
    model(p, id)?;
    let s = &mut d.state.motion.bands;
    if s.target != Some((id, p.revision)) {
        let selected = if s.target.is_some_and(|t| t.0 == id) {
            s.selected
        } else {
            0
        };
        *s = load(p, id).unwrap_or_else(|| State {
            target: Some((id, p.revision)),
            ..Default::default()
        });
        s.selected = selected;
    }
    (!s.sources.is_empty()).then_some(id)
}

fn clip(source: Option<Obj>, index: usize, start: f64, length: f32, above: bool) -> Clip {
    Clip {
        source,
        index,
        start,
        length: length.into(),
        speed: 1.,
        repeat: false,
        blend: true,
        overlay: above.then_some((ALL_BONES, 1.)),
    }
}

fn current(d: &Doc, id: Obj) -> Mix {
    existing(d.editor.project(), id, &d.state.motion.bands)
}
fn existing(p: &Project, id: Obj, state: &State) -> Mix {
    let item = p.item(id).unwrap();
    if let Ok(Some(mix)) = motion_mix::read(item) {
        return mix;
    }
    let number = |key: &str| {
        item.values
            .get(key)
            .and_then(|v| v.number().ok())
            .unwrap_or(0.)
    };
    let index = number("motionClip").round() as usize;
    let mut mix = Mix::default();
    if let Some((_, len)) = state.sources[&None].clips.get(index)
        && *len > 0.
    {
        mix.0.push(clip(
            None,
            index,
            number("motionStart").max(0.),
            *len,
            false,
        ));
    }
    mix
}

pub(in crate::ui) fn transfer(
    p: &Project,
    id: Obj,
    next: Obj,
    ops: &[Op],
) -> Option<(Mix, Vec<String>)> {
    let old = p.item(id).ok()?.link("model")?;
    if old == next {
        return None;
    }
    let state = load(p, id)?;
    let mut mix = existing(p, id, &state);
    if mix.0.is_empty() {
        return None;
    }
    let file = p.asset_file(next).ok().or_else(|| {
        ops.iter().find_map(|op| match op {
            Op::Imported(item, file) if item.id == next => Some(file),
            _ => None,
        })
    })?;
    let target = bytes(file)?;
    let source = bytes(model(p, id)?)?;
    let report = inspect_motion(&target, Some(&source)).ok()?;
    let mut missing = Vec::new();
    mix.0.retain_mut(|clip| {
        if clip.source.is_none() {
            clip.source = Some(old);
            if let Some((_, names)) = report.animated.get(clip.index) {
                missing.extend(names.iter().cloned());
            }
        }
        if let Some((bone, _)) = &mut clip.overlay
            && *bone != ALL_BONES
        {
            let Some((_, mapped)) = report.matched.iter().find(|(from, _)| from == bone) else {
                if let Some((_, name)) = report.source_only.iter().find(|(from, _)| from == bone) {
                    missing.push(name.clone());
                }
                return false;
            };
            *bone = *mapped;
        }
        true
    });
    missing.sort();
    missing.dedup();
    Some((mix, missing))
}

fn commit(d: &mut Doc, id: Obj, mix: Mix, op: Option<Op>) {
    d.state.motion.bands.display = None;
    d.state.motion.bands.audition = None;
    match d.editor.place_motion(id, mix, op) {
        Ok(()) => d.changed(),
        Err(e) => d.error = e.into(),
    }
}

pub(in crate::ui) fn imported(d: &mut Doc, id: Obj, start: f64, above: bool, op: Op) {
    let Op::Imported(item, file) = &op else {
        return;
    };
    let p = d.editor.project();
    let Some(report) = model(p, id)
        .and_then(bytes)
        .zip(bytes(file))
        .and_then(|(a, b)| inspect_motion(&a, Some(&b)).ok())
    else {
        d.error = "動きを読めません。GLBを選び直してください。".into();
        return;
    };
    let Some((index, (_, len))) = report
        .clips
        .iter()
        .enumerate()
        .find(|(i, c)| c.1 > 0. && !report.animated[*i].0.is_empty())
    else {
        d.error = "同じ名前の骨を動かすGLBを選んでください。".into();
        return;
    };
    let Some(state) = load(p, id) else {
        d.error = "動きを読めません。GLBを選び直してください。".into();
        return;
    };
    let mut mix = existing(p, id, &state);
    mix.0.push(clip(Some(item.id), index, start, *len, above));
    d.state.motion.bands.selected = mix.0.len() - 1;
    commit(d, id, mix, Some(op));
}

pub(super) fn preview(d: &Doc) -> Option<&Project> {
    let s = &d.state.motion.bands;
    let (id, rev) = s.target?;
    if d.editor.project().revision != rev || d.selection().as_slice() != [id] {
        return None;
    }
    s.display.as_ref()
}

pub(super) fn tick(d: &mut Doc, ui: &Ui) {
    let target = d.selection();
    let s = &mut d.state.motion.bands;
    if s.target.is_some_and(|(id, _)| target.as_slice() != [id])
        || ui.input(|i| !i.focused || i.key_pressed(Key::Escape))
        || !d.state.motion.open && s.drag.is_some()
    {
        s.drag = None;
        s.audition = None;
        d.refresh |= s.display.take().is_some();
    }
    if let Some((_, _, _, r)) = s.audition
        && !ui.input(|i| {
            i.pointer.hover_pos().is_some_and(|q| r.contains(q)) && !i.pointer.any_down()
        })
    {
        s.audition = None;
        d.refresh |= s.display.take().is_some();
    }
}

#[derive(Clone, Copy)]
struct Choice(Obj, Option<Obj>, usize);

fn add(d: &mut Doc, Choice(id, src, i): Choice, start: f64, above: bool) {
    let s = &d.state.motion.bands;
    let Some(report) = s.sources.get(&src) else {
        return;
    };
    let Some((_, len)) = report.clips.get(i) else {
        return;
    };
    if *len <= 0. || report.animated[i].0.is_empty() {
        return;
    }
    let mut mix = current(d, id);
    mix.0.push(clip(src, i, start, *len, above));
    d.state.motion.bands.selected = mix.0.len() - 1;
    commit(d, id, mix, None);
    d.state.motion.open = true;
}

pub(in crate::ui) fn list(d: &mut Doc, ui: &mut Ui, id: Obj) -> bool {
    if prepare(d) != Some(id) {
        return false;
    }
    let p = d.editor.project();
    let now = p.workspace.time;
    let mixed = motion_mix::read(p.item(id).unwrap())
        .ok()
        .flatten()
        .is_some();
    let mut mix = current(d, id);
    let selected = d
        .state
        .motion
        .bands
        .selected
        .min(mix.0.len().saturating_sub(1));
    let active = mix.0.get(selected);
    let mut sources: Vec<_> = d
        .state
        .motion
        .bands
        .sources
        .iter()
        .map(|(&k, v)| (k, v.clone()))
        .collect();
    sources.sort_by_key(|(k, _)| *k);
    let count: usize = sources.iter().map(|(_, v)| v.clips.len()).sum();
    if count == 0 {
        return mixed;
    }
    let mut choose = None;
    let mut append = None;
    let mut hover = None;
    let mut rows = |ui: &mut Ui| {
        for (src, report) in &sources {
            for (i, (title, len)) in report.clips.iter().enumerate() {
                let key = Choice(id, *src, i);
                let on = active.is_some_and(|c| c.source == *src && c.index == i);
                ui.push_id((*src, i), |ui| {
                    ui.horizontal(|ui| {
                        let ok = *len > 0. && !report.animated[i].0.is_empty();
                        let width = (ui.available_width()
                            - ui.spacing().interact_size.y
                            - ui.spacing().item_spacing.x)
                            .max(1.);
                        let hit = ui
                            .scope(|ui| {
                                ui.set_max_width(width);
                                ui.add_enabled(
                                    ok,
                                    Button::selectable(on, title.as_str())
                                        .wrap()
                                        .sense(Sense::click_and_drag()),
                                )
                            })
                            .inner;
                        hit.dnd_set_drag_payload(key);
                        if hit.hovered() && !ui.input(|i| i.pointer.any_down()) {
                            hover = Some((key, hit.rect, *len))
                        }
                        if hit.clicked() {
                            choose = Some(key)
                        }
                        if ui
                            .add_enabled(ok, Button::new("＋").frame(false))
                            .on_hover_text("今の時刻に足す")
                            .clicked()
                        {
                            append = Some(key)
                        }
                    });
                });
            }
        }
    };
    if count <= 3 {
        ui.label("動き");
        rows(ui);
    } else {
        let title = active
            .and_then(|c| {
                d.state
                    .motion
                    .bands
                    .sources
                    .get(&c.source)?
                    .clips
                    .get(c.index)
            })
            .map_or("動きを選ぶ", |c| c.0.as_str());
        ComboBox::from_id_salt(("motion", id))
            .width(ui.available_width())
            .wrap()
            .selected_text(title)
            .show_ui(ui, rows);
    }
    if let Some(key) = append {
        add(d, key, now, false);
        return true;
    }
    if let Some(Choice(_, src, index)) = choose {
        d.state.motion.open = true;
        d.state.motion.bands.audition = None;
        d.state.motion.bands.display = None;
        if mixed {
            if let Some(c) = mix.0.get_mut(selected) {
                c.source = src;
                c.index = index;
                c.length = d.state.motion.bands.sources[&src].clips[index].1.into();
                c.speed = 1.;
                c.repeat = false;
                commit(d, id, mix, None);
            }
        } else {
            d.apply_ops(vec![
                Op::Set(id.at("motionClip"), Value::Number(index as f64)),
                Op::Set(id.at("motionStart"), Value::Number(now)),
                Op::Set(id.at("motionHold"), Value::Number(-1.)),
            ]);
        }
        if !d.state.playing {
            play(d)
        }
        return mixed;
    }
    if let Some((Choice(_, src, index), rect, len)) = hover {
        let s = &mut d.state.motion.bands;
        let time = ui.input(|i| i.time);
        let begin = s
            .audition
            .filter(|v| v.0 == src && v.1 == index)
            .map_or(time, |v| v.2);
        s.audition = Some((src, index, begin, rect));
        let mut c = clip(src, index, 0., len, false);
        c.repeat = true;
        c.length = 86400.;
        s.display = d
            .editor
            .audition_motion(id, c, (time - begin) % f64::from(len))
            .ok();
        d.refresh = true;
        ui.ctx().request_repaint();
    }
    if let Some(c) = mix.0.get_mut(selected)
        && let Some((bone, _)) = &mut c.overlay
    {
        let report = &d.state.motion.bands.sources[&c.source];
        if c.index >= report.animated.len() {
            return mixed;
        }
        let old = *bone;
        let label = |n: usize| {
            report.bones.get(n).map_or_else(
                || "すべて".to_owned(),
                |(_, name)| {
                    if name.is_empty() {
                        format!("骨 {}", n + 1)
                    } else {
                        name.clone()
                    }
                },
            )
        };
        ComboBox::from_id_salt(("bones", id))
            .width(ui.available_width())
            .selected_text(label(*bone))
            .show_ui(ui, |ui| {
                ui.selectable_value(bone, ALL_BONES, "すべて");
                for &n in &report.animated[c.index].0 {
                    ui.selectable_value(bone, n, label(n));
                }
            });
        if old != *bone {
            commit(d, id, mix, None)
        }
    }
    mixed
}

pub(super) fn draw(d: &mut Doc, ui: &mut Ui, id: Obj, area: Rect, origin: f32, px: f32) {
    let mut mix = current(d, id);
    let body = Rect::from_min_max(area.min + vec2(175., 0.), area.max);
    let x = |t: f64| origin + px * t as f32;
    let time = |q: Pos2| f64::from(((q.x - origin) / px).max(0.));
    let above = |q: Pos2| q.y < area.center().y;
    let zone = ui.interact(body, ui.scope_id().with(("bands", id)), Sense::hover());
    let g = ui.painter_at(body);
    let font = FontId::proportional(12.);
    for (i, title) in ["上に重ねる", "動き"].iter().enumerate() {
        ui.painter().text(
            area.min + vec2(25., 12. + 24. * i as f32),
            Align2::LEFT_CENTER,
            *title,
            font.clone(),
            DARK,
        );
    }
    if let Some(q) = ui.input(|i| i.pointer.latest_pos())
        && body.contains(q)
    {
        if ui.input(|i| i.pointer.primary_released())
            && DragAndDrop::has_payload_of_type::<Choice>(ui.ctx())
            && let Some(key) = DragAndDrop::take_payload::<Choice>(ui.ctx())
            && key.0 == id
        {
            add(d, *key, time(q), above(q));
            return;
        }
        if DragAndDrop::has_payload_of_type::<Choice>(ui.ctx()) {
            g.vline(q.x, body.y_range(), Stroke::new(2., DARK));
        }
    }
    if let Some(q) = ui.input(|i| i.pointer.latest_pos())
        && ui.max_rect().contains(q)
        && ui.is_enabled()
        && !d.export.open
        && !Popup::is_any_open(ui.ctx())
    {
        let mut files = Vec::new();
        ui.input_mut(|i| {
            i.raw.dropped_files.retain(|f| {
                let p = f.path();
                if p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
                {
                    files.push(p.to_owned());
                    false
                } else {
                    true
                }
            })
        });
        for path in files {
            let start = if body.contains(q) {
                time(q)
            } else {
                d.editor.project().workspace.time
            };
            d.import_checked(
                path,
                "glb",
                jobs::Import::Motion(id, start, body.contains(q) && above(q)),
                |_| Ok(()),
            );
        }
    }
    let s = &mut d.state.motion.bands;
    let q = ui.input(|i| i.pointer.interact_pos());
    if let Some(pull) = &s.drag
        && let Some(q) = q
    {
        mix = pull.before.clone();
        let c = &mut mix.0[pull.index];
        let delta = f64::from((q.x - pull.from.x) / px);
        let snap = |edge: f64| markers::snap(d.editor.project(), edge + delta, px) - edge;
        let delta = match pull.edit {
            EditBand::Edge(false, _) => snap(c.start + c.length),
            EditBand::Move => {
                let first = snap(c.start);
                let last = snap(c.start + c.length);
                if (first - delta).abs() < 1e-10 {
                    last
                } else {
                    first
                }
            }
            _ => snap(c.start),
        };
        match pull.edit {
            EditBand::Move => {
                c.start = (c.start + delta).clamp(0., 86400.);
                c.overlay = above(q).then_some(c.overlay.unwrap_or((ALL_BONES, 1.)));
            }
            EditBand::Strength => {
                if let Some((_, weight)) = &mut c.overlay {
                    *weight = (*weight + (pull.from.y - q.y) / 16.).clamp(0., 1.);
                }
            }
            EditBand::Edge(left, alt) => {
                let old = c.length;
                if left {
                    let until = c.start + old;
                    c.start =
                        (c.start + delta).clamp((until - 86400.).max(0.), (until - 0.001).max(0.));
                    c.length = until - c.start;
                } else {
                    c.length = (old + delta).clamp(0.001, 86400.)
                }
                if alt {
                    c.speed = (c.speed * old / c.length).clamp(0.01, 100.)
                } else if let Some((_, len)) = s.sources[&c.source].clips.get(c.index) {
                    c.repeat = c.length * c.speed > f64::from(*len);
                }
            }
        }
        if ui.input(|i| i.pointer.primary_released() || !i.pointer.primary_down()) {
            s.drag = None;
            commit(d, id, mix, None);
            return;
        }
        s.display = d.editor.motion_preview(id, mix.clone(), None).ok();
        d.refresh = true;
    }
    let mut order: Vec<_> = (0..mix.0.len()).collect();
    order.sort_by(|&a, &b| mix.0[a].start.total_cmp(&mix.0[b].start));
    let mut previous = None::<f64>;
    for i in order {
        let c = &mix.0[i];
        let report = &s.sources[&c.source];
        let Some((title, len)) = report.clips.get(c.index) else {
            continue;
        };
        let y = area.top() + if c.overlay.is_some() { 1. } else { 25. };
        let r = Rect::from_min_max(pos2(x(c.start), y), pos2(x(c.start + c.length), y + 22.));
        let overlap = if c.overlay.is_none() {
            previous.replace(c.start + c.length)
        } else {
            None
        };
        let visible = r.intersect(body);
        if !visible.is_positive() {
            continue;
        }
        let hit = ui.interact(visible, zone.id.with(i), Sense::click_and_drag());
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("動きの帯　{title}")));
        let color = if i == s.selected { RED } else { DARK };
        g.rect_filled(r, 2, PANEL);
        g.rect_stroke(r, 2, Stroke::new(1., color), StrokeKind::Inside);
        let ink = g.with_clip_rect(visible);
        if let Some(end) = overlap
            && c.blend
            && end > c.start
        {
            ink.line_segment(
                [r.left_bottom(), pos2(x(end).min(r.right()), r.top())],
                Stroke::new(1.5, DARK),
            );
        }
        if c.repeat {
            let step = (*len * px / c.speed as f32).max(2.);
            let mut seam = r.left() + step * ((visible.left() - r.left()) / step).ceil().max(1.);
            while seam < visible.right() {
                ink.vline(seam, r.bottom() - 6. ..=r.bottom(), Stroke::new(1.5, DARK));
                if seam + step <= seam {
                    break;
                }
                seam += step;
            }
        }
        let line = c.overlay.map(|(_, w)| r.bottom() - 3. - 16. * w);
        if let Some(y) = line {
            ink.hline(r.x_range(), y, Stroke::new(2., color));
        }
        // 強さや重なりの線が通っても、動きの名前を読めるようにする。
        let words = ink.layout_no_wrap(title.to_string(), font.clone(), DARK);
        let at = r.left_center() + vec2(7., -words.size().y / 2.);
        ink.rect_filled(
            Rect::from_min_size(at, words.size()).expand2(vec2(2., 0.)),
            0,
            PANEL,
        );
        ink.galley(at, words, DARK);
        let missing = &report.animated[c.index].1;
        let mark = r.right_center() - vec2(10., 0.);
        if !missing.is_empty() {
            ink.circle_filled(mark, 3., DARK);
        }
        let edge = |q: Pos2| (q.x - r.left()).abs().min((q.x - r.right()).abs()) < 5.;
        let strength = |q: Pos2| line.is_some_and(|y| (y - q.y).abs() < 4.);
        if hit.hovered()
            && let Some(q) = q
        {
            ui.ctx().set_cursor_icon(if edge(q) {
                CursorIcon::ResizeHorizontal
            } else if strength(q) {
                CursorIcon::ResizeVertical
            } else {
                CursorIcon::Grab
            });
            if !missing.is_empty() && mark.distance(q) < 7. {
                hit.clone().on_hover_text(missing.join("\n"));
            }
        }
        if hit.clicked() || hit.drag_started_by(PointerButton::Primary) {
            s.selected = i
        }
        if hit.drag_started_by(PointerButton::Primary)
            && let Some(from) = ui.input(|i| i.pointer.press_origin())
        {
            let edit = if edge(from) {
                EditBand::Edge(from.x < r.center().x, ui.input(|i| i.modifiers.alt))
            } else if strength(from) {
                EditBand::Strength
            } else {
                EditBand::Move
            };
            s.drag = Some(Pull {
                index: i,
                from,
                before: mix.clone(),
                edit,
            });
            ui.ctx().request_repaint();
        }
    }
}
