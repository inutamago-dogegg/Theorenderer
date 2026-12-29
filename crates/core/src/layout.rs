//! 画面の部品。基準の矩形は親の左上から測り、試すたびにそこから計算する。
use super::*;
use crate::validate::ensure;
use std::collections::BTreeSet;

const LIMIT: f64 = 65536.;
const KEY: &str = "screenLayoutV1";
pub type Size = [f64; 2];
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub at: Size,
    pub size: Size,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Pin {
    #[default]
    Auto,
    Start,
    Center,
    End,
    Stretch,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}
impl Align {
    fn offset(self, free: f64) -> f64 {
        match self {
            Self::Start => 0.,
            Self::Center => free / 2.,
            Self::End => free,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Flow {
    #[default]
    Free,
    Row,
    Column,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub flow: Flow,
    pub gap: f64,
    pub align: [Align; 2],
    pub wrap: bool,
    /// 左、上、右、下
    pub padding: [f64; 4],
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: Id,
    pub parent: Option<Id>,
    pub base: Rect,
    pub pins: [Pin; 2],
    pub min: Size,
    pub max: Size,
    pub hug: [bool; 2],
    pub detached: bool,
    // 自由に動かしても、元の画素や線の位置は変えない。
    #[serde(default)]
    pub offset: Size,
    pub group: Option<Group>,
}
impl Part {
    pub fn new(id: Id, parent: Option<Id>, base: Rect) -> Self {
        Self {
            id,
            parent,
            base,
            pins: [Pin::Auto; 2],
            min: [1.; 2],
            max: [LIMIT; 2],
            hug: [false; 2],
            detached: false,
            offset: [0.; 2],
            group: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub canvas: Size,
    pub root: Group,
    pub parts: Vec<Part>,
}
#[derive(Default, Debug)]
pub struct Plan {
    pub rects: BTreeMap<Id, Rect>,
    pub original: BTreeMap<Id, Rect>,
    pub overflow: BTreeSet<Id>,
}
fn valid(size: Size) -> bool {
    size.into_iter().all(|n| (1.0..=LIMIT).contains(&n))
}
fn check_group(group: &Group) -> Checked<()> {
    ensure(
        group
            .padding
            .iter()
            .chain([&group.gap])
            .all(|x| (0.0..=LIMIT).contains(x)),
    )
}
impl Layout {
    pub fn solve(&self, viewport: Size, measured: &BTreeMap<Id, Size>) -> Checked<Plan> {
        ensure(valid(viewport) && valid(self.canvas) && self.parts.len() <= 4096)?;
        check_group(&self.root)?;
        let mut children = BTreeMap::<Option<Id>, Vec<&Part>>::new();
        let mut ids = BTreeSet::new();
        for p in &self.parts {
            ensure(
                p.id.0 == Kind::Layer
                    && p.id.1 != 0
                    && ids.insert(p.id)
                    && valid(p.base.size)
                    && valid(p.min)
                    && valid(p.max)
                    && (0..2).all(|a| p.base.at[a].abs() <= LIMIT && p.min[a] <= p.max[a]),
            )?;
            if let Some(g) = &p.group {
                check_group(g)?;
            }
            children.entry(p.parent).or_default().push(p);
        }
        let mut pass = Pass {
            children,
            measured,
            plan: Plan::default(),
        };
        pass.place(
            None,
            &self.root,
            self.canvas,
            Rect {
                at: [0.; 2],
                size: viewport,
            },
            [0.; 2],
            0,
        )?;
        ensure(pass.plan.rects.len() == self.parts.len())?;
        Ok(pass.plan)
    }
}
struct Pass<'a> {
    children: BTreeMap<Option<Id>, Vec<&'a Part>>,
    measured: &'a BTreeMap<Id, Size>,
    plan: Plan,
}

pub fn pin(p: &Part, a: usize, span: f64) -> Pin {
    let start = p.base.at[a];
    let end = span - start - p.base.size[a];
    match p.pins[a] {
        Pin::Auto if (start - end).abs() / 2. <= start.abs().min(end.abs()) => Pin::Center,
        Pin::Auto if start.abs() < end.abs() => Pin::Start,
        Pin::Auto => Pin::End,
        other => other,
    }
}
// 各行の範囲、長さ、厚みを、測定と実配置で共用する。
fn rows(
    g: &Group,
    available: f64,
    items: &[(&Part, Size)],
) -> Vec<(std::ops::Range<usize>, f64, f64)> {
    let a = usize::from(g.flow == Flow::Column);
    let mut lines = Vec::new();
    let (mut first, mut length, mut thickness) = (0, 0., 0_f64);
    for (i, (_, s)) in items.iter().enumerate() {
        if g.wrap && i > first && length + g.gap + s[a] > available {
            lines.push((first..i, length, thickness));
            first = i;
            length = 0.;
            thickness = 0.;
        }
        if i > first {
            length += g.gap;
        }
        length += s[a];
        thickness = thickness.max(s[1 - a]);
    }
    if first < items.len() {
        lines.push((first..items.len(), length, thickness));
    }
    lines
}
impl Pass<'_> {
    fn measure(&self, p: &Part, depth: usize) -> Checked<Size> {
        ensure(depth <= 32)?;
        let mut size = p.base.size;
        if let Some(&m) = self.measured.get(&p.id) {
            ensure(m.iter().all(|x| x.is_finite() && *x >= 0.))?;
            for a in 0..2 {
                if p.hug[a] {
                    size[a] = m[a];
                }
            }
        }
        if let Some(g) = &p.group
            && p.hug.contains(&true)
        {
            let mut items = Vec::new();
            let mut extent = [0_f64; 2];
            for &child in self.children.get(&Some(p.id)).into_iter().flatten() {
                if child.detached {
                    continue;
                }
                let s = self.measure(child, depth + 1)?;
                if g.flow == Flow::Free {
                    for a in 0..2 {
                        extent[a] = extent[a].max(child.base.at[a] + s[a]);
                    }
                } else {
                    items.push((child, s));
                }
            }
            let a = usize::from(g.flow == Flow::Column);
            let pad = |i: usize| g.padding[i] + g.padding[i + 2];
            let width = if p.hug[a] {
                p.max[a]
            } else {
                size[a].clamp(p.min[a], p.max[a])
            };
            for (i, (_, length, thickness)) in
                rows(g, width - pad(a), &items).into_iter().enumerate()
            {
                extent[a] = extent[a].max(length);
                extent[1 - a] += thickness + if i > 0 { g.gap } else { 0. };
            }
            for i in 0..2 {
                if p.hug[i] {
                    size[i] = extent[i] + pad(i);
                }
            }
        }
        Ok(std::array::from_fn(|a| size[a].clamp(p.min[a], p.max[a])))
    }
    fn place(
        &mut self,
        parent: Option<Id>,
        g: &Group,
        base: Size,
        outer: Rect,
        original: Size,
        depth: usize,
    ) -> Checked<()> {
        ensure(depth <= 32)?;
        let inner: Size =
            std::array::from_fn(|i| (outer.size[i] - g.padding[i] - g.padding[i + 2]).max(0.));
        let mut items = Vec::new();
        let mut placed = Vec::new();
        for &p in self.children.get(&parent).into_iter().flatten() {
            let mut size = self.measure(p, depth)?;
            if g.flow != Flow::Free && !p.detached {
                items.push((p, size));
                continue;
            }
            let mut at = p.base.at;
            for i in 0..2 {
                ensure(p.offset[i].is_finite() && p.offset[i].abs() <= LIMIT)?;
                at[i] += p.offset[i];
                let delta = inner[i] - base[i];
                match pin(p, i, base[i]) {
                    Pin::Center => at[i] += (delta + p.base.size[i] - size[i]) / 2.,
                    Pin::End => at[i] += delta + p.base.size[i] - size[i],
                    Pin::Stretch => size[i] = (p.base.size[i] + delta).clamp(p.min[i], p.max[i]),
                    _ => (),
                }
            }
            if let Some(group) = &p.group
                && group.wrap
                && group.flow != Flow::Free
            {
                let main = usize::from(group.flow == Flow::Column);
                let cross = 1 - main;
                if p.hug[cross] && p.pins[main] == Pin::Stretch && p.pins[cross] != Pin::Stretch {
                    let mut adjusted = p.clone();
                    adjusted.base.size[main] = size[main];
                    adjusted.hug[main] = false;
                    let next = self.measure(&adjusted, depth)?[cross];
                    at[cross] += match pin(p, cross, base[cross]) {
                        Pin::End => size[cross] - next,
                        Pin::Center => (size[cross] - next) / 2.,
                        _ => 0.,
                    };
                    size[cross] = next;
                }
            }
            placed.push((p, Rect { at, size }));
        }
        let a = usize::from(g.flow == Flow::Column);
        let b = 1 - a;
        let lines = rows(g, inner[a], &items);
        let total = lines.iter().map(|line| line.2).sum::<f64>()
            + g.gap * lines.len().saturating_sub(1) as f64;
        let mut y = g.align[b].offset(inner[b] - total);
        for (range, length, height) in lines {
            let mut x = g.align[a].offset(inner[a] - length);
            for &(p, size) in &items[range] {
                let mut at = [0.; 2];
                at[a] = x;
                at[b] = y + g.align[b].offset(height - size[b]);
                placed.push((p, Rect { at, size }));
                x += size[a] + g.gap;
            }
            y += height + g.gap;
        }
        for (p, mut r) in placed {
            let mut old = p.base;
            for i in 0..2 {
                if r.at[i] < 0.
                    || r.at[i] + r.size[i] > inner[i]
                    || self.measured.get(&p.id).is_some_and(|m| m[i] > r.size[i])
                {
                    self.plan.overflow.insert(p.id);
                }
                old.at[i] += original[i];
                r.at[i] += outer.at[i] + g.padding[i];
            }
            self.plan.original.insert(p.id, old);
            self.plan.rects.insert(p.id, r);
            if let Some(group) = &p.group {
                self.place(Some(p.id), group, p.base.size, r, old.at, depth + 1)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn same(a: &Project, b: &Project) -> bool {
    a.extra.get(KEY) == b.extra.get(KEY)
}
impl Project {
    /// 編集中の寸法と並びを描画する写し。保存用の作品には触れない。
    pub fn layout_view(&self, size: (u32, u32), layout: &Layout) -> Checked<Project> {
        ensure(self.revision < u64::MAX && valid([size.0 as f64, size.1 as f64]))?;
        let mut view = self.clone();
        view.width = size.0;
        view.height = size.1;
        if !layout.parts.is_empty() {
            view.extra.insert(
                KEY.into(),
                serde_json::to_value(layout).map_err(|_| INVALID)?,
            );
        }
        view.touch(None);
        Ok(view)
    }

    pub fn screen_layout(&self) -> Checked<Option<Layout>> {
        let Some(raw) = self.extra.get(KEY) else {
            return Ok(None);
        };
        ensure(
            raw.get("parts")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|v| v.len() <= 4096),
        )?;
        let layout = Layout::deserialize(raw).map_err(|_| INVALID)?;
        layout.solve(layout.canvas, &BTreeMap::new())?;
        Ok(Some(layout))
    }
}
impl Editor {
    /// 組を解いた瞬間に子が元の並びへ戻らないよう、今の位置を各層のずれに移す。
    pub fn separate_screen_group(&mut self, id: Id) -> Checked<()> {
        ensure(self.active.is_none())?;
        let p = self.project();
        let folder = p.layer(id)?;
        ensure(folder.content == Content::Folder)?;
        let ops = p
            .layers()
            .iter()
            .filter(|x| x.parent == Some(id))
            .map(|x| Op::Set(x.uid().at("parent"), Value::Ref(folder.parent)))
            .chain([Op::Remove(id)])
            .collect();
        let mut next = p.trial(&p.batch(Origin::Screen, ops), &Grant::manual(), false)?;
        if let Some(mut rules) = p.screen_layout()? {
            let mut cache = Cache::default();
            let f = evaluate(p, folder.stage, p.workspace.time.into(), &mut cache)?;
            let size = [p.width as f64, p.height as f64];
            let plan = rules.preview(p, f, size)?;
            rules.parts.retain(|part| part.id != id);
            for part in rules
                .parts
                .iter_mut()
                .filter(|part| part.parent == Some(id))
            {
                part.parent = folder.parent;
                part.detached = true;
                part.pins = [Pin::Start; 2];
                let old = plan.original[&part.id];
                let now = plan.rects[&part.id];
                for a in 0..2 {
                    let base = folder
                        .parent
                        .and_then(|k| plan.original.get(&k))
                        .map_or(0., |r| r.at[a]);
                    part.base.at[a] = old.at[a] - base;
                    if now.size[a] != old.size[a] {
                        part.min[a] = now.size[a];
                        part.max[a] = now.size[a];
                    }
                    part.offset[a] = 0.;
                }
            }
            let free = rules.preview(p, f, size)?;
            for part in &mut rules.parts {
                if p.layer(part.id).is_ok_and(|l| l.parent == Some(id)) {
                    for a in 0..2 {
                        part.offset[a] = plan.rects[&part.id].at[a] - free.rects[&part.id].at[a];
                    }
                }
            }
            rules.solve(size, &BTreeMap::new())?;
            next.extra.insert(
                KEY.into(),
                serde_json::to_value(rules).map_err(|_| INVALID)?,
            );
        }
        self.commit(next);
        Ok(())
    }

    /// 並びを決めた組も、貼り付けと位置の復元を一度で取り消す。
    pub fn paste_screen_parts(&mut self, ops: Vec<Op>, parts: Vec<Part>) -> Checked<()> {
        ensure(self.active.is_none())?;
        let p = self.project();
        let mut layout = p.screen_layout()?.unwrap_or_else(|| Layout {
            canvas: [p.width as f64, p.height as f64],
            root: Group::default(),
            parts: vec![],
        });
        let mut next = p.trial(&p.batch(Origin::Screen, ops), &Grant::manual(), false)?;
        for part in parts {
            let l = next.layer(part.id)?;
            ensure(
                p.layer(part.id).is_err()
                    && l.parent == part.parent
                    && part.group.is_some() == (l.content == Content::Folder),
            )?;
            layout.parts.push(part);
        }
        layout.solve(layout.canvas, &BTreeMap::new())?;
        next.extra.insert(
            KEY.into(),
            serde_json::to_value(layout).map_err(|_| INVALID)?,
        );
        self.commit(next);
        Ok(())
    }

    pub fn resize_screen(&mut self, size: (u32, u32), layout: &Layout) -> Checked<()> {
        ensure(self.active.is_none() && self.project.revision < u64::MAX)?;
        layout.solve([size.0 as f64, size.1 as f64], &BTreeMap::new())?;
        let next = self.project.layout_view(size, layout)?;
        if next.layers.iter().any(|layer| {
            layer.tiles().keys().any(|&k| {
                k as u32 >= size.0.div_ceil(SIDE) || (k >> 32) >= u64::from(size.1.div_ceil(SIDE))
            })
        }) {
            return Err("手描きの部分がはみ出します。端の線を内側に移してください。");
        }
        next.validate()?;
        self.commit(next);
        Ok(())
    }

    pub fn set_screen_layout(&mut self, layout: Option<&Layout>) -> Checked<()> {
        ensure(self.active.is_none() && self.project.revision < u64::MAX)?;
        let mut next = self.project.clone();
        if let Some(layout) = layout {
            layout.solve(layout.canvas, &BTreeMap::new())?;
            for part in &layout.parts {
                let layer = next.layer(part.id)?;
                ensure(
                    layer.parent == part.parent
                        && part.group.is_some() == (layer.content == Content::Folder),
                )?;
                if layer.fixed {
                    return Err(LOCKED);
                }
            }
            next.extra.insert(
                KEY.into(),
                serde_json::to_value(layout).map_err(|_| INVALID)?,
            );
        } else {
            next.extra.remove(KEY);
        }
        next.touch(None);
        self.commit(next);
        Ok(())
    }
}

pub fn panel_number(values: &BTreeMap<String, Value>) -> String {
    let n = values
        .get("panel_value")
        .and_then(|v| v.number().ok())
        .unwrap_or(0.);
    format_number(values, n)
}
fn format_number(values: &BTreeMap<String, Value>, value: f64) -> String {
    let text = |key: &str| match values.get(key) {
        Some(Value::Text(s)) => s.as_str(),
        _ => "",
    };
    let digits = match values.get("panel_digits") {
        Some(Value::Int(n)) => (*n).clamp(1, 16) as usize,
        _ => 1,
    };
    let n = value.round() as i64;
    format!(
        "{}{}{:0digits$}{}{}",
        text("panel_prefix"),
        if n < 0 { "-" } else { "" },
        n.unsigned_abs(),
        text("panel_unit"),
        text("panel_suffix")
    )
}

fn field<'a>(f: &'a Frame, l: &'a Layer, key: &str) -> Option<&'a Value> {
    f.values
        .get(&l.uid().at(key))
        .map(|r| &r.value)
        .or_else(|| l.values.get(key))
}
fn number(f: &Frame, l: &Layer, k: &str, default: f64) -> f64 {
    field(f, l, k)
        .and_then(|v| v.number().ok())
        .unwrap_or(default)
}
fn set(f: &mut Frame, id: Id, k: &str, n: f64) {
    if let Some(r) = f.values.get_mut(&id.at(k)) {
        r.value = Value::Number(n);
    } else {
        f.values.insert(
            id.at(k),
            Resolved {
                value: Value::Number(n),
                source: Source::Placed,
                steps: vec![],
            },
        );
    }
}
impl Layout {
    /// 文字の送りと行送りは描画側の letters と同じ単位。
    pub fn preview(&self, p: &Project, f: &Frame, viewport: Size) -> Checked<Plan> {
        ensure(self.parts.len() <= 4096)?;
        let mut measured = BTreeMap::new();
        for item in &self.parts {
            let Ok(l) = p.layer(item.id) else { continue };
            if l.content != Content::Text {
                continue;
            }
            let word;
            let s = if matches!(l.values.get("panel_kind"),Some(Value::Text(k)) if k=="number") {
                word = format_number(&l.values, number(f, l, "panel_value", 0.));
                &word
            } else if let Some(Value::Text(s)) = field(f, l, "text") {
                s
            } else {
                continue;
            };
            ensure(s.len() <= 65536)?;
            let size = number(f, l, "size", 58.).clamp(2., 2048.);
            let advance = (size + number(f, l, "tracking", 0.)).max(1.);
            let leading = (size + number(f, l, "leading", 6.)).max(1.);
            let mut extent = [0_f64, size];
            for (i, line) in s.split('\n').enumerate() {
                let count = line.chars().count();
                if count > 0 {
                    extent[0] = extent[0].max((count - 1) as f64 * advance + size);
                }
                extent[1] = i as f64 * leading + size;
            }
            if matches!(field(f, l, "vertical"), Some(Value::Bool(true))) {
                extent.swap(0, 1);
            }
            measured.insert(item.id, extent);
        }
        self.solve(viewport, &measured)
    }
}
impl Project {
    /// 描画用の写しにだけ適用し、式やキーの評価キャッシュには戻さない。
    pub fn arranged_screen(&self, f: &Frame) -> Checked<Option<(Project, Frame)>> {
        let Some(layout) = self.screen_layout()? else {
            return Ok(None);
        };
        let (w, h) = self.stage_size(f.stage);
        let view = [w as f64, h as f64];
        let plan = layout.preview(self, f, view)?;
        let mut p = self.clone();
        let mut frame = f.clone();
        let mut budget = 64_000_000_u64;
        let mut masks = BTreeMap::new();
        for owner in &self.layers {
            if let Some(mask) = owner.mask
                && plan.rects.contains_key(&owner.uid())
            {
                masks.entry(mask).or_insert(owner.uid());
            }
        }
        for l in &mut p.layers {
            let id = l.uid();
            let source = if plan.rects.contains_key(&id) {
                id
            } else if let Some(&owner) = masks.get(&id) {
                owner
            } else {
                continue;
            };
            let pose = self.layer(source)?;
            let r = plan.rects[&source];
            if f.stage != l.stage || l.content == Content::Folder {
                continue;
            }
            let old = plan.original[&source];
            let delta: Size = std::array::from_fn(|i| r.at[i] - old.at[i]);
            let ratio: Size = std::array::from_fn(|i| r.size[i] / old.size[i]);
            let pos = ["position.x", "position.y"];
            let scale = ["scale.x", "scale.y"];
            if matches!(l.content, Content::Raster | Content::Vector(_)) {
                let angle = number(f, pose, "rotation", 0.).to_radians();
                let (sin, cos) = angle.sin_cos();
                let factor: Size =
                    std::array::from_fn(|i| ratio[i] * number(f, pose, scale[i], 1.));
                let swing = crate::drawing::pivot(pose).map_or([0.; 2], |v| {
                    crate::drawing::swing(v, scale.map(|k| number(f, pose, k, 1.)), sin, cos)
                });
                l.values.remove("pivot.x");
                l.values.remove("pivot.y");
                let center: Size = std::array::from_fn(|i| {
                    r.at[i] + r.size[i] / 2. + number(f, pose, pos[i], 0.) + swing[i]
                });
                let transform = |mut v: Size| {
                    for i in 0..2 {
                        v[i] = (v[i] - old.at[i] - old.size[i] / 2.) * factor[i];
                    }
                    [
                        center[0] + cos * v[0] - sin * v[1],
                        center[1] + sin * v[0] + cos * v[1],
                    ]
                };
                if let Content::Vector(lines) = &mut l.content {
                    for point in lines.iter_mut().flat_map(|line| &mut line.points) {
                        point.xy = transform(point.xy);
                        point.handles = point.handles.map(|[x, y]| {
                            [
                                cos * x * factor[0] - sin * y * factor[1],
                                sin * x * factor[0] + cos * y * factor[1],
                            ]
                        });
                    }
                } else if !l.tiles.is_empty()
                    && (old != r
                        || angle != 0.
                        || factor != [1.; 2]
                        || pos.iter().any(|k| number(f, pose, k, 0.) != 0.))
                {
                    let mut tiles = Tiles::new();
                    if !factor.contains(&0.) {
                        budget = budget
                            .checked_sub(u64::from(w) * u64::from(h))
                            .ok_or(INVALID)?;
                        for y in 0..h {
                            for x in 0..w {
                                let dx = x as f64 + 0.5 - center[0];
                                let dy = y as f64 + 0.5 - center[1];
                                let u = old.at[0]
                                    + old.size[0] / 2.
                                    + (cos * dx + sin * dy) / factor[0];
                                let v = old.at[1]
                                    + old.size[1] / 2.
                                    + (cos * dy - sin * dx) / factor[1];
                                if !(0.0..w as f64).contains(&u) || !(0.0..h as f64).contains(&v) {
                                    continue;
                                }
                                let ink = l.pixel(u as u32, v as u32);
                                if ink[3] != 0 {
                                    let (k, i) = offset(x, y);
                                    let tile = tiles
                                        .entry(k)
                                        .or_insert_with(|| Arc::new(vec![[0; 4]; 4096]));
                                    Arc::make_mut(tile)[i] = ink;
                                }
                            }
                        }
                    }
                    l.tiles = tiles;
                }
                for i in 0..2 {
                    set(&mut frame, id, pos[i], 0.);
                    set(&mut frame, id, scale[i], 1.);
                }
            } else {
                for i in 0..2 {
                    let k = ["width", "height"][i];
                    let shift = if l.content == Content::Shape {
                        (r.size[i] - old.size[i]) / 2.
                    } else {
                        0.
                    };
                    set(
                        &mut frame,
                        id,
                        pos[i],
                        number(f, l, pos[i], 0.) + delta[i] + shift,
                    );
                    if matches!(l.content, Content::Image | Content::Shape) {
                        let n = number(f, l, k, 0.);
                        set(
                            &mut frame,
                            id,
                            k,
                            if n > 0. { n * ratio[i] } else { r.size[i] },
                        );
                    }
                }
                if let Some(pin) = frame.values.get_mut(&id.at("pin")) {
                    pin.value = Value::Vec2([0.; 2]);
                }
                l.values.remove("pin");
            }
        }
        Ok(Some((p, frame)))
    }
}

pub const PARTS: [(&str, &str); 5] = [
    ("bar", "棒ゲージ"),
    ("ring", "円ゲージ"),
    ("number", "数字"),
    ("frame", "枠"),
    ("row", "横に並ぶ枠"),
];
pub fn panel_layers(
    p: &Project,
    stage: Id,
    kind: &str,
    name: &str,
    font: fn() -> &'static str,
) -> Vec<Layer> {
    let (w, h) = p.size();
    let (w, h) = (w as f64, h as f64);
    let unit = (w / 320.).min(h / 180.);
    let first = p.next_id(Kind::Layer).1;
    let content = match kind {
        "number" => Content::Text,
        "row" => Content::Folder,
        _ => Content::Image,
    };
    let mut l = Layer::screen(first, stage, name.into(), content);
    let id = l.uid();
    let v = &mut l.values;
    v.insert("panel_kind".into(), Value::Text(kind.into()));
    if kind == "row" {
        let mut layers = vec![l];
        for n in 0..3 {
            let mut child = Layer::screen(
                first + 1 + n,
                stage,
                format!("枠 {}", n + 1),
                Content::Image,
            );
            child.parent = Some(id);
            child.values.extend([
                ("panel_kind".into(), Value::Text("frame".into())),
                (
                    "position.x".into(),
                    Value::Number(w / 2. + (n as f64 - 1.5) * 40. * unit),
                ),
                ("position.y".into(), Value::Number(h / 2. - 16. * unit)),
                ("width".into(), Value::Number(40. * unit)),
                ("height".into(), Value::Number(32. * unit)),
                ("stroke".into(), Value::Number(unit.max(1.))),
                ("outline".into(), Value::Color([0.2, 0.2, 0.2, 1.])),
                ("panel_border".into(), Value::Ref(None)),
            ]);
            layers.push(child);
        }
        return layers;
    }
    let (width, height) = match kind {
        "ring" => (72., 72.),
        "number" => (32., 24.),
        "frame" => (144., 68.),
        _ => (144., 16.),
    };
    for (key, x) in [
        ("position.x", (w - width * unit) / 2.),
        ("position.y", (h - height * unit) / 2.),
    ] {
        v.insert(key.into(), Value::Number(x));
    }
    if kind != "frame" {
        v.insert("panel_value".into(), Value::Number(65.));
        v.insert("color".into(), Value::Color([0.24, 0.24, 0.24, 1.]));
    }
    let stroke = match kind {
        "ring" => 8.,
        "number" => 0.,
        _ => 1.5,
    };
    v.insert("stroke".into(), Value::Number(stroke * unit));
    let tone = if kind == "frame" { 0.2 } else { 0.78 };
    v.insert("outline".into(), Value::Color([tone, tone, tone, 1.]));
    if kind == "number" {
        v.insert("size".into(), Value::Number(24. * unit));
        v.insert("font".into(), Value::Text(font().into()));
        v.insert("panel_digits".into(), Value::Int(1));
        for key in ["panel_unit", "panel_prefix", "panel_suffix"] {
            v.insert(key.into(), Value::Text(String::new()));
        }
    } else {
        v.insert("width".into(), Value::Number(width * unit));
        v.insert("height".into(), Value::Number(height * unit));
        v.insert("panel_border".into(), Value::Ref(None));
        if kind != "frame" {
            v.insert("panel_fill".into(), Value::Ref(None));
            v.insert("panel_max".into(), Value::Number(100.));
            v.insert("panel_ticks".into(), Value::Int(10));
        }
    }
    vec![l]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(n: u64) -> Id {
        Id(Kind::Layer, n)
    }
    fn part(n: u64, x: f64) -> Part {
        Part::new(
            id(n),
            None,
            Rect {
                at: [x, 5.],
                size: [20., 10.],
            },
        )
    }
    fn layout(parts: Vec<Part>) -> Layout {
        Layout {
            canvas: [160., 90.],
            root: Group::default(),
            parts,
        }
    }
    #[test]
    fn right_margin_survives_wide_standard_and_portrait_previews() {
        let l = layout(vec![part(1, 135.), part(2, 70.)]);
        for width in [160., 210., 120., 50.] {
            let plan = l.solve([width, 90.], &BTreeMap::new()).unwrap();
            assert_eq!(plan.rects[&id(1)].at, [width - 25., 5.]);
            assert_eq!(plan.rects[&id(2)].at, [width / 2. - 10., 5.]);
        }
    }
    #[test]
    fn longer_label_moves_next_button_and_reports_capped_text() {
        let mut label = part(1, 0.);
        label.hug[0] = true;
        label.max[0] = 60.;
        let mut l = layout(vec![label, part(2, 25.)]);
        l.root.flow = Flow::Row;
        l.root.gap = 5.;
        for (text, x, overflow) in [(35., 40., false), (75., 65., true)] {
            let plan = l
                .solve(l.canvas, &BTreeMap::from([(id(1), [text, 10.])]))
                .unwrap();
            assert_eq!(plan.rects[&id(2)].at[0], x);
            assert_eq!(plan.overflow.contains(&id(1)), overflow);
        }
    }
    #[test]
    fn nested_toolbar_wraps_without_moving_the_detached_mark() {
        let mut bar = part(1, 5.);
        bar.base.size = [50., 10.];
        bar.hug[1] = true;
        bar.group = Some(Group {
            flow: Flow::Row,
            gap: 3.,
            wrap: true,
            ..Group::default()
        });
        let mut l = layout(vec![bar]);
        for n in 2..=5 {
            let mut child = part(n, 2.);
            child.parent = Some(id(1));
            child.detached = n == 3;
            child.pins = [Pin::Start; 2];
            l.parts.push(child);
        }
        let plan = l.solve(l.canvas, &BTreeMap::new()).unwrap();
        assert_eq!(plan.rects[&id(1)].size, [50., 23.]);
        assert_eq!(plan.rects[&id(5)].at, [5., 18.]);
        assert_eq!(plan.rects[&id(3)].at, [7., 10.]);
    }
    #[test]
    fn old_project_can_undo_and_reopen_layout_without_moving_original_ink() {
        let p = Project::new("枠".into(), 160, 90).unwrap();
        let old = serde_json::to_vec(&p).unwrap();
        let mut e = Editor::new(serde_json::from_slice(&old).unwrap());
        assert_eq!(e.project().screen_layout(), Ok(None));
        let mut item = part(1, 135.);
        item.id = e.project().layers()[0].uid();
        let l = layout(vec![item]);
        e.set_screen_layout(Some(&l)).unwrap();
        e.undo();
        assert_eq!(serde_json::to_vec(e.project()).unwrap(), old);
        e.redo();
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("layout-{}", e.project().project_id));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let writer = storage::Writer::new(path.clone());
        writer
            .submit(e.project(), storage::Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        drop(writer);
        let opened = storage::open(&path).unwrap();
        std::fs::remove_dir_all(path).unwrap();
        assert_eq!(opened.screen_layout(), Ok(Some(l)));
        assert_eq!(opened.layers(), p.layers());
    }
    #[test]
    fn invalid_resize_cannot_replace_the_last_arrangement() {
        let mut e = Editor::new(Project::new("枠".into(), 160, 90).unwrap());
        let mut l = layout(vec![part(1, 0.)]);
        l.parts[0].id = e.project().layers()[0].uid();
        e.set_screen_layout(Some(&l)).unwrap();
        let mut bad = l.clone();
        bad.parts[0].min[0] = f64::INFINITY;
        assert!(e.set_screen_layout(Some(&bad)).is_err());
        assert_eq!(e.project().screen_layout(), Ok(Some(l)));
    }
    #[test]
    fn moving_a_masked_mark_keeps_the_mask_and_original_pixels() {
        let mut e = Editor::new(Project::new("印".into(), 32, 16).unwrap());
        e.begin([8., 8.]).unwrap();
        e.finish(false);
        let region = region::Region::make((32, 16), |x, _| if x >= 10 { 255 } else { 0 });
        e.manual(region.mask_ops(e.project(), 0, false)).unwrap();
        let layer = &e.project().layers()[0];
        let id = layer.uid();
        let mask = layer.mask.unwrap();
        let mut mark = part(id.1, 0.);
        mark.pins = [Pin::End, Pin::Start];
        let mut l = layout(vec![mark]);
        l.canvas = [24., 16.];
        e.set_screen_layout(Some(&l)).unwrap();
        let mut cache = Cache::default();
        let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        let (p, _) = e.project().arranged_screen(f).unwrap().unwrap();
        assert_ne!(p.layer(id).unwrap().pixel(16, 8)[3], 0);
        assert_eq!(p.layer(mask).unwrap().pixel(16, 8)[3], 255);
        assert_eq!(p.layer(mask).unwrap().pixel(19, 8)[3], 0);
        assert_ne!(e.project().layer(id).unwrap().pixel(8, 8)[3], 0);
    }
    #[test]
    fn stretched_panel_wraps_labels_to_its_new_width() {
        let mut panel = part(1, 0.);
        panel.base.size = [100., 20.];
        panel.pins[0] = Pin::Stretch;
        panel.hug[1] = true;
        panel.group = Some(Group {
            flow: Flow::Row,
            wrap: true,
            ..Group::default()
        });
        let mut l = layout(vec![panel]);
        for n in 2..=4 {
            let mut child = part(n, 0.);
            child.parent = Some(id(1));
            l.parts.push(child);
        }
        let plan = l.solve([100., 90.], &BTreeMap::new()).unwrap();
        assert_eq!(plan.rects[&id(1)].size, [40., 20.]);
        assert_eq!(plan.rects[&id(4)].at, [0., 15.]);
    }
}
