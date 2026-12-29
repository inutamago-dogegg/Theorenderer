use render::effects::stack;
use std::collections::HashMap;
use theo_core::{Id as Obj, Item, Kind, Layer, Op, Project, Value, Value::Ref};

// 別作品では番号や名前が一致しても、写した側の計算を使う。
pub(super) struct Inputs {
    items: Vec<Item>,
    keys: Vec<theo_core::Key>,
    pub(super) portable: bool,
    point_layer: Option<Obj>,
}

pub(super) fn remap(item: &mut Item, ids: &HashMap<Obj, Obj>) {
    for value in item.values.values_mut() {
        let id = match value {
            Value::Address(a) => &mut a.0,
            Ref(Some(id)) => id,
            Value::Element(id, key) => {
                if let Some((slot, _)) = key.split_once(':') {
                    *key = format!("{slot}:{}", item.id.1);
                }
                id
            }
            _ => continue,
        };
        if let Some(&new) = ids.get(id) {
            *id = new;
        }
    }
}

impl Inputs {
    pub(super) fn capture<'a>(
        p: &Project,
        roots: impl Iterator<Item = &'a Item>,
        layers: &[Layer],
    ) -> Self {
        let included = |id| layers.iter().any(|l| l.uid() == id);
        let mut pending = vec![];
        for layer in layers {
            for value in layer.values.values() {
                if let Ref(Some(id)) = value
                    && id.0 == Kind::Node
                {
                    pending.push(*id);
                }
            }
            pending.extend(effect_links(p, layer.uid()).map(|i| i.id));
            pending.extend(stack(p, layer.uid()).into_iter().map(|i| i.id));
        }
        if !layers.is_empty() {
            pending.extend(p.items(Kind::Node).filter(|i| matches!(i.values.get("element"), Some(Value::Element(id, _)) if included(*id))).map(|i| i.id));
        }
        let mut portable = true;
        let mut point_layer = None;
        let mut seen = std::collections::HashSet::new();
        let mut items = vec![];
        let mut visit = |item: &Item, pending: &mut Vec<Obj>| {
            for (field, value) in &item.values {
                if (item.id.0 == Kind::EffectUse && matches!(field.as_str(), "object" | "layer"))
                    || (item.id.0 == Kind::Wire && field == "to")
                    || (item.id.0 == Kind::Correction && field == "target")
                {
                    continue;
                }
                let id = match value {
                    Ref(Some(id)) | Value::Element(id, _) => *id,
                    Value::Address(a) => a.0,
                    Value::List(_) | Value::Frames(_) => {
                        portable = false;
                        continue;
                    }
                    _ => continue,
                };
                if matches!(id.0, Kind::Node | Kind::Effect | Kind::Graph) {
                    pending.push(id);
                } else if !included(id)
                    && matches!(value, Value::Element(_, _))
                    && matches!(item.values.get("copyName"), Some(Value::Text(name)) if !name.trim().is_empty())
                {
                    if point_layer.replace(id).is_some_and(|old| old != id) {
                        portable = false;
                    }
                } else if !included(id) {
                    portable = false;
                }
            }
        };
        for root in roots {
            if root.id.0 == Kind::Node {
                pending.push(root.id);
            } else {
                visit(root, &mut pending);
            }
        }
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            let Ok(item) = p.item(id) else { continue };
            visit(item, &mut pending);
            items.push(item.clone());
            if matches!(id.0, Kind::Wire | Kind::Correction) {
                continue;
            }
            if matches!(item.values.get("op"), Some(Value::Choice(op)) if op == "array")
                && !layers.is_empty()
            {
                pending.extend(p.items(Kind::Node).filter(|n| matches!(n.values.get("element"), Some(Value::Element(owner, _)) if *owner == id)).map(|n| n.id));
            }
            for link in effect_links(p, id) {
                visit(link, &mut pending);
                seen.insert(link.id);
                items.push(link.clone());
            }
        }
        let keys = p
            .motion_keys()
            .iter()
            .filter(|k| seen.contains(&k.target))
            .cloned()
            .collect();
        Self {
            items,
            keys,
            portable,
            point_layer,
        }
    }

    pub(super) fn check_paint(&self) -> Result<(), String> {
        for item in &self.items {
            if item.id.0 == Kind::Effect
                && let Some(Value::Text(source)) = item.values.get("source")
            {
                super::calculations::check_paint(source)?;
            }
        }
        Ok(())
    }

    pub(super) fn bind_points(&self, ids: &mut HashMap<Obj, Obj>, target: Obj) {
        if let Some(source) = self.point_layer {
            ids.insert(source, target);
        }
    }

    pub(super) fn fits(&self, p: &Project, targets: &[Obj]) -> bool {
        if !self.portable {
            return false;
        }
        let Some(owner) = self.point_layer else {
            return true;
        };
        let [id] = targets else { return false };
        let Ok(layer) = p.layer(*id) else {
            return false;
        };
        let theo_core::Content::Vector(lines) = &layer.content else {
            return false;
        };
        let count = lines.iter().map(|line| line.points.len()).sum::<usize>();
        self.items
            .iter()
            .all(|item| match item.values.get("element") {
                Some(Value::Element(source, key)) if *source == owner => key
                    .split(':')
                    .next()
                    .and_then(|slot| slot.parse::<usize>().ok())
                    .is_some_and(|slot| slot < count),
                _ => true,
            })
    }

    pub(super) fn place(&self, p: &Project, ids: &mut HashMap<Obj, Obj>, ops: &mut Vec<Op>) {
        let mut next = HashMap::new();
        let mut names = std::collections::HashSet::new();
        if let Some(source) = self.point_layer
            && let Some(&target) = ids.get(&source)
        {
            for i in p.items(Kind::Node) {
                if let (Some(Value::Element(owner, key)), Some(Value::Text(name))) =
                    (i.values.get("element"), i.values.get("copyName"))
                    && *owner == target
                {
                    names.insert((
                        key.split(':').next().unwrap_or_default().to_owned(),
                        name.trim().to_owned(),
                    ));
                }
            }
        }
        for item in &self.items {
            let id = next
                .entry(item.id.0)
                .or_insert_with(|| p.next_id(item.id.0));
            ids.insert(item.id, *id);
            id.1 += 1;
        }
        for mut item in self.items.iter().cloned() {
            item.id = ids[&item.id];
            item.stage = item.stage.map(|_| p.selected_stage());
            // 単独で写した数は貼り先の点の位置や色を上書きしない。
            if let Some(Value::Element(owner, key)) = item.values.get("element")
                && self.point_layer == Some(*owner)
                && ids.contains_key(owner)
                && let Some(Value::Text(name)) = item.values.get("copyName")
            {
                let slot = key.split(':').next().unwrap_or_default().to_owned();
                let mut unique = name.trim().to_owned();
                let mut n = 2;
                while !names.insert((slot.clone(), unique.clone())) {
                    unique = format!("{} {n}", name.trim());
                    n += 1;
                }
                let owner = *owner;
                item.values.insert("copyName".into(), Value::Text(unique));
                item.values.insert(
                    "element".into(),
                    Value::Element(owner, format!("{slot}:{}", item.id.1)),
                );
            }
            remap(&mut item, ids);
            ops.push(Op::Create(item));
        }
        for mut key in self.keys.iter().cloned() {
            key.id = 0;
            key.target = ids[&key.target];
            ops.push(Op::PutKey(key));
        }
    }
}

pub(super) fn effect_links(p: &Project, id: Obj) -> impl Iterator<Item = &Item> {
    [(Kind::Wire, "to"), (Kind::Correction, "target")]
        .into_iter()
        .flat_map(move |(k, field)| {
            p.items(k)
                .filter(move |link| link.address(field).is_ok_and(|a| a.0 == id))
        })
}
