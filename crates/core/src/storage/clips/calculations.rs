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
    items: Vec<Item>,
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
    /// 選んだ計算から線を両方向にたどる。絵や形の先へは進まない。
    pub fn capture(
        p: &Project,
        start: Id,
        at: Time,
        mut controls: Vec<Control>,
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
        if p.motion_keys()
            .iter()
            .any(|k| selected.contains(&k.addr().0))
        {
            return Err("キーの付いた計算は棚に残せません。".into());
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
        let group = Self {
            version: VERSION,
            name,
            controls,
            items,
            sample,
        };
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
        let ids: BTreeSet<_> = self.items.iter().map(|i| i.id).collect();
        let count = |k| ids.iter().filter(|id| id.0 == k).count();
        if ids.len() != self.items.len()
            || !(1..=128).contains(&count(K::Node))
            || count(K::Wire) > 256
            || count(K::Graph) > 128
        {
            return Err(BAD.into());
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
            remap(&mut i, &ids)?;
            i.stage = Some(stage);
            if i.id.0 == K::Wire && p.items(K::Wire).any(|w| w.address("to") == i.address("to")) {
                return Err("すでに計算がつながっています。別の物を選んでください。".into());
            }
            ops.push(Op::Create(i));
        }
        editor.manual(ops)?;
        Ok(nodes)
    }

    /// 保存したコマの出力。色は色面、数は中心から左右に伸びる棒で表す。
    pub fn thumbnail(&self) -> Vec<crate::Pixel> {
        let mut pixels = vec![[29, 34, 44, 255]; 96 * 48];
        match self.sample {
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
