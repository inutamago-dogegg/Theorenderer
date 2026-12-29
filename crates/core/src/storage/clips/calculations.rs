use crate::{
    Addr, Cache, Editor, Id, Item, Kind as K, Op, Project, Time, Value as V, evaluate,
    fields::lookup,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod files;
pub use files::Library;
#[cfg(test)]
mod tests;

const BAD: &str = "計算の組を読み込めません。配線と値を確認してください。";
const SIZE: &str = "一組に残せる計算は128個、線は256本までです。";
const VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub input: Addr,
    pub name: String,
    pub min: f64,
    pub max: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    version: u32,
    pub name: String,
    pub controls: Vec<Control>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paint: Option<(String, f64)>,
    items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keys: Vec<crate::Key>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    frames: Vec<V>,
    sample: V,
}

fn named(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= 80 && !s.chars().any(char::is_control)
}

fn remap(item: &mut Item, ids: &BTreeMap<Id, Id>) -> Result<(), String> {
    item.id = *ids.get(&item.id).ok_or(BAD)?;
    for value in item.values.values_mut() {
        match value {
            V::Address(Addr(id, _)) | V::Element(id, _) | V::Ref(Some(id)) => {
                *id = *ids.get(id).ok_or(BAD)?
            }
            v if !v.refs().is_empty() => return Err(BAD.into()),
            _ => {}
        }
    }
    Ok(())
}

impl Group {
    pub fn paint(name: String, source: String, x: f64) -> Result<Self, String> {
        let group = Self {
            version: VERSION,
            name,
            paint: Some((source, x)),
            controls: vec![],
            items: vec![],
            keys: vec![],
            frames: vec![],
            sample: V::Number(x),
        };
        group.check()?;
        Ok(group)
    }
    pub fn function(&self) -> Option<(&str, f64)> {
        self.paint.as_ref().map(|(s, x)| (s.as_str(), *x))
    }

    fn place_paint(
        &self,
        editor: &mut Editor,
        targets: &[Id],
        source: &str,
        x: f64,
    ) -> Result<Vec<Id>, String> {
        let p = editor.project();
        let stage = p.selected_stage();
        if targets.is_empty() {
            return Err("掛ける先を選んでください。".into());
        }
        let def = p.next_id(K::Effect);
        let mut ops = vec![Op::Create(
            Item::new(def, None)
                .with("type", V::Text("paint".into()))
                .with("name", V::Text(self.name.clone()))
                .with("source", V::Text(source.into())),
        )];
        let mut id = p.next_id(K::EffectUse);
        let mut ids = vec![];
        for &target in targets {
            let mut usage = Item::new(id, Some(stage))
                .with("effect", V::Ref(Some(def)))
                .with(
                    "phase",
                    V::Choice(
                        if target.0 == K::Object {
                            "surface"
                        } else {
                            "image"
                        }
                        .into(),
                    ),
                )
                .with("paintX", V::Number(x))
                .with("color", V::Color([1.; 4]))
                .with("paintU", V::Number(0.5))
                .with("paintV", V::Number(0.5))
                .with("strength", V::Number(1.))
                .with("enabled", V::Bool(true));
            match target.0 {
                K::Object | K::Layer if p.stage_of(target)? == Some(stage) => {
                    usage = usage.with(
                        if target.0 == K::Object {
                            "object"
                        } else {
                            "layer"
                        },
                        V::Ref(Some(target)),
                    );
                }
                K::Stage if target == stage => (),
                _ => return Err("物かレイヤーか絵全体を選んでください。".into()),
            }
            usage.order = p
                .items(K::EffectUse)
                .filter(|i| i.link("object").or(i.link("layer")).or(i.stage) == Some(target))
                .map(|i| i.order)
                .max()
                .map_or(0, |n| n.saturating_add(1));
            ops.push(Op::Create(usage));
            ids.push(id);
            id.1 += 1;
        }
        editor.manual(ops)?;
        Ok(ids)
    }

    pub fn capture_motion(p: &Project, start: Id) -> Result<Self, String> {
        Self::capture_inner(p, start, p.workspace.time.into(), vec![], true)
    }

    /// 選んだ計算から線を両方向にたどる。絵や形の先へは進まない。
    pub fn capture(
        p: &Project,
        start: Id,
        at: Time,
        controls: Vec<Control>,
    ) -> Result<Self, String> {
        Self::capture_inner(p, start, at, controls, false)
    }

