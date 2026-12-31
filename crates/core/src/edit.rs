use super::*;
use fields::lookup;
use std::collections::BTreeSet as Set;
use validate::ensure;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Origin {
    Screen,
    Cli,
    Ai,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Op {
    Create(Item),
    Remove(Id),
    Set(Addr, Value),
    Clear(Addr),
    Move(Id, Option<Id>, i64),
    Layer(Box<Layer>, usize),
    PutKey(Key),
    DropKey(u64),
    PatchTiles(Id, Tiles),
    TimedPixels(Id, TimedPixels),
    Lines(Id, Vec<Line>),
    Stop(Addr, Time),
    #[serde(rename = "Asset")]
    Imported(Item, AssetFile),
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Batch {
    pub op_version: u32,
    pub project_id: String,
    pub base_rev: u64,
    pub stage: Option<Id>,
    pub origin: Origin,
    pub fixed: Set<Id>,
    pub scope: Option<Set<Id>>,
    pub ops: Vec<(u64, Op)>,
    #[serde(default, flatten)]
    pub extra: Extra,
}
#[derive(Clone, Debug)]
pub struct Grant {
    pub origin: Origin,
    pub scope: Option<Set<Id>>,
    pub fixed: Set<Id>,
    pub direct: bool,
}
impl Grant {
    pub fn manual() -> Self {
        Self {
            origin: Origin::Screen,
            scope: None,
            fixed: Set::new(),
            direct: true,
        }
    }
}
impl Project {
    /// 空の描画先でも、別の操作の対象になっている層は残す。
    pub fn reusable_drawing(&self, i: usize) -> bool {
        let Some(l) = self.layers.get(i) else {
            return false;
        };
        if l.id != self.workspace.selected
            || !l.visible
            || l.fixed
            || l.protect_alpha
            || l.clip
            || l.mask.is_some()
            || self.reel_of(l).is_none() && !l.values.is_empty()
            || l.values
                .keys()
                .any(|k| !crate::reel::OWN.contains(&k.as_str()))
            || !l.extra.is_empty()
            || !(l.content == Content::Raster
                || matches!(&l.content, Content::Vector(v) if v.is_empty()))
            || l.tiles.values().any(|t| t.iter().any(|p| p[3] != 0))
        {
            return false;
        }
        !self.referenced(i)
    }
    /// 動き、切り抜き、効果など、ほかの物がこの層を指しているか。
    pub fn referenced(&self, i: usize) -> bool {
        let l = &self.layers[i];
        let id = l.uid();
        let uses = |v: &Value| v.refs().contains(&id);
        self.layers[i + 1..]
            .iter()
            .find(|x| x.stage == l.stage && x.parent == l.parent)
            .is_some_and(|x| x.clip)
            || self
                .layers
                .iter()
                .any(|x| x.mask == Some(id) || x.parent == Some(id) || x.values.values().any(uses))
            || self
                .motion
                .keys
                .iter()
                .any(|k| k.target == id || uses(&k.value))
            || self
                .world
                .items
                .values()
                .any(|x| x.values.values().any(uses))
    }

    /// 追加と空の層の取り外しを同じ履歴に収める。
    pub fn drawing_ops(&self, mut layer: Layer, mut at: usize) -> Vec<Op> {
        if let Some(i) = at.checked_sub(1)
            && let Some(old) = self.layers.get(i)
            && old.stage == layer.stage
        {
            // 動く絵の中の一枚には、筆と形だけを描き入れる。文字や画像は上に置く。
            let picture = self.reel_of(old).is_some();
            let ink = matches!(layer.content, Content::Raster | Content::Vector(_))
                && layer.values.is_empty();
            if self.reusable_drawing(i) && (!picture || ink) {
                if picture {
                    layer.values.clone_from(&old.values);
                }
                // 文字と画像は、番号より中身や元の名前の方が見分けられる。
                let numbered = old
                    .name
                    .strip_prefix("レイヤー")
                    .is_some_and(|n| n.parse::<u32>().is_ok());
                if !matches!(layer.content, Content::Text | Content::Image) || !numbered {
                    layer.name.clone_from(&old.name);
                }
                layer.parent = old.parent;
                layer.blend = old.blend;
                layer.opacity = old.opacity;
                return vec![Op::Layer(Box::new(layer), at), Op::Remove(old.uid())];
            }
            // 切り抜きの元と先の間に新しい層を挟まない。
            if old.parent.is_none() {
                for (j, upper) in self.layers.iter().enumerate().skip(at) {
                    if upper.stage == old.stage && upper.parent.is_none() {
                        if !upper.clip {
                            break;
                        }
                        at = j + 1;
                    }
                }
            }
        }
        vec![Op::Layer(Box::new(layer), at)]
    }

    pub fn batch(&self, origin: Origin, ops: Vec<Op>) -> Batch {
        Batch {
            op_version: 1,
            project_id: self.project_id.clone(),
            base_rev: self.revision,
            stage: None,
            origin,
            fixed: self.fixed(),
            scope: None,
            ops: ops
                .into_iter()
                .enumerate()
                .map(|(n, o)| (n as u64 + 1, o))
                .collect(),
            extra: Extra::new(),
        }
    }
    pub fn next_id(&self, k: Kind) -> Id {
        Id(
            k,
            match k {
                Kind::Layer => self.next,
                Kind::Key => self.motion.last_id.saturating_add(1),
                _ => self.issued.get(&k).copied().unwrap_or(0).saturating_add(1),
            },
        )
    }
    pub(crate) fn item_mut(&mut self, id: Id) -> Checked<&mut Item> {
        Ok(Arc::make_mut(
            Arc::make_mut(&mut self.world)
                .items
                .get_mut(&id)
                .ok_or(MISSING)?,
        ))
    }
    fn change_value(&mut self, a: &Addr, v: Value) -> Checked<()> {
        let f = lookup(a)?;
        f.check(&v)?;
        if a.0.0 != Kind::Layer {
            let item = self.item_mut(a.0)?;
            if item.id.0 == Kind::Node && a.1 == "out" {
                return Err(INVALID);
            }
            item.values.insert(a.1.clone(), v);
            return Ok(());
        }
        let l = self
            .layers
            .iter_mut()
            .find(|l| l.uid() == a.0)
            .ok_or(MISSING)?;
        match (a.1.as_str(), v) {
            ("text", Value::Text(x)) => {
                typography::update(&mut l.values, &x)?;
                l.values.insert("text".into(), Value::Text(x));
            }
            ("name", Value::Text(x)) => l.name = x,
            ("opacity", Value::Number(x)) => {
                l.opacity = x.round() as u8;
                if x.fract() != 0. {
                    l.values.insert("opacity".into(), Value::Number(x));
                } else {
                    l.values.remove("opacity");
                }
            }
            ("visible", Value::Bool(x)) => l.visible = x,
            ("fixed", Value::Bool(x)) => l.fixed = x,
            ("parent", Value::Ref(x)) => l.parent = x,
            ("mask", Value::Ref(x)) => l.mask = x,
            ("clip", Value::Bool(x)) => l.clip = x,
            ("protect_alpha", Value::Bool(x)) => l.protect_alpha = x,
            ("blend", Value::Choice(x)) => {
                l.blend = match x.as_str() {
                    "Normal" => Blend::Normal,
                    "Add" => Blend::Add,
                    "Multiply" => Blend::Multiply,
                    "Screen" => Blend::Screen,
                    "Overlay" => Blend::Overlay,
                    _ => return Err(INVALID),
                }
            }
            (k, x) => {
                l.values.insert(k.into(), x);
            }
        }
        Ok(())
    }
    pub(crate) fn create(&mut self, i: Item) -> Checked<()> {
        let id = i.id;
        ensure(id.1 != 0 && id.1 < u64::MAX && id.1 >= self.next_id(id.0).1)?;
        self.issued.insert(id.0, id.1);
        Arc::make_mut(&mut self.world).items.insert(id, Arc::new(i));
        Ok(())
    }
    fn perform(&mut self, o: &Op) -> Checked<()> {
        match o {
            Op::Create(i) => self.create(i.clone())?,
            Op::Imported(i, data) => {
                ensure(i.id.0 == Kind::Asset)?;
                let mut meta = i.clone();
                ensure(!data.hash.is_empty())?;
                let hash = data.hash.clone();
                meta.values
                    .insert("content".into(), Value::Blob(hash.clone()));
                meta.values
                    .insert("bytes".into(), Value::Int(data.bytes as i64));
                self.create(meta)?;
                Arc::make_mut(&mut self.world)
                    .assets
                    .entry(hash)
                    .or_insert_with(|| data.clone());
            }
            Op::Layer(l, idx) => {
                ensure(l.id >= self.next && *idx <= self.layers.len() && l.tiles.is_empty())?;
                self.next = l.id.checked_add(1).ok_or(INVALID)?;
                self.layers.insert(*idx, l.as_ref().clone());
                self.workspace.selected = l.id;
            }
            Op::Remove(id) if id.0 == Kind::Layer => {
                let stage = self.layer(*id)?.stage;
                if self.layers_in(stage).count() == 1 {
                    return Err("最後のレイヤーは削除できません。");
                }
                let n = self
                    .layers
                    .iter()
                    .position(|l| l.uid() == *id)
                    .ok_or(MISSING)?;
                self.layers.remove(n);
                if self.workspace.selected == id.1 {
                    self.workspace.selected = self.layers[n..]
                        .iter()
                        .chain(self.layers[..n].iter().rev())
                        .find(|l| l.stage == stage)
                        .ok_or(MISSING)?
                        .id
                }
            }
            Op::Remove(id) => {
                let w = Arc::make_mut(&mut self.world);
                let item = w.items.remove(id).ok_or(MISSING)?;
                if id.0 == Kind::Variant {
                    self.variants.remove(id);
                }
                if let Some(Value::Blob(hash)) = item.values.get("content")
                    && !w
                        .items
                        .values()
                        .any(|i| i.values.get("content") == item.values.get("content"))
                {
                    w.assets.remove(hash);
                }
            }
            Op::Move(id, parent, order) if id.0 == Kind::Layer => {
                let from = self
                    .layers
                    .iter()
                    .position(|l| l.uid() == *id)
                    .ok_or(MISSING)?;
                let to = usize::try_from(*order).map_err(|_| INVALID)?;
                ensure(to < self.layers.len())?;
                let mut l = self.layers.remove(from);
                l.parent = *parent;
                self.layers.insert(to, l)
            }
            Op::Move(id, parent, order) => {
                let i = self.item_mut(*id)?;
                i.order = *order;
                if id.0 == Kind::Object {
                    i.values.insert("parent".into(), Value::Ref(*parent));
                } else {
                    ensure(parent.is_none())?
                }
            }
            Op::Set(a, v) => {
                if a.0.0 == Kind::Object
                    && matches!(a.1.as_str(), "shape" | "model")
                    && self.read_value(a).ok().as_ref() != Some(v)
                {
                    let affected:Vec<_>=self.items(Kind::Binding).chain(self.items(Kind::Paint)).filter(|i|i.link("object")==Some(a.0)&&["slot","part"].iter().any(|n|matches!(i.values.get(*n),Some(Value::Text(x)) if !x.is_empty()))).map(|i|i.id).collect();
                    for id in affected {
                        self.change_value(&id.at("detached"), Value::Bool(true))?
                    }
                }
                self.change_value(a, v.clone())?
            }
            Op::Clear(a) => {
                ensure(
                    (matches!(a.0.0, Kind::Binding | Kind::EffectUse)
                        && fields::inherit(self.item(a.0)?, &a.1).is_some())
                        || (a.0.0 == Kind::Node
                            && matches!(a.1.as_str(), "fixedRange" | "fixedSource")),
                )?;
                self.item_mut(a.0)?.values.remove(&a.1);
            }
            Op::PutKey(k) => self.motion.put(k.clone())?,
            Op::DropKey(id) => {
                let keys = Arc::make_mut(&mut self.motion.keys);
                let n = keys.iter().position(|k| k.id == *id).ok_or(MISSING)?;
                keys.remove(n);
            }
            Op::Stop(a, t) => {
                ensure(t.valid())?;
                let (v, _) = self
                    .motion
                    .sample(a, self.motion_time(a, *t))?
                    .ok_or(MISSING)?;
                let v = if a.0.0 == Kind::Correction {
                    eval::add(&self.read_value(a)?, &v)?
                } else {
                    v
                };
                Arc::make_mut(&mut self.motion.keys).retain(|k| k.addr() != *a);
                self.change_value(a, v)?
            }
            Op::Lines(id, lines) => {
                let layer = self
                    .layers
                    .iter_mut()
                    .find(|l| l.uid() == *id)
                    .ok_or(MISSING)?;
                ensure(matches!(layer.content, Content::Vector(_)))?;
                layer.content = Content::Vector(lines.clone());
            }
            Op::TimedPixels(id, patch) => {
                let (width, height) = self.stage_size(self.layer(*id)?.stage);
                let [start, end] = patch.times;
                ensure(start.is_finite() && end.is_finite() && start < end)?;
                ensure(
                    !patch.pixels.is_empty()
                        && patch
                            .pixels
                            .iter()
                            .all(|&(x, y, _)| x < width && y < height),
                )?;
                let l = self
                    .layers
                    .iter_mut()
                    .find(|l| l.uid() == *id)
                    .ok_or(MISSING)?;
                ensure(l.content == Content::Raster)?;
                l.timed_pixels.push(patch.clone());
            }
            Op::PatchTiles(id, patch) => {
                let (w, h) = self.stage_size(self.layer(*id)?.stage);
                let l = self
                    .layers
                    .iter_mut()
                    .find(|l| l.uid() == *id)
                    .ok_or(MISSING)?;
                ensure(l.content == Content::Raster)?;
                for (&pos, t) in patch {
                    ensure(
                        t.len() == 4096
                            && (pos as u32) < w.div_ceil(SIDE)
                            && (pos >> 32) < h.div_ceil(SIDE) as u64,
                    )?;
                    if t.iter().any(|x| *x != [0; 4]) {
                        l.tiles.insert(pos, t.clone());
                    } else {
                        l.tiles.remove(&pos);
                    }
                }
            }
        }
        Ok(())
    }
    pub(crate) fn trial(&self, b: &Batch, g: &Grant, proposal: bool) -> Checked<Self> {
        if b.op_version != 1
            || b.base_rev != self.revision
            || b.project_id != self.project_id
            || b.origin != g.origin
            || (!proposal && !g.direct)
        {
            return Err("変更先と許可を確認してください。");
        }
        let mut p = self.clone();
        let mut ops = Set::new();
        let mut fixed = self.fixed();
        fixed.extend(&g.fixed);
        fixed.extend(&b.fixed);
        let mut touched = Set::new();
        let mut dirty = vec![];
        let mut simple = true;
        for (n, o) in &b.ops {
            ensure(*n != 0 && ops.insert(*n))?;
            let id = o.target(&p)?;
            let unlocking = matches!(o,Op::Set(a,Value::Bool(false)) if a.1=="fixed")
                && g.origin != Origin::Ai
                && !proposal
                && b.ops.len() == 1
                && !g.fixed.contains(&id);
            if !unlocking && fixed.contains(&id) {
                return Err(LOCKED);
            }
            if matches!(o,Op::Set(a,_) if a.1=="fixed") && (proposal || g.origin == Origin::Ai) {
                return Err(LOCKED);
            }
            if !unlocking {
                touched.insert(id);
            }
            if matches!(o, Op::PatchTiles(..)) {
            } else if let Op::Set(a, v) = o
                && matches!(
                    v,
                    Value::Number(_) | Value::Color(_) | Value::Bool(_) | Value::Text(_)
                )
                && !matches!(
                    id.0,
                    Kind::Binding | Kind::EffectUse | Kind::Asset | Kind::Camera | Kind::Reference
                )
                && !(id.0 == Kind::Correction
                    && a.1 == "delta"
                    && p.read_value(a)
                        .is_ok_and(|old| std::mem::discriminant(v) != std::mem::discriminant(&old)))
                && a.1 != "fixed"
                && !(id.0 == Kind::Node && matches!(a.1.as_str(), "source" | "fixedSource"))
            {
                dirty.push(a.clone());
            } else {
                simple = false
            }
            p.perform(o)?;
            if let Some(s) = b.stage
                && let Some(owner) = p.stage_of(id).or_else(|_| self.stage_of(id))?
            {
                ensure(s == owner)?
            }
        }
        // 描いた絵は回転の基準を持つと置き場所の値で動く。どの入口で値やキーを付けても動かす。
        const PLACE: [&str; 5] = ["position.x", "position.y", "rotation", "scale.x", "scale.y"];
        let mut placed = Set::new();
        for (_, o) in &b.ops {
            let id = match o {
                Op::Set(a, _) if PLACE.contains(&a.1.as_str()) => a.0,
                Op::PutKey(k) if PLACE.contains(&k.property.as_str()) => k.target,
                Op::Create(i) if i.id.0 == Kind::Wire => match i.address("to") {
                    Ok(a) if PLACE.contains(&a.1.as_str()) => a.0,
                    _ => continue,
                },
                Op::Layer(l, _) if PLACE.iter().any(|k| l.values.contains_key(*k)) => l.uid(),
                _ => continue,
            };
            let Ok(layer) = p.layer(id) else { continue };
            // 一度動かした絵を、位置はそのままに初めて回す、または大きさを変える時も中央を軸にする。
            let rest = self.layer(id).is_ok_and(|l| {
                let n = |k: &str, or: f64| l.values.get(k).map_or(Ok(or), Value::number);
                n("rotation", 0.) == n("pivot.rotation", 0.)
                    && n("scale.x", 1.) == Ok(1.)
                    && n("scale.y", 1.) == Ok(1.)
                    && PLACE[2..].iter().all(|k| self.keys(&id.at(k)).is_empty())
            }) && !b.ops.iter().any(
                |(_, o)| matches!(o, Op::Set(a, _) if a.0 == id && a.1.starts_with("position.")),
            );
            if !matches!(layer.content, Content::Raster | Content::Vector(_))
                || layer.is_gradient()
                || !placed.insert(id)
                || drawing::moving(layer)
                    && !(layer.values.contains_key("pivot.rotation")
                        && drawing::pivot(layer).is_none()
                        && rest)
                || p.items(Kind::Paint).any(|i| i.link("layer") == Some(id))
            {
                continue;
            }
            let start = self
                .layer(id)
                .ok()
                .and_then(|l| l.values.get("rotation")?.number().ok())
                .unwrap_or(0.);
            let mut set = vec![];
            if !layer.values.contains_key("pivot.rotation") {
                set.push((id.at("pivot.rotation"), start));
            }
            // 軸を選んでいなければ、作品の中央ではなく描いた物の中央で回し、大きさを変える。
            if drawing::pivot(layer).is_none()
                && let Some([x, y]) = drawing::middle(layer)
            {
                let (w, h) = p.size();
                set.push((id.at("pivot.x"), x - f64::from(w) / 2.));
                set.push((id.at("pivot.y"), y - f64::from(h) / 2.));
            }
            for (a, v) in set {
                p.perform(&Op::Set(a.clone(), Value::Number(v)))?;
                dirty.push(a);
            }
        }
        // 線を開いたり交差させたりした後も、最後に面が作れた輪郭を作品に残す。
        if !simple && touched.iter().any(|id| id.0 == Kind::Layer) {
            let saved: Vec<_> = p.items(Kind::Node).filter(|item| {
                item.link("outlineLayer").is_some_and(|layer| touched.contains(&layer))
                    && matches!(item.values.get("form"), Some(Value::Choice(form)) if matches!(form.as_str(), "face" | "solid"))
            }).filter_map(|item| {
                let outline = crate::placement::Outline::linked(&p, item)?;
                let value = Value::Points(outline.points);
                (item.values.get("outlinePoints") != Some(&value)).then_some((item.id, value))
            }).collect();
            for (id, value) in saved {
                p.item_mut(id)?.values.insert("outlinePoints".into(), value);
                touched.insert(id);
            }
        }
        if !simple {
            p.validate()?
        }
        if !simple
            && b.ops
                .iter()
                .all(|(_, op)| matches!(op, Op::PutKey(_) | Op::DropKey(_)))
        {
            for (_, op) in &b.ops {
                let a = match op {
                    Op::PutKey(k) => k.addr(),
                    Op::DropKey(n) => self
                        .motion
                        .keys
                        .iter()
                        .find(|k| k.id == *n)
                        .ok_or(MISSING)?
                        .addr(),
                    _ => unreachable!(),
                };
                dirty.push(a);
            }
            simple = true;
        }
        if !fixed.is_empty() || g.scope.is_some() || b.scope.is_some() {
            let mut affected = touched.clone();
            for src in [self, &p] {
                src.expand_owners(&mut affected);
            }
            for id in affected {
                if fixed.contains(&id)
                    || [&g.scope, &b.scope]
                        .iter()
                        .any(|scope| scope.as_ref().is_some_and(|s| !s.contains(&id)))
                {
                    return Err(LOCKED);
                }
            }
        }
        let mut rewire = false;
        if !simple
            && !touched.is_empty()
            && touched.iter().all(|id| {
                matches!(
                    id.0,
                    Kind::Wire | Kind::Correction | Kind::Binding | Kind::EffectUse
                )
            })
        {
            for id in &touched {
                for source in [self, &p] {
                    if let Ok(i) = source.item(*id) {
                        for field in fields::fields_for(id.0) {
                            if field.initial.is_some() || i.values.contains_key(field.name) {
                                dirty.push(id.at(field.name))
                            }
                        }
                        for n in ["target", "to"] {
                            if let Ok(a) = i.address(n) {
                                dirty.push(a.clone())
                            }
                        }
                    }
                }
            }
            rewire = true;
            simple = true;
        }
        if !p.same_art(self) {
            ensure(self.revision < u64::MAX)?;
            p.touch(simple.then_some(dirty));
            p.stamp.rewire = rewire;
            if simple && !Arc::ptr_eq(&p.motion.keys, &self.motion.keys) {
                p.stamp.old_motion = Some(self.motion.clone())
            }
        }
        Ok(p)
    }
    fn expand_owners(&self, ids: &mut Set<Id>) {
        let mut next = BTreeMap::<Id, Vec<Id>>::new();
        for i in self.world.items.values() {
            for (k, v) in &i.values {
                for r in v.refs() {
                    if matches!(k.as_str(), "object" | "layer" | "to" | "target") {
                        next.entry(i.id).or_default().push(r);
                    } else {
                        next.entry(r).or_default().push(i.id);
                    }
                }
            }
        }
        for l in &self.layers {
            for r in [l.parent, l.mask]
                .into_iter()
                .flatten()
                .chain(l.values.values().flat_map(Value::refs))
            {
                next.entry(r).or_default().push(l.uid())
            }
        }
        let mut todo: Vec<_> = ids.iter().copied().collect();
        while let Some(id) = todo.pop() {
            if let Some(ns) = next.get(&id) {
                for &r in ns {
                    if ids.insert(r) {
                        todo.push(r)
                    }
                }
            }
        }
    }
}
impl Op {
    pub(crate) fn target(&self, p: &Project) -> Checked<Id> {
        Ok(match self {
            Self::Create(i) | Self::Imported(i, _) => i.id,
            Self::Remove(id)
            | Self::Lines(id, _)
            | Self::TimedPixels(id, _)
            | Self::PatchTiles(id, _)
            | Self::Move(id, ..) => *id,
            Self::Layer(l, _) => l.uid(),
            Self::Set(a, _) | Self::Clear(a) | Self::Stop(a, _) => a.0,
            Self::PutKey(k) => k.target,
            Self::DropKey(n) => {
                p.motion
                    .keys
                    .iter()
                    .find(|k| k.id == *n)
                    .ok_or(MISSING)?
                    .target
            }
        })
    }
}
impl Editor {
    pub fn apply(&mut self, b: &Batch, g: &Grant) -> Checked<()> {
        ensure(self.active.is_none())?;
        let next = self.project.trial(b, g, false)?;
        self.commit(next);
        Ok(())
    }
    pub(crate) fn commit(&mut self, next: Project) {
        if self.project.same_art(&next) {
            return;
        }
        let before = std::mem::replace(&mut self.project, next);
        self.undo.push(Change::Batch(Box::new(before)));
        self.redo.clear();
    }
    pub fn toggle_visibility(&mut self, id: u64) -> Checked<()> {
        let a = Id(Kind::Layer, id).at("visible");
        let visible = self.project.layer(a.0)?.visible;
        self.manual(vec![Op::Set(a, Value::Bool(!visible))])
    }
    /// 同じ記録に続けて書いた言葉は、入力前まで一度で戻す。
    pub fn write_note(&mut self, id: Id, memo: String, continuing: bool) -> Checked<()> {
        ensure(id.0 == Kind::Note)?;
        let depth = self.undo.len();
        self.manual(vec![Op::Set(id.at("memo"), Value::Text(memo))])?;
        if continuing && depth > 0 && self.undo.len() > depth {
            self.undo.pop();
        }
        Ok(())
    }
    pub fn manual(&mut self, ops: Vec<Op>) -> Checked<()> {
        self.apply(&self.project.batch(Origin::Screen, ops), &Grant::manual())
    }
    pub fn edit(&mut self, edit: Edit) -> Checked<()> {
        let i = self.selected()?;
        let p = &self.project;
        let l = &p.layers[i];
        let id = l.uid();
        let op = match edit {
            Edit::Add(name) => Op::Layer(
                Box::new(Layer::screen(p.next, l.stage, name, Content::Raster)),
                i + 1,
            ),
            Edit::Rename(s) => Op::Set(id.at("name"), Value::Text(s)),
            Edit::Visible(v) => Op::Set(id.at("visible"), Value::Bool(v)),
            Edit::Opacity(n) => Op::Set(id.at("opacity"), Value::Number(n as f64)),
            Edit::Move(n) => Op::Move(id, l.parent, n as i64),
            Edit::Delete => {
                let mut ops: Vec<_> = p
                    .motion
                    .keys
                    .iter()
                    .filter(|k| k.target == id)
                    .map(|k| Op::DropKey(k.id))
                    .collect();
                ops.extend(
                    p.items(Kind::Paint)
                        .filter(|i| i.link("layer") == Some(id) && i.values.contains_key("view"))
                        .map(|i| Op::Remove(i.id)),
                );
                let fixes:Set<_>=p.items(Kind::Node).filter(|i|matches!(i.values.get("element"),Some(Value::Element(owner,_)) if *owner==id)).map(|i|i.id).collect();
                if !fixes.is_empty() {
                    ops.extend(
                        p.motion
                            .keys
                            .iter()
                            .filter(|k| fixes.contains(&k.target))
                            .map(|k| Op::DropKey(k.id)),
                    );
                    ops.extend(
                        p.items(Kind::Wire)
                            .filter(|i| {
                                ["from", "to"]
                                    .iter()
                                    .any(|k| i.address(k).is_ok_and(|a| fixes.contains(&a.0)))
                            })
                            .map(|i| Op::Remove(i.id)),
                    );
                    ops.extend(fixes.into_iter().map(Op::Remove));
                }
                ops.push(Op::Remove(id));
                return self.manual(ops);
            }
            Edit::Key(t, v) => {
                Op::PutKey(Key::new(0, id.at("opacity"), t.into(), Value::Number(v)))
            }
            Edit::ChangeKey(k, t, v) => {
                ensure(p.keys(&id.at("opacity")).iter().any(|x| x.id == k))?;
                Op::PutKey(Key::new(k, id.at("opacity"), t.into(), Value::Number(v)))
            }
        };
        self.manual(vec![op])
    }
}
