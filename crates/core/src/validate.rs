use super::*;
use fields::lookup;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
pub(crate) fn ensure(v: bool) -> Checked<()> {
    if v { Ok(()) } else { Err(INVALID) }
}

fn acyclic<T: Ord + Clone>(edges: &Map<T, Set<T>>) -> Checked<()> {
    let mut counts = Map::new();
    for (a, bs) in edges {
        counts.entry(a).or_insert(0usize);
        for b in bs {
            *counts.entry(b).or_insert(0) += 1
        }
    }
    let mut ready: Vec<_> = counts
        .iter()
        .filter_map(|(a, n)| (*n == 0).then_some(*a))
        .collect();
    let mut left = counts.len();
    while let Some(a) = ready.pop() {
        left -= 1;
        if let Some(bs) = edges.get(a) {
            for b in bs {
                let n = counts.get_mut(b).unwrap();
                *n -= 1;
                if *n == 0 {
                    ready.push(b)
                }
            }
        }
    }
    if left != 0 { Err(CYCLE) } else { Ok(()) }
}
impl Project {
    pub fn validate(&self) -> Checked<()> {
        use Kind as K;
        ensure(
            self.revision < u64::MAX
                && self.next < u64::MAX
                && self.items(K::Stage).next().is_some()
                && !self.layers.is_empty()
                && self.fps.is_none_or(|t| t.valid() && t.seconds() > 0.),
        )?;
        let mut ids = Set::new();
        let mut edges = Map::<Id, Set<Id>>::new();
        let mut last = Map::new();
        for l in &self.layers {
            let id = l.uid();
            ensure(l.id > 0 && l.id < self.next && ids.insert(id) && l.stage.0 == K::Stage)?;
            self.item(l.stage)?;
            if l.extra.contains_key("sourceStage") {
                let source = l.stage_source().ok_or(INVALID)?;
                self.item(source)?;
                ensure(l.content == Content::Image)?;
                edges.entry(l.stage).or_default().insert(source);
            }
            if let Some(parent) = l.parent {
                let folder = self.layer(parent)?;
                ensure(folder.content == Content::Folder && folder.stage == l.stage)?;
                edges.entry(parent).or_default().insert(id);
            }
            if let Some(mask) = l.mask {
                ensure(self.layer(mask)?.stage == l.stage)?;
                edges.entry(id).or_default().insert(mask);
            }
            if l.clip {
                let below = *last.get(&(l.stage, l.parent)).ok_or(MISSING)?;
                edges.entry(id).or_default().insert(below);
            }
            last.insert((l.stage, l.parent), id);
            if let Content::Vector(lines) = &l.content {
                let mut seen = Set::new();
                for line in lines {
                    ensure(
                        line.id != 0
                            && seen.insert(line.id)
                            && line.ink.spacing.is_finite()
                            && line.ink.scatter.is_finite()
                            && line.ink.mix.is_finite()
                            && line.ink.pressure.iter().flatten().all(|x| x.is_finite()),
                    )?;
                    if let Some(image) = line.ink.image {
                        ensure(image.0 == K::Asset)?;
                        self.asset_file(image)?;
                    }
                    for p in &line.points {
                        ensure(
                            p.width >= 0.
                                && p.width.is_finite()
                                && (0.0..=1.).contains(&p.density)
                                && p.xy
                                    .iter()
                                    .chain(p.handles.iter().flatten())
                                    .all(|x| x.is_finite()),
                        )?
                    }
                }
            }
            self.validate_values(id, &l.values)?;
            if l.is_gradient() {
                ensure(crate::gradient::Gradient::read(|k| l.values.get(k)).is_some())?;
            }
        }
        for (&id, variant) in &self.variants {
            ensure(
                self.item(id)?.stage == variant.batch.stage
                    && variant.base.project_id == self.project_id,
            )?;
            let mut accepted = Set::new();
            for record in &variant.history {
                for n in &record.items {
                    ensure(accepted.insert(*n) && variant.batch.ops.iter().any(|(k, _)| k == n))?;
                }
            }
        }
        let mut corrected = Set::new();
        let mut names = Set::new();
        for (&id, i) in &self.world.items {
            ensure(
                id.1 != 0
                    && id == i.id
                    && ids.insert(id)
                    && id.1 <= self.issued.get(&id.0).copied().unwrap_or(0),
            )?;
            if let Some(s) = i.stage {
                ensure(s.0 == K::Stage)?;
                self.item(s)?;
            } else {
                ensure(matches!(
                    id.0,
                    K::Stage
                        | K::Asset
                        | K::Material
                        | K::Effect
                        | K::Reference
                        | K::Note
                        | K::Measurement
                        | K::Graph
                        | K::Node
                        | K::Wire
                ))?
            }
            self.validate_values(id, &i.values)?;
            let required = |k: &str| i.link(k).ok_or(MISSING);
            match id.0 {
                K::Stage => {
                    let (w, h) = self.stage_size(id);
                    ensure(w > 0 && h > 0 && w.checked_mul(h).is_some())?;
                    ensure(i.stage.is_none())?;
                    let has = self.items(K::Camera).any(|c| c.stage == Some(id));
                    ensure(
                        i.link("camera").is_some() == has
                            && (!self.layers_in(id).any(|l| l.content == Content::Scene3D) || has),
                    )?;
                }
                K::Camera => ensure(
                    self.read_value(&id.at("near"))?.number()?
                        < self.read_value(&id.at("far"))?.number()?,
                )?,
                K::Object => {
                    if let Some(mix) = motion_mix::read(i)? {
                        for src in mix.0.iter().filter_map(|c| c.source) {
                            ensure(
                                self.item(src)?.values.get("type")
                                    == Some(&Value::Choice("glb".into())),
                            )?;
                        }
                    }
                    if let Some(p) = i.link("parent") {
                        edges.entry(id).or_default().insert(p);
                    }
                    if i.values.get("shape") == Some(&Value::Choice("glb".into())) {
                        let m = required("model")?;
                        ensure(
                            self.item(m)?.values.get("type") == Some(&Value::Choice("glb".into())),
                        )?;
                    }
                }
                K::Binding => {
                    required("material")?;
                    required("object")?;
                }
                K::EffectUse => {
                    required("effect")?;
                    if let (Some(owner), Some(mask)) = (i.link("layer"), i.link("mask")) {
                        edges.entry(owner).or_default().insert(mask);
                    }
                }
                K::Note => {
                    required("reference")?;
                }
                K::Reference => {
                    ensure(
                        i.link("asset").is_some()
                            || crate::storage::clips::missing(i)
                            || (matches!(i.values.get("type"), Some(Value::Choice(t)) if t == "web")
                                && matches!(i.values.get("source"), Some(Value::Text(url)) if url.starts_with("https://")))
                            || matches!(i.values.get("path"),Some(Value::Text(p)) if !p.trim().is_empty())
                            || matches!(i.values.get("frames"),Some(Value::List(ids)) if !ids.is_empty()),
                    )?;
                }
                K::Asset => {
                    let data = self.asset_file(id)?;
                    ensure(
                        i.values.get("bytes") == Some(&Value::Int(data.bytes as i64))
                            && i.values.contains_key("type"),
                    )?;
                }
                K::Correction => {
                    let a = i.address("target")?;
                    ensure(lookup(a)?.correction)?;
                    let d = i.values.get("delta").ok_or(MISSING)?;
                    ensure(
                        std::mem::discriminant(&self.read_value(a)?) == std::mem::discriminant(d),
                    )?;
                }
                K::Node => {
                    crate::eval::dynamics::range::validate_range(i)?;
                    ensure(i.values.contains_key("op") && !i.values.contains_key("out"))?;
                    for field in ["bake", "previousBake"] {
                        if let Some(Value::Points(frames)) = i.values.get(field) {
                            ensure(frames.len() <= crate::eval::dynamics::LIMIT + 1)?;
                        }
                    }
                    if matches!(i.values.get("op"),Some(Value::Choice(kind)) if kind=="adjust") {
                        let Some(Value::Element(owner, key)) = i.values.get("element") else {
                            return Err(INVALID);
                        };
                        let (index, extra) = key
                            .split_once(':')
                            .map_or((key.as_str(), None), |(a, b)| (a, Some(b)));
                        let slot = index.parse::<i64>().map_err(|_| INVALID)?;
                        if let Some(n) = extra {
                            ensure(n == id.1.to_string())?;
                        }
                        if let Some(Value::Text(name)) = i.values.get("copyName")
                            && !name.trim().is_empty()
                        {
                            ensure(names.insert((*owner, slot, name.trim())))?;
                        } else {
                            ensure(extra.is_none())?;
                        }
                        ensure(
                            (-1000000000..=1000010000).contains(&slot)
                                && index == slot.to_string()
                                && corrected.insert((*owner, key)),
                        )?;
                        ensure(match owner.0 {
                            K::Layer => {
                                matches!(self.layer(*owner)?.content, crate::Content::Vector(_))
                            }
                            K::Node => {
                                matches!(self.item(*owner)?.values.get("op"),Some(Value::Choice(kind)) if kind=="array")
                            }
                            _ => false,
                        })?;
                    } else {
                        ensure(!i.values.contains_key("element"))?;
                    }
                    if matches!(i.values.get("op"), Some(Value::Choice(op)) if op == "hlsl") {
                        ensure(
                            matches!(i.values.get("source"), Some(Value::Text(src)) if crate::formula::valid_source(src)),
                        )?;
                    }
                }
                K::Variant => {
                    ensure(self.variants.contains_key(&id))?;
                }
                K::Wire => {
                    i.address("from")?;
                    i.address("to")?;
                }
                K::Layer | K::Key => return Err(INVALID),
                _ => {}
            }
        }
        acyclic(&edges)?;
        let mut seen = Set::new();
        self.motion.check_links()?;
        for k in self.motion.keys.iter() {
            ensure(k.id > 0 && k.id <= self.motion.last_id && seen.insert(k.id) && k.time.valid())?;
            self.stage_of(k.target)?;
            let f = lookup(&k.addr())?;
            ensure(f.key)?;
            f.check(&k.value)?;
            if k.target.0 == K::Correction {
                ensure(
                    std::mem::discriminant(&self.read_value(&k.addr())?)
                        == std::mem::discriminant(&k.value),
                )?;
            }
            for id in k.value.refs() {
                self.check_link(k.target, id)?
            }
            if let Curve::Bezier([a, b]) = k.curve {
                ensure(
                    [a, b].iter().flatten().all(|x| x.is_finite())
                        && (0.0..=1.).contains(&a[0])
                        && (a[0]..=1.).contains(&b[0]),
                )?
            }
        }
        ensure(self.motion.keys.windows(2).all(|w| {
            w[0].addr() < w[1].addr()
                || w[0].addr() == w[1].addr() && w[0].time.compare(w[1].time).is_lt()
        }))?;
        let plan = crate::eval::Plan::new(self)?;
        acyclic(&plan.down)
    }
    fn check_link(&self, from: Id, to: Id) -> Checked<()> {
        if let Some(s) = self.stage_of(to)? {
            ensure(self.stage_of(from)? == Some(s))?
        }
        Ok(())
    }
    fn validate_values(&self, id: Id, vs: &Map<String, Value>) -> Checked<()> {
        if matches!(vs.get("typesetting"), Some(Value::Text(s)) if !s.is_empty()) {
            crate::typography::Settings::read(vs)?;
        }
        for (n, v) in vs {
            lookup(&id.at(n))?.check(v)?;
            if n == "pattern"
                && let Value::Ref(Some(owner)) = v
            {
                ensure(
                    matches!(self.item(*owner)?.values.get("op"),Some(Value::Choice(kind)) if kind=="array"),
                )?;
            }
            if let Value::Address(a) = v {
                lookup(a)?;
            }
            for r in v.refs() {
                self.check_link(id, r)?
            }
        }
        if let (Some(Value::Time(a)), Some(Value::Time(b))) = (vs.get("start"), vs.get("end")) {
            ensure(a.compare(*b).is_le())?
        }
        Ok(())
    }
}