    fn capture_inner(
        p: &Project,
        start: Id,
        at: Time,
        mut controls: Vec<Control>,
        animated: bool,
    ) -> Result<Self, String> {
        if controls.len() > 128 {
            return Err("公開する値は128個までです。".into());
        }
        if start.0 != K::Node || !at.valid() {
            return Err(BAD.into());
        }
        let stage = p.stage_of(start)?.ok_or(BAD)?;
        let mut selected = BTreeSet::from([start]);
        let mut wires = BTreeSet::new();
        loop {
            let before = selected.len();
            for w in p.items(K::Wire) {
                let a = w.address("from")?.0;
                let b = w.address("to")?.0;
                if selected.contains(&a) || selected.contains(&b) {
                    wires.insert(w.id);
                    selected.extend([a, b].into_iter().filter(|id| id.0 == K::Node));
                    if selected.len() > 128 || wires.len() > 256 {
                        return Err(SIZE.into());
                    }
                }
            }
            if before == selected.len() {
                break;
            }
        }
        let mut ids = BTreeMap::new();
        let mut items = vec![];
        let mut output = start.at("out");
        let mut name = format!("計算 {}個", selected.len());
        let mut slots = 0;
        let mut graphs = BTreeSet::new();
        for &id in selected.iter().chain(&wires) {
            let original = p.item(id)?;
            if original.stage != Some(stage) {
                return Err(BAD.into());
            }
            if let Some(graph) = original.link("graph") {
                graphs.insert(graph);
            }
            if let Ok(dest) = original.address("to")
                && dest.0.0 != K::Node
            {
                name = format!("{}を動かす", lookup(dest)?.label);
                output = original.address("from")?.clone();
            }
            for value in original.values.values() {
                if let V::Address(a) = value
                    && a.0.0 != K::Node
                {
                    ids.entry(a.0).or_insert_with(|| {
                        slots += 1;
                        Id(a.0.0, slots)
                    });
                }
            }
        }
        for (n, &id) in graphs.iter().chain(&selected).chain(&wires).enumerate() {
            ids.insert(id, Id(id.0, n as u64 + 1));
            let original = p.item(id)?;
            if !original.extra.is_empty() {
                return Err("この版で扱えない項目が含まれています。".into());
            }
            let mut item = original.clone();
            item.stage = None;

            items.push(item);
        }
        for item in &mut items {
            remap(item, &ids)?;
        }
        let mut keys = vec![];
        let mut key_ids = BTreeMap::new();
        for key in p
            .motion_keys()
            .iter()
            .filter(|k| selected.contains(&k.target))
        {
            let mut key = key.clone();
            key.target = ids[&key.target];
            key_ids.insert(key.id, keys.len() as u64 + 1);
            key.id = keys.len() as u64 + 1;
            keys.push(key);
        }
        for k in &mut keys {
            if let Some(a) = k.accent.as_mut() {
                a.after = a.after.and_then(|id| key_ids.get(&id).copied());
            }
        }
        for c in &mut controls {
            c.input.0 = *ids.get(&c.input.0).ok_or(BAD)?;
        }
        let mut cache = Cache::default();
        let sample = evaluate(p, stage, at, &mut cache)?
            .values
            .get(&output)
            .ok_or(BAD)?
            .value
            .clone();
        let mut group = Self {
            paint: None,
            version: VERSION,
            name,
            controls,
            items,
            keys,
            frames: vec![],
            sample,
        };
        if animated {
            let wired: BTreeSet<_> = group
                .items
                .iter()
                .filter_map(|i| i.address("to").ok().cloned())
                .chain(group.keys.iter().map(crate::Key::addr))
                .collect();
            for node in group.items.iter().filter(|i| i.id.0 == K::Node) {
                let wave =
                    matches!(node.values.get("op"),Some(V::Choice(s)) if s=="wave" || s=="cycle");
                for field in [
                    "period", "input", "offset", "phase", "other", "speed", "ratio", "low", "high",
                    "min", "max",
                ] {
                    let input = node.id.at(field);
                    if wired.contains(&input)
                        || !(node.values.contains_key(field) || wave && field == "period")
                    {
                        continue;
                    }
                    let label = match field {
                        "period" if wave => "速さ",
                        "input" => match node.values.get("op") {
                            Some(V::Choice(op)) => match op.as_str() {
                                "wave" => "振れ幅",
                                "cycle" => "開き幅",
                                "flow" => "速さ",
                                "spring" => "目標",
                                "noise" => "量",
                                _ => "値",
                            },
                            _ => "値",
                        },
                        _ => lookup(&input)?.label,
                    };
                    group.controls.push(Control {
                        input,
                        name: label.into(),
                        min: if field == "period" {
                            f64::MIN_POSITIVE
                        } else {
                            -f64::MAX
                        },
                        max: f64::MAX,
                    });
                }
            }
            for n in 0..32 {
                if let Ok(frame) = evaluate(p, stage, (n as f64 / 12.).into(), &mut cache)
                    && let Some(v) = frame.values.get(&output)
                {
                    group.frames.push(v.value.clone());
                }
            }
        }
        group.check()?;
        Ok(group)
    }

