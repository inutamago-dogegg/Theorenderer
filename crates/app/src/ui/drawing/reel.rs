//! 一枚ずつ描いて動かす。絵はそれぞれのレイヤーに持ち、一覧では一つの行にまとめる。
use super::*;
use crate::ui::motion;
use theo_core::{Edit, Id, Tiles, Time};

pub(in crate::ui) const NEXT: &str = "次の絵を描く";
pub(in crate::ui) const COPY: &str = "写して次の絵へ";

/// 初めの一枚を見せるコマ数。毎秒10枚ほどで、手描きの動きに見える。
fn step(fps: f64) -> i64 {
    (fps / 10.).round().max(1.) as i64
}
fn frame(seconds: f64, fps: f64) -> i64 {
    (seconds * fps).round() as i64
}
fn at(frame: i64, fps: f64) -> Value {
    // 毎秒の枚数が整数なら、端数を持たない時刻で残す。
    let whole = fps.fract() == 0.;
    Value::Time(
        whole
            .then(|| Time::fraction(frame, fps as u64).ok())
            .flatten()
            .unwrap_or_else(|| (frame as f64 / fps).into()),
    )
}
fn fps(p: &theo_core::Project) -> f64 {
    p.fps.map_or(30., |t| t.seconds())
}
/// 絵の番号、レイヤー、見せる区間のコマ。
struct Picture {
    id: Id,
    from: i64,
    to: i64,
}
fn pictures(p: &theo_core::Project, reel: Id) -> Vec<Picture> {
    let f = fps(p);
    p.pictures(reel)
        .into_iter()
        .filter_map(|l| {
            let [a, b] = l.exposure()?;
            Some(Picture {
                id: l.uid(),
                from: frame(a, f),
                to: frame(b, f),
            })
        })
        .collect()
}
/// 重なりの順。動く絵と中の絵は離さない。
fn order(p: &theo_core::Project, src: usize, dest: usize) -> Vec<Id> {
    let layers = p.layers();
    let unit = |l: &Layer| p.reel_of(l).map_or(l.uid(), Layer::uid);
    let moved = unit(&layers[src]);
    let mut ids: Vec<Id> = layers.iter().map(Layer::uid).collect();
    let id = ids.remove(src);
    ids.insert(dest.min(ids.len()), id);
    let mut units: Vec<Id> = vec![];
    for id in ids {
        let l = p.layer(id).unwrap();
        // 中の絵の間に落とした物は、動く絵の下に入る。
        let key = unit(l);
        if key != id && key == moved {
            continue;
        }
        if !units.contains(&key) {
            units.push(key);
        } else if key == id && key != moved {
            // 組そのものの行で、位置が決まる。
            let first = units.iter().position(|&u| u == key).unwrap();
            units.remove(first);
            units.push(key);
        }
    }
    units
        .into_iter()
        .flat_map(|u| {
            let reel = p.layer(u).is_ok_and(Layer::is_reel);
            layers
                .iter()
                .filter(move |l| reel && l.parent == Some(u))
                .map(Layer::uid)
                .chain([u])
        })
        .collect()
}