    /// 同じ番号のつなぎ口には同じ物を割り当てる。
    pub fn sockets(&self) -> Vec<Addr> {
        self.items
            .iter()
            .flat_map(|i| i.values.values())
            .filter_map(|v| match v {
                V::Address(a) if a.0.0 != K::Node => Some(a.clone()),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn initial(&self, c: &Control) -> Result<f64, String> {
        let i = self.items.iter().find(|i| i.id == c.input.0).ok_or(BAD)?;
        Ok(i.values
            .get(&c.input.1)
            .or(lookup(&c.input)?.initial.as_ref())
            .ok_or(BAD)?
            .number()?)
    }

    fn check(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err("この版の計算には対応していません。".into());
        }
        if !named(&self.name)
            || self.controls.len() > 128
            || self.items.len() > 512
            || !matches!(&self.sample, V::Color(_) | V::Number(_))
        {
            return Err(BAD.into());
        }
        if let Some((source, x)) = self.function() {
            return if source.trim().is_empty()
                || source.len() > 65536
                || !(x as f32).is_finite()
                || !self.items.is_empty()
                || !self.controls.is_empty()
                || !self.keys.is_empty()
                || !self.frames.is_empty()
            {
                Err(BAD.into())
            } else {
                Ok(())
            };
        }
        let ids: BTreeSet<_> = self.items.iter().map(|i| i.id).collect();
        let count = |k| ids.iter().filter(|id| id.0 == k).count();
        if ids.len() != self.items.len()
            || !(1..=128).contains(&count(K::Node))
            || count(K::Wire) > 256
            || count(K::Graph) > 128
        {
            return Err(BAD.into());
        }
        if self.frames.len() > 48
            || self
                .frames
                .iter()
                .any(|v| !matches!(v, V::Number(_) | V::Color(_)))
        {
            return Err(BAD.into());
        }
        for (index, key) in self.keys.iter().enumerate() {
            if key.id != index as u64 + 1
                || key
                    .accent
                    .as_ref()
                    .and_then(|a| a.after)
                    .is_some_and(|id| id == 0 || id > self.keys.len() as u64)
            {
                return Err(BAD.into());
            }
            if key.target.0 != K::Node
                || !ids.contains(&key.target)
                || !key.time.valid()
                || !key.value.refs().is_empty()
                || !key.extra.is_empty()
            {
                return Err(BAD.into());
            }
            lookup(&key.addr())?.check(&key.value)?;
        }
        let mut used = BTreeSet::new();
        for i in &self.items {
            if !matches!(i.id.0, K::Graph | K::Node | K::Wire)
                || i.stage.is_some()
                || !i.extra.is_empty()
            {
                return Err(BAD.into());
            }
            if i.id.0 == K::Node && (!i.values.contains_key("op") || i.values.contains_key("out")) {
                return Err(BAD.into());
            }
            if i.id.0 == K::Wire {
                let from = i.address("from")?;
                let to = i.address("to")?;
                if (from.0.0 != K::Node && to.0.0 != K::Node) || !used.insert(to.clone()) {
                    return Err(BAD.into());
                }
            }
            for (key, v) in &i.values {
                lookup(&i.id.at(key))?.check(v)?;
                if let V::Address(a) = v {
                    lookup(a)?;
                    if a.0.0 != K::Node {
                        if !(1..=640).contains(&a.0.1) || matches!(a.0.0, K::Graph | K::Wire) {
                            return Err(BAD.into());
                        }
                        continue;
                    }
                }
                if v.refs().iter().any(|id| !ids.contains(id)) {
                    return Err(BAD.into());
                }
            }
        }
        for c in &self.controls {
            let field = lookup(&c.input)?;
            if c.input.0.0 != K::Node
                || c.input.1 == "out"
                || !named(&c.name)
                || !used.insert(c.input.clone())
                || !c.min.is_finite()
                || !c.max.is_finite()
                || !(c.min..=c.max).contains(&self.initial(c)?)
            {
                return Err(BAD.into());
            }
            field.check(&V::Number(c.min))?;
            field.check(&V::Number(c.max))?;
        }
        Ok(())
    }

    /// 指定のない値は保存時のまま。全ての変更を一度で取り消せる。
    pub fn place(
        &self,
        editor: &mut Editor,
        targets: &[Id],
        values: &[f64],
    ) -> Result<Vec<Id>, String> {
        self.check()?;
        if let Some((source, x)) = self.function() {
            return self.place_paint(editor, targets, source, x);
        }
        let p = editor.project();
        let stage = p.selected_stage();
        let mut ids = BTreeMap::new();
        for a in self.sockets() {
            let label = lookup(&a)?.label;
            let target = targets
                .get(a.0.1 as usize - 1)
                .copied()
                .ok_or_else(|| format!("「{label}」をつなぐ物を選んでください。"))?;
            let dest = target.at(&a.1);
            if target.0 != a.0.0
                || p.stage_of(target)?.is_some_and(|s| s != stage)
                || p.read_value(&dest).is_err()
            {
                return Err(format!("選んだ物に対応する「{label}」がありません。"));
            }
            ids.insert(a.0, target);
        }
        let mut next = BTreeMap::new();
        let mut nodes = vec![];
        for i in &self.items {
            let id = next.entry(i.id.0).or_insert_with(|| p.next_id(i.id.0));
            ids.insert(i.id, *id);
            if id.0 == K::Node {
                nodes.push(*id);
            }
            id.1 = id.1.checked_add(1).ok_or(BAD)?;
        }
        let mut items = self.items.clone();
        if values.len() > self.controls.len() {
            return Err(BAD.into());
        }
        for (c, &v) in self.controls.iter().zip(values) {
            if !(c.min..=c.max).contains(&v) {
                return Err(format!(
                    "「{}」は{}〜{}で入力してください。",
                    c.name, c.min, c.max
                ));
            }
            items
                .iter_mut()
                .find(|i| i.id == c.input.0)
                .ok_or(BAD)?
                .values
                .insert(c.input.1.clone(), V::Number(v));
        }
        let mut ops = Vec::new();
        for mut i in items {
            if i.id.0 == K::Node {
                let controls: Vec<_> = self.controls.iter().filter(|c| c.input.0 == i.id).collect();
                i.values.remove("shelfControls");
                if !controls.is_empty() {
                    i.values.insert(
                        "shelfControls".into(),
                        V::Text(serde_json::to_string(&controls).map_err(|_| BAD)?),
                    );
                }
            }
            remap(&mut i, &ids)?;
            i.stage = Some(stage);
            if i.id.0 == K::Wire && p.items(K::Wire).any(|w| w.address("to") == i.address("to")) {
                return Err("すでに計算がつながっています。別の物を選んでください。".into());
            }
            ops.push(Op::Create(i));
        }
        let mut last = p.motion.last_id;
        let base = last;
        for mut key in self.keys.clone() {
            if let Some(a) = key.accent.as_mut()
                && let Some(id) = a.after
            {
                a.after = Some(base.checked_add(id).ok_or(BAD)?);
            }
            last = last.checked_add(1).ok_or(BAD)?;
            key.id = last;
            key.target = ids[&key.target];
            ops.push(Op::PutKey(key));
        }
        editor.manual(ops)?;
        Ok(nodes)
    }

    /// 保存したコマの出力。色は色面、数は中心から左右に伸びる棒で表す。
    pub fn thumbnail(&self) -> Vec<crate::Pixel> {
        self.thumbnail_at(0)
    }
    pub fn thumbnail_at(&self, index: usize) -> Vec<crate::Pixel> {
        let mut pixels = vec![[29, 34, 44, 255]; 96 * 48];
        match *self
            .frames
            .get(index % self.frames.len().max(1))
            .unwrap_or(&self.sample)
        {
            V::Color(c) => pixels.fill(c.map(|x| (x.clamp(0., 1.) * 255.).round() as u8)),
            V::Number(n) => {
                let end = (48. + 45. * (n.asinh() / 4.).tanh()).round() as usize;
                for y in 6..42 {
                    pixels[y * 96 + 48] = [140, 150, 160, 255];
                    if (17..31).contains(&y) {
                        pixels[y * 96 + end.min(48)..=y * 96 + end.max(48)]
                            .fill([110, 221, 199, 255]);
                    }
                }
            }
            _ => {}
        }
        pixels
    }
}