impl Doc {
    /// 選んでいる動く絵。中の絵を選んでいる時も、その全体を返す。
    pub(in crate::ui) fn reel(&self) -> Option<Id> {
        let p = self.editor.project();
        let l = p.layers().get(self.selected_index())?;
        if l.is_reel() {
            return Some(l.uid());
        }
        p.reel_of(l).map(Layer::uid)
    }
    /// レイヤーの一覧や項目の操作は、一枚ではなく動く絵の全体に効かせる。
    pub(in crate::ui) fn whole<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.editor.project().workspace.selected;
        let Some(reel) = self.reel().filter(|r| r.1 != old) else {
            return act(self);
        };
        self.editor.workspace().selected = reel.1;
        let result = act(self);
        if self.editor.project().workspace.selected == reel.1
            && self
                .editor
                .project()
                .layer(Id(Kind::Layer, old))
                .is_ok_and(|l| l.parent == Some(reel))
        {
            self.editor.workspace().selected = old;
        }
        result
    }
    /// 今のコマに出ている絵を、描く相手にする。
    pub(in crate::ui) fn follow_reel(&mut self) {
        if self.state.playing || self.painting {
            return;
        }
        let Some(reel) = self.reel() else { return };
        let p = self.editor.project();
        let selected = p.workspace.selected;
        let now = p.workspace.time;
        let shown = p.pictures(reel).into_iter().find(|l| p.shown_at(l, now));
        if let Some(id) = shown.map(|l| l.id).filter(|&id| id != selected) {
            self.editor.workspace().selected = id;
            self.state.drawing.selected = None;
            self.state.drawing.also_selected.clear();
            self.refresh = true;
        }
    }
    pub(in crate::ui) fn can_draw_next(&self) -> bool {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        self.screen_id() == "canvas"
            && self.state.selection.is_empty()
            && (self.reel().is_some()
                || matches!(l.content, Content::Raster | Content::Vector(_))
                    && l.exposure().is_none()
                    && l.dot_size(p.size()).is_none()
                    && !l.values.contains_key("text")
                    && !l.values.contains_key("follow")
                    && !l.is_gradient())
    }
    pub(in crate::ui) fn draw_next(&mut self, copy: bool) {
        self.finish_stroke();
        self.commit_opacity();
        self.state.playing = false;
        self.follow_reel();
        if !self.can_draw_next() {
            return;
        }
        let p = self.editor.project();
        let f = fps(p);
        let i = self.selected_index();
        let current = &p.layers()[i];
        let id = p.next_id(Kind::Layer);
        let mut ops = vec![];
        let (reel, new, from, to, count) = if let Some(reel) = self.reel() {
            let all = pictures(p, reel);
            let Some(now) = all.iter().find(|x| x.id == current.uid()) else {
                return;
            };
            let length = now.to - now.from;
            for later in all.iter().filter(|x| x.from >= now.to) {
                ops.push(Op::Set(later.id.at("start"), at(later.from + length, f)));
                ops.push(Op::Set(later.id.at("end"), at(later.to + length, f)));
            }
            (reel, id, now.to, now.to + length, all.len())
        } else {
            let reel = id;
            let mut folder =
                Layer::screen(reel.1, current.stage, current.name.clone(), Content::Folder);
            folder.parent = current.parent;
            folder
                .values
                .insert("reel".into(), Value::Choice("repeat".into()));
            // 付けてあった動きと置き場所は、全部の絵で一緒に動くように組へ移す。
            for name in theo_core::reel::POSE {
                if let Some(v) = current.values.get(name) {
                    folder.values.insert(name.into(), v.clone());
                }
            }
            folder.opacity = current.opacity;
            if let Some(v) = current.values.get("opacity") {
                folder.values.insert("opacity".into(), v.clone());
            }
            let uid = current.uid();
            ops.push(Op::Layer(Box::new(folder), i + 1));
            for name in theo_core::reel::POSE.into_iter().chain(["opacity"]) {
                for k in p.keys(&uid.at(name)) {
                    let mut key = k.clone();
                    ops.push(Op::DropKey(key.id));
                    key.id = 0;
                    key.target = reel;
                    ops.push(Op::PutKey(key));
                }
            }
            for (name, value) in [
                ("parent", Value::Ref(Some(reel))),
                ("opacity", Value::Number(255.)),
                ("start", at(0, f)),
                ("end", at(step(f), f)),
            ] {
                ops.push(Op::Set(uid.at(name), value));
            }
            if !current.values.contains_key("pivot.rotation") {
                ops.push(Op::Set(uid.at("pivot.rotation"), Value::Number(0.)));
            }
            (reel, Id(Kind::Layer, id.1 + 1), step(f), 2 * step(f), 1)
        };
        let vector = matches!(current.content, Content::Vector(_));
        let mut layer = if copy {
            let mut l = current.clone();
            l.clear_pixels();
            l.id = new.1;
            l
        } else {
            let mut l = Layer::screen(
                new.1,
                current.stage,
                String::new(),
                if vector {
                    Content::Vector(vec![])
                } else {
                    Content::Raster
                },
            );
            l.blend = current.blend;
            for name in ["pivot.x", "pivot.y", "pivot.rotation"] {
                if let Some(v) = current.values.get(name) {
                    l.values.insert(name.into(), v.clone());
                }
            }
            l
        };
        layer.name = format!("{}枚目", count + 1);
        layer.parent = Some(reel);
        layer.opacity = 255;
        layer.values.remove("opacity");
        layer
            .values
            .entry("pivot.rotation".into())
            .or_insert(Value::Number(0.));
        layer.values.insert("start".into(), at(from, f));
        layer.values.insert("end".into(), at(to, f));
        let tiles: Tiles = if copy && !vector {
            current.tiles().clone()
        } else {
            Tiles::new()
        };
        ops.push(Op::Layer(Box::new(layer), i + 1));
        if !tiles.is_empty() {
            ops.push(Op::PatchTiles(new, tiles));
        }
        let rev = p.revision;
        self.apply_ops(ops);
        if self.editor.project().revision == rev {
            return;
        }
        self.show_picture(reel, new);
        if self.state.drawing.mode == "選択" {
            self.tool(Key::B);
        }
    }
    /// 筆で描いた一枚に形を引いた時は、同じ絵に描き入れる。
    pub(super) fn ink_picture(&mut self, shape: Layer) {
        let Content::Vector(lines) = &shape.content else {
            return;
        };
        let p = self.editor.project();
        let (w, h) = p.size();
        let l = &p.layers()[self.selected_index()];
        let mut tiles = Tiles::new();
        for (n, &[r, g, b, a]) in geo::raster(lines, w, h).iter().enumerate() {
            if a == 0 {
                continue;
            }
            let (x, y) = (n as u32 % w, n as u32 / w);
            let side = theo_core::SIDE;
            let key = (u64::from(y / side) << 32) | u64::from(x / side);
            let tile = tiles.entry(key).or_insert_with(|| {
                l.tiles()
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| Arc::new(vec![[0; 4]; (side * side) as usize]))
            });
            let under = &mut Arc::make_mut(tile)[((y % side) * side + x % side) as usize];
            let (top, below) = (f32::from(a) / 255., f32::from(under[3]) / 255.);
            let alpha = top + below * (1. - top);
            for (c, new) in under.iter_mut().zip([r, g, b]) {
                *c = ((f32::from(new) * top + f32::from(*c) * below * (1. - top)) / alpha).round()
                    as u8;
            }
            under[3] = (alpha * 255.).round() as u8;
        }
        if !tiles.is_empty() {
            let id = l.uid();
            self.apply_ops(vec![Op::PatchTiles(id, tiles)]);
        }
    }
    /// 今の回の中で、その絵の始まりへ移る。
    fn show_picture(&mut self, reel: Id, picture: Id) {
        let p = self.editor.project();
        let f = fps(p);
        let Ok(folder) = p.layer(reel) else { return };
        let Some(x) = pictures(p, reel).into_iter().find(|x| x.id == picture) else {
            return;
        };
        let now = p.workspace.time;
        let round = now - p.reel_time(folder, now);
        let mut t = frame(round, f) + x.from;
        if t < 0 || t as f64 / f >= motion::duration(p) - 1e-6 {
            t = x.from;
        }
        self.state.playing = false;
        self.editor.workspace().selected = picture.1;
        motion::seek(self, t as f64 / f);
        self.follow_reel();
    }
    fn set_length(&mut self, reel: Id, picture: Id, length: i64) {
        let p = self.editor.project();
        let f = fps(p);
        let all = pictures(p, reel);
        let Some(x) = all.iter().find(|x| x.id == picture) else {
            return;
        };
        let delta = length.max(1) - (x.to - x.from);
        if delta == 0 {
            return;
        }
        let mut ops = vec![Op::Set(x.id.at("end"), at(x.to + delta, f))];
        for later in all.iter().filter(|y| y.from >= x.to) {
            ops.push(Op::Set(later.id.at("start"), at(later.from + delta, f)));
            ops.push(Op::Set(later.id.at("end"), at(later.to + delta, f)));
        }
        self.apply_ops(ops);
        self.show_picture(reel, picture);
    }
    fn drop_picture(&mut self, reel: Id, picture: Id) {
        let p = self.editor.project();
        let f = fps(p);
        let all = pictures(p, reel);
        let Some(n) = all.iter().position(|x| x.id == picture) else {
            return;
        };
        if all.len() < 2 {
            return;
        }
        let (x, next) = (&all[n], all[if n == 0 { 1 } else { n - 1 }].id);
        let mut ops = vec![];
        for later in all.iter().filter(|y| y.from >= x.to) {
            let d = x.to - x.from;
            ops.push(Op::Set(later.id.at("start"), at(later.from - d, f)));
            ops.push(Op::Set(later.id.at("end"), at(later.to - d, f)));
        }
        ops.push(Op::Remove(picture));
        self.editor.workspace().selected = next.1;
        self.apply_ops(ops);
        self.show_picture(reel, next);
    }
    /// 一覧での削除、並べ替え、複製を、中の絵ごと行う。
    pub(in crate::ui) fn edit_reel(&mut self, edit: &Edit) -> bool {
        let p = self.editor.project();
        match edit {
            Edit::Delete => {
                let Some(reel) = self.reel() else {
                    return false;
                };
                let gone: Vec<Id> = p
                    .layers()
                    .iter()
                    .filter(|l| l.parent == Some(reel))
                    .map(Layer::uid)
                    .chain([reel])
                    .collect();
                let first = p.layers().iter().position(|l| gone.contains(&l.uid()));
                let left: Vec<_> = p
                    .layers()
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| !gone.contains(&l.uid()))
                    .collect();
                let stage = p.selected_stage();
                let next = left
                    .iter()
                    .rev()
                    .find(|(i, l)| Some(*i) < first && l.stage == stage)
                    .or_else(|| left.iter().find(|(_, l)| l.stage == stage))
                    .map(|(_, l)| l.id);
                let mut ops: Vec<_> = p
                    .motion_keys()
                    .iter()
                    .filter(|k| gone.contains(&k.target))
                    .map(|k| Op::DropKey(k.id))
                    .collect();
                let next = next.unwrap_or_else(|| {
                    // 最後の一枚でも消せるように、白紙のレイヤーを残す。
                    let id = p.next_id(Kind::Layer).1;
                    ops.push(Op::Layer(
                        Box::new(Layer::screen(
                            id,
                            stage,
                            "レイヤー1".into(),
                            Content::Raster,
                        )),
                        0,
                    ));
                    id
                });
                ops.extend(gone.into_iter().map(Op::Remove));
                self.apply_ops(ops);
                if self.editor.project().layer(Id(Kind::Layer, next)).is_ok() {
                    self.select([Id(Kind::Layer, next)]);
                }
                true
            }
            Edit::Move(dest) if p.layers().iter().any(Layer::is_reel) => {
                let next = order(p, self.selected_index(), *dest);
                let mut now: Vec<Id> = p.layers().iter().map(Layer::uid).collect();
                let mut ops = vec![];
                for (n, id) in next.into_iter().enumerate() {
                    if now[n] != id {
                        let from = now.iter().position(|&x| x == id).unwrap();
                        now.remove(from);
                        now.insert(n, id);
                        ops.push(Op::Move(id, p.layer(id).unwrap().parent, n as i64));
                    }
                }
                if !ops.is_empty() {
                    self.apply_ops(ops);
                }
                true
            }
            _ => false,
        }
    }
    pub(in crate::ui) fn duplicate_reel(&mut self) -> bool {
        let Some(reel) = self.reel() else {
            return false;
        };
        let p = self.editor.project();
        let first = p.next_id(Kind::Layer).1;
        let members: Vec<_> = p
            .layers()
            .iter()
            .enumerate()
            .filter(|(_, l)| l.uid() == reel || l.parent == Some(reel))
            .collect();
        let top = members.last().unwrap().0 + 1;
        // 組を先に置く。中の絵は、その下へ順に入る。番号も置く順に付ける。
        let mut sorted: Vec<_> = members.iter().map(|(_, l)| *l).collect();
        sorted.sort_by_key(|l| l.uid() != reel);
        let new = |id: Id| {
            let n = sorted.iter().position(|l| l.uid() == id).unwrap();
            Id(Kind::Layer, first + n as u64)
        };
        let folder = new(reel);
        let mut ops = vec![];
        let mut n = 0;
        for &l in &sorted {
            let mut copy = l.clone();
            copy.clear_pixels();
            copy.id = new(l.uid()).1;
            if l.uid() == reel {
                copy.name.push_str(" コピー");
                ops.push(Op::Layer(Box::new(copy), top));
            } else {
                copy.parent = Some(folder);
                let id = copy.uid();
                ops.push(Op::Layer(Box::new(copy), top + n));
                n += 1;
                if l.content == Content::Raster && !l.tiles().is_empty() {
                    ops.push(Op::PatchTiles(id, l.tiles().clone()));
                }
            }
        }
        for k in p.motion_keys().iter().filter(|k| k.target == reel) {
            let mut key = k.clone();
            key.id = 0;
            key.target = folder;
            ops.push(Op::PutKey(key));
        }
        self.apply_ops(ops);
        if self.editor.project().layer(folder).is_ok() {
            self.select([folder]);
        }
        true
    }
    /// 時間の欄の道具。一枚目を描いた後と、絵が並んだ後で出る物が変わる。
    pub(in crate::ui) fn reel_tools(&mut self, ui: &mut Ui) {
        if !self.can_draw_next() {
            return;
        }
        ui.separator();
        for (label, copy) in [(NEXT, false), (COPY, true)] {
            let button = ui.button(label);
            #[cfg(feature = "replay")]
            crate::ui::replay::mark(label, &button);
            if button.clicked() {
                self.draw_next(copy);
            }
        }
        let Some(reel) = self.reel() else { return };
        let p = self.editor.project();
        let picture = Id(Kind::Layer, p.workspace.selected);
        let all = pictures(p, reel);
        let Some(x) = all.iter().find(|x| x.id == picture) else {
            return;
        };
        let mut length = x.to - x.from;
        if ui
            .add(crate::ui::widgets::number(
                "この絵を見せるコマ数",
                DragValue::new(&mut length).range(1..=9999).suffix("コマ"),
            ))
            .on_hover_text("この絵を見せるコマ数")
            .changed()
        {
            self.set_length(reel, picture, length);
        }
        if all.len() > 1 && ui.button("この絵を消す").clicked() {
            self.drop_picture(reel, picture);
        }
        let mut repeat = !matches!(
            self.editor.project().layer(reel).ok().and_then(|l| l.values.get("reel")),
            Some(Value::Choice(s)) if s == "once"
        );
        if ui.checkbox(&mut repeat, "繰り返す").changed() {
            self.apply_ops(vec![Op::Set(
                reel.at("reel"),
                Value::Choice(if repeat { "repeat" } else { "once" }.into()),
            )]);
        }
    }
    /// 絵を見せる長さを、目盛りに合わせて一つの帯に並べる。
    pub(in crate::ui) fn reel_strip(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        body: Rect,
        origin: f32,
        px: f32,
    ) {
        let Some(reel) = self.reel() else { return };
        let p = self.editor.project();
        let f = fps(p);
        let Ok(folder) = p.layer(reel) else { return };
        let all = pictures(p, reel);
        let selected = p.workspace.selected;
        let whole = p.reel_length(reel);
        if whole <= 0. {
            return;
        }
        let now = p.workspace.time;
        let round = ((now - p.reel_time(folder, now)) * f).round() / f;
        let last = motion::duration(p);
        let once = matches!(folder.values.get("reel"), Some(Value::Choice(s)) if s == "once");
        let x = |t: f64| origin + t as f32 * px;
        ui.painter_at(Rect::from_min_max(r.min, pos2(body.left(), r.bottom())))
            .text(
                r.left_center(),
                Align2::LEFT_CENTER,
                &folder.name,
                FontId::proportional(13.),
                DARK,
            );
        let g = ui.painter_at(body);
        // 今の回を濃く、繰り返しの分を薄く描く。
        if !once {
            let count = (last / whole).ceil().min(2000.) as i64;
            for n in 0..count {
                let start = n as f64 * whole;
                if (start - round).abs() < 1e-6 || whole * f64::from(px) < 3. {
                    continue;
                }
                for y in &all {
                    let block = Rect::from_min_max(
                        pos2(x(start + y.from as f64 / f), r.top() + 6.),
                        pos2(x((start + y.to as f64 / f).min(last)), r.bottom() - 6.),
                    );
                    if block.width() > 1. && block.intersects(body) {
                        g.rect_filled(block.shrink2(vec2(0.5, 0.)), 2, Color32::from_gray(190));
                    }
                }
            }
        }
        let mut chosen = None;
        let mut resized = None;
        for (n, y) in all.iter().enumerate() {
            let block = Rect::from_min_max(
                pos2(x(round + y.from as f64 / f), r.top() + 2.),
                pos2(x(round + y.to as f64 / f), r.bottom() - 2.),
            );
            let on = y.id.1 == selected;
            g.rect_filled(block.shrink2(vec2(0.5, 0.)), 2, if on { RED } else { DARK });
            if block.width() > 12. {
                g.text(
                    block.center(),
                    Align2::CENTER_CENTER,
                    n + 1,
                    FontId::proportional(12.),
                    WHITE,
                );
            }
            let hit = ui.interact(
                block.intersect(body),
                ui.scope_id().with(("picture", y.id.1)),
                Sense::click(),
            );
            hit.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("{}枚目の絵へ移る", n + 1))
            });
            if hit.clicked() {
                chosen = Some(y.id);
            }
            let edge = Rect::from_center_size(
                pos2(block.right() - 2., block.center().y),
                vec2((block.width() * 0.5).clamp(4., 9.), block.height()),
            );
            let grip = ui
                .interact(
                    edge.intersect(body),
                    ui.scope_id().with(("picture-end", y.id.1)),
                    Sense::drag(),
                )
                .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
            if let Some(pos) = grip.interact_pointer_pos()
                && (grip.dragged() || grip.drag_stopped())
            {
                let to = ((f64::from(pos.x - origin) / f64::from(px) - round) * f).round() as i64;
                let to = to.max(y.from + 1);
                g.vline(x(round + to as f64 / f), r.y_range(), Stroke::new(2., RED));
                if grip.drag_stopped() {
                    resized = Some((y.id, to - y.from));
                }
            }
        }
        g.vline(x(now), r.y_range(), Stroke::new(1., RED));
        if let Some((id, length)) = resized {
            self.set_length(reel, id, length);
        } else if let Some(id) = chosen {
            self.show_picture(reel, id);
        }
    }
    /// 描く間、前の絵を青く、次の絵を金色で薄く透かす。
    pub(in crate::ui) fn reel_ghosts(&self, g: &Painter, image: Rect) {
        if self.state.playing || !self.state.motion.open || self.state.drawing.mode == "選択" {
            return;
        }
        let Some(reel) = self.reel() else { return };
        let p = self.editor.project();
        let all = p.pictures(reel);
        let Some(n) = all.iter().position(|l| l.id == p.workspace.selected) else {
            return;
        };
        let count = all.len();
        let repeat = !matches!(
            p.layer(reel).ok().and_then(|l| l.values.get("reel")),
            Some(Value::Choice(s)) if s == "once"
        );
        let mut near = vec![];
        if n > 0 || repeat && count > 2 {
            near.push((all[(n + count - 1) % count], motion::path::BLUE));
        }
        if n + 1 < count {
            near.push((all[n + 1], motion::path::GOLD));
        }
        let mut cache = theo_core::Cache::default();
        let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
        else {
            return;
        };
        let (w, h) = p.size();
        for (l, color) in near {
            let pose = geo::placed(l, Some(f), (w, h));
            let to = |x: f64, y: f64| {
                let [x, y] = pose.screen([x, y]);
                image.min
                    + vec2(
                        x as f32 / w as f32 * image.width(),
                        y as f32 / h as f32 * image.height(),
                    )
            };
            let tint = color.gamma_multiply(0.35);
            for line in vector(l).into_iter().flatten() {
                let points = geo::flatten(line)
                    .iter()
                    .map(|p| to(p.xy[0], p.xy[1]))
                    .collect();
                let width =
                    line.points.first().map_or(0., |p| p.width) as f32 * image.width() / w as f32;
                let stroke = Stroke::new(width.max(1.), tint);
                g.add(if line.closed {
                    Shape::closed_line(points, stroke)
                } else {
                    Shape::line(points, stroke)
                });
            }
            let side = theo_core::SIDE;
            for (&key, data) in l.tiles() {
                let (x, y) = (
                    f64::from(key as u32 * side),
                    f64::from((key >> 32) as u32 * side),
                );
                let far = f64::from(side);
                let cache = eframe::egui::Id::unique(("前後の絵", l.id, key));
                let stored = g
                    .ctx()
                    .data_mut(|m| m.get_temp::<(Arc<Vec<[u8; 4]>>, TextureHandle)>(cache));
                let texture = match stored {
                    Some((old, texture)) if Arc::ptr_eq(&old, data) => texture,
                    _ => {
                        let texture = g.ctx().load_texture(
                            "前後の絵",
                            // 色は形だけを見せるので、濃さだけを使う。
                            ColorImage::new(
                                [side as usize; 2],
                                data.iter()
                                    .map(|c| Color32::from_white_alpha(c[3]))
                                    .collect(),
                            ),
                            TextureOptions::LINEAR,
                        );
                        g.ctx()
                            .data_mut(|m| m.insert_temp(cache, (data.clone(), texture.clone())));
                        texture
                    }
                };
                let mut mesh = Mesh::with_texture(texture.id());
                for (u, v) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                    mesh.vertices.push(eframe::egui::epaint::Vertex {
                        pos: to(x + u * far, y + v * far),
                        uv: pos2(u as f32, v as f32),
                        color: tint,
                    });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3]);
                g.add(Shape::mesh(mesh));
            }
        }
    }
}
