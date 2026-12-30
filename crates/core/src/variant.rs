use super::*;
use std::collections::BTreeSet as Set;
use validate::ensure;
pub const CONFLICT: &str = "同じ所が変更されています。もう一度見比べてください。";
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Adoption {
    pub items: Set<u64>,
    pub revision: u64,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub extra: Extra,
    pub base: Arc<Project>,
    pub batch: Batch,
    pub history: Vec<Adoption>,
    pub groups: BTreeMap<String, Vec<u64>>,
}
impl Batch {
    pub fn decode(data: &[u8]) -> Checked<Self> {
        let mut v: serde_json::Value = serde_json::from_slice(data).map_err(|_| INVALID)?;
        // 旧提案の番号なしの操作を、元の順で採番する。
        if v["op_version"] == 0 {
            let ops = v["ops"].as_array_mut().ok_or(INVALID)?;
            for (n, o) in ops.iter_mut().enumerate() {
                *o = serde_json::json!([n + 1, o.take()]);
            }
            v["op_version"] = 1.into();
        }
        if v["op_version"] != 1 {
            return Err("新しい版で作られています。");
        }
        serde_json::from_value(v).map_err(|_| INVALID)
    }
}
fn trial_grant(b: &Batch) -> Grant {
    Grant {
        origin: b.origin,
        scope: b.scope.clone(),
        fixed: b.fixed.clone(),
        direct: false,
    }
}
impl Variant {
    pub fn overlay(&self) -> Checked<Project> {
        self.base
            .trial(&self.batch, &trial_grant(&self.batch), true)
    }
    fn accepted(&self, k: u64) -> bool {
        self.history.iter().any(|h| h.items.contains(&k))
    }
    pub fn required(&self, selection: &Set<u64>) -> Checked<Set<u64>> {
        let mut needed = selection.clone();
        ensure(
            !selection.is_empty()
                && selection
                    .iter()
                    .all(|n| !self.accepted(*n) && self.batch.ops.iter().any(|(k, _)| k == n)),
        )?;
        if self
            .batch
            .extra
            .get("recipeStep")
            .is_some_and(|flag| flag == true)
        {
            needed.extend(self.batch.ops.iter().map(|(n, _)| *n));
        }
        loop {
            let count = needed.len();
            let mut refs = Set::new();
            let mut addresses = Set::new();
            // 位置は先行する移動の後の番号。途中だけを採って別のレイヤーを動かさない。
            let mut follows_move = false;
            let mut follows_layer = false;
            for (k, op) in self.batch.ops.iter().rev() {
                let id = op.target(&self.base)?;
                let depends = (self.batch.origin == Origin::Ai
                    && ((follows_move && matches!(op, Op::Move(Id(Kind::Layer, _), ..)))
                        || (follows_layer && matches!(op, Op::Layer(..)))))
                    || refs.contains(&id)
                    || match op {
                        Op::Set(a, _) | Op::Clear(a) => addresses.contains(a),
                        _ => false,
                    };
                if depends && !self.accepted(*k) {
                    needed.insert(*k);
                }
                if !needed.contains(k) {
                    continue;
                }
                match op {
                    Op::Create(i) | Op::Imported(i, _) => {
                        for v in i.values.values() {
                            refs.extend(v.refs())
                        }
                        refs.extend(i.stage);
                    }
                    Op::Set(a, v) => {
                        addresses.insert(a.clone());
                        refs.extend(v.refs());
                    }
                    Op::PutKey(key) => {
                        addresses.insert(key.addr());
                        refs.extend(key.value.refs());
                    }
                    Op::Move(_, parent, _) => {
                        follows_move |= id.0 == Kind::Layer;
                        refs.extend(parent);
                    }
                    Op::Layer(l, _) => {
                        follows_layer = true;
                        refs.insert(l.stage);
                        if matches!(l.values.get("panel_kind"),Some(Value::Text(kind)) if kind=="row")
                        {
                            for (n, child) in &self.batch.ops {
                                if matches!(child,Op::Layer(layer,_) if layer.parent == Some(id))
                                    && !self.accepted(*n)
                                {
                                    needed.insert(*n);
                                }
                            }
                        }
                        refs.extend(l.parent);
                        refs.extend(l.mask);
                        refs.extend(l.values.values().flat_map(Value::refs));
                        if let Content::Vector(lines) = &l.content {
                            refs.extend(lines.iter().filter_map(|l| l.ink.image));
                        }
                    }
                    _ => {}
                }
                for (key, prior) in &self.batch.ops {
                    if matches!(prior, Op::Create(_) | Op::Imported(..) | Op::Layer(..))
                        && prior.target(&self.base)? == id
                        && !self.accepted(*key)
                    {
                        needed.insert(*key);
                    }
                }
            }
            for (n, op) in &self.batch.ops {
                if !self.accepted(*n)
                    && matches!(op, Op::Create(_) | Op::Imported(..) | Op::Layer(..))
                    && refs.contains(&op.target(&self.base)?)
                {
                    needed.insert(*n);
                }
            }
            if count == needed.len() {
                break;
            }
        }
        Ok(needed.difference(selection).copied().collect())
    }
    fn conflicts(&self, current: &Project, o: &Op, preview: &Project) -> Checked<bool> {
        let id = o.target(&self.base)?;
        let same = |a: &Addr| {
            current.read_value(a) == self.base.read_value(a)
                || current.read_value(a) == preview.read_value(a)
        };
        let changed = |id: Id| {
            if id.0 == Kind::Layer {
                current.layer(id) != self.base.layer(id) && current.layer(id) != preview.layer(id)
            } else {
                current.item(id) != self.base.item(id) && current.item(id) != preview.item(id)
            }
        };
        let key = |p: &Project, n: u64| p.motion.keys.iter().find(|k| k.id == n).cloned();
        let conflict = match o {
            Op::Set(a, v) => !same(a) || v.refs().into_iter().any(changed),
            Op::Clear(a) => {
                !same(a)
                    || self
                        .base
                        .item(id)
                        .ok()
                        .and_then(|i| fields::inherit(i, &a.1))
                        .is_some_and(|base| !same(&base))
            }
            Op::Stop(a, _) => !same(a) || current.keys(a) != self.base.keys(a),
            Op::PutKey(k) => {
                key(current, k.id) != key(&self.base, k.id)
                    && key(current, k.id) != key(preview, k.id)
                    || current
                        .keys(&k.addr())
                        .iter()
                        .any(|other| other.id != k.id && other.time.compare(k.time).is_eq())
            }
            Op::DropKey(n) => key(current, *n) != key(&self.base, *n),
            Op::Lines(id, _) => current.layer(*id)?.content != self.base.layer(*id)?.content,
            Op::TimedPixels(id, _) => changed(*id),
            Op::PatchTiles(id, patch) => {
                let base = self.base.layer(*id)?;
                let layer = current.layer(*id)?;
                patch.iter().any(|(k, t)| {
                    layer.tiles.get(k) != base.tiles.get(k) && layer.tiles.get(k) != Some(t)
                })
            }
            Op::Create(i) | Op::Imported(i, _) => {
                current.item(id).is_ok() || i.values.values().flat_map(Value::refs).any(changed)
            }
            Op::Layer(l, _) => current.layer(l.uid()).is_ok(),
            Op::Move(_, parent, _) => {
                changed(id)
                    || parent.is_some_and(changed)
                    || (id.0 == Kind::Layer
                        && self.batch.origin == Origin::Ai
                        && current
                            .layers()
                            .iter()
                            .map(|l| (l.uid(), l.parent, l.fixed, l.clip))
                            .ne(self
                                .base
                                .layers()
                                .iter()
                                .map(|l| (l.uid(), l.parent, l.fixed, l.clip))))
            }
            Op::Remove(_) => changed(id),
        };
        Ok(conflict)
    }
}
impl Editor {
    /// 採用した操作の内容を変えず、手で作った案の一項目だけを直す。
    pub fn revise_variant(&mut self, id: Id, op: Op) -> Checked<()> {
        ensure(self.active.is_none())?;
        let mut next = self.project.clone();
        let v = Arc::make_mut(next.variants.get_mut(&id).ok_or(MISSING)?);
        ensure(v.batch.origin == Origin::Screen && v.history.is_empty())?;
        let target = match &op {
            Op::Set(a, _) => a.0,
            Op::PutKey(k)
                if k.id != 0
                    && v.base
                        .keys(&k.addr())
                        .iter()
                        .any(|old| old.id == k.id && old.time == k.time) =>
            {
                k.target
            }
            _ => return Err(INVALID),
        };
        ensure(!self.project.fixed().contains(&target))?;
        let unchanged = match &op {
            Op::Set(a, value) => v.base.read_value(a).as_ref() == Ok(value),
            Op::PutKey(k) => v.base.keys(&k.addr()).contains(k),
            _ => false,
        };
        if let Some(index) = v.batch.ops.iter().position(|(_, old)| match (old, &op) {
            (Op::Set(a, _), Op::Set(b, _)) => a == b,
            (Op::PutKey(a), Op::PutKey(b)) => a.id == b.id,
            _ => false,
        }) {
            if unchanged && v.groups.is_empty() {
                v.batch.ops.remove(index);
            } else {
                v.batch.ops[index].1 = op;
            }
        } else if unchanged {
            return Ok(());
        } else {
            let n = v
                .batch
                .ops
                .iter()
                .map(|x| x.0)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or(INVALID)?;
            v.batch.ops.push((n, op));
        }
        v.overlay()?;
        next.touch(None);
        self.commit(next);
        Ok(())
    }

    pub fn accept_together(&mut self, choices: &BTreeMap<Id, Set<u64>>) -> Checked<()> {
        ensure(self.active.is_none() && !choices.is_empty())?;
        let mut trial = Editor::new(self.project.clone());
        for (&id, selected) in choices {
            trial.accept(id, selected.clone(), String::new(), &Grant::manual())?;
        }
        self.commit(trial.project);
        Ok(())
    }

    pub fn propose(&mut self, meta: Item, mut batch: Batch, g: &Grant) -> Checked<()> {
        ensure(
            self.active.is_none()
                && meta.id.0 == Kind::Variant
                && meta.stage.is_some()
                && g.origin == batch.origin,
        )?;
        batch.stage = meta.stage;
        batch.fixed.extend(&g.fixed);
        batch.fixed.extend(self.project.fixed());
        if let Some(scope) = &g.scope {
            batch.scope = Some(match batch.scope.take() {
                Some(s) => s.intersection(scope).copied().collect(),
                None => scope.clone(),
            })
        }
        if let Some(scope) = &batch.scope {
            // 範囲が個別の割当だけなら、共有定義への変更をその割当に限定する。
            for (_, op) in &mut batch.ops {
                if let Op::Set(a, _) = op
                    && matches!(a.0.0, Kind::Material | Kind::Effect)
                {
                    let kind = if a.0.0 == Kind::Material {
                        Kind::Binding
                    } else {
                        Kind::EffectUse
                    };
                    let users: Vec<_> = self
                        .project
                        .items(kind)
                        .filter(|i| fields::inherit(i, &a.1).as_ref() == Some(a))
                        .map(|i| i.id)
                        .collect();
                    if !scope.contains(&a.0) || users.iter().any(|id| !scope.contains(id)) {
                        let local: Vec<_> =
                            users.into_iter().filter(|id| scope.contains(id)).collect();
                        if local.len() != 1 {
                            return Err(LOCKED);
                        }
                        a.0 = local[0];
                    }
                }
            }
        }
        let mut base = self.project.clone();
        base.variants.clear();
        Arc::make_mut(&mut base.world)
            .items
            .retain(|id, _| id.0 != Kind::Variant);
        base.workspace = initial();
        base.manifest_extra.clear();
        let mut key = base.motion.last_id;
        for (_, op) in &mut batch.ops {
            if let Op::PutKey(k) = op
                && k.id == 0
            {
                k.id = if let Some(old) = base
                    .keys(&k.addr())
                    .iter()
                    .find(|old| old.time.compare(k.time).is_eq())
                {
                    old.id
                } else {
                    key = key.checked_add(1).ok_or(INVALID)?;
                    key
                };
            }
        }
        let v = Variant {
            extra: Extra::new(),
            base: Arc::new(base),
            batch,
            history: vec![],
            groups: BTreeMap::new(),
        };
        let preview = v.overlay()?;
        let id = meta.id;
        let mut next = self.project.clone();
        next.create(meta)?;
        for (kind, n) in &preview.issued {
            let top = next.issued.entry(*kind).or_default();
            *top = (*top).max(*n)
        }
        next.next = next.next.max(preview.next);
        next.motion.last_id = next.motion.last_id.max(preview.motion.last_id);
        next.variants.insert(id, Arc::new(v));
        next.validate()?;
        next.touch(None);
        self.commit(next);
        Ok(())
    }
    pub fn accept(&mut self, id: Id, selected: Set<u64>, reason: String, g: &Grant) -> Checked<()> {
        ensure(self.active.is_none() && g.direct)?;
        let v = self.project.variant(id)?;
        if v.batch
            .extra
            .get("recipeStep")
            .is_some_and(|flag| flag == true)
        {
            for (_, op) in &v.batch.ops {
                if let Op::Layer(_, at) = op {
                    let index = at.checked_sub(1).ok_or(CONFLICT)?;
                    let anchor = v.base.layers().get(index).ok_or(CONFLICT)?;
                    if self.project.layers().get(index) != Some(anchor)
                        || self.project.layers().get(*at).map(|l| l.uid())
                            != v.base.layers().get(*at).map(|l| l.uid())
                    {
                        return Err(CONFLICT);
                    }
                }
            }
        }
        if !v.required(&selected)?.is_empty() {
            return Err("この変更に必要な項目も選んでください。");
        }
        let preview = v.overlay()?;
        let mut batch = v.batch.clone();
        batch.ops.retain(|(n, _)| selected.contains(n));
        let mut staged = self.project.clone();
        for (_, o) in &batch.ops {
            if v.conflicts(&self.project, o, &preview)? {
                return Err(CONFLICT);
            }
            let target = o.target(&self.project)?;
            match o {
                Op::Create(_) | Op::Imported(..) => {
                    let n = staged.issued.entry(target.0).or_default();
                    *n = (*n).min(target.1 - 1);
                }
                Op::Layer(l, _) => staged.next = staged.next.min(l.id),
                Op::PutKey(k) if k.id > v.base.motion.last_id => {
                    staged.motion.last_id = staged.motion.last_id.min(k.id - 1)
                }
                _ => {}
            }
        }
        batch.base_rev = self.project.revision;
        batch.origin = g.origin;
        let mut next = staged.trial(&batch, g, true)?;
        for (kind, n) in &self.project.issued {
            let top = next.issued.entry(*kind).or_default();
            *top = (*top).max(*n)
        }
        next.next = next.next.max(self.project.next);
        next.motion.last_id = next.motion.last_id.max(self.project.motion.last_id);
        if next.revision == self.project.revision {
            next.touch(None)
        }
        let entry = Arc::make_mut(next.variants.get_mut(&id).ok_or(MISSING)?);
        entry.history.push(Adoption {
            items: selected,
            revision: next.revision,
            reason,
        });
        self.commit(next);
        Ok(())
    }
}
impl Project {
    pub fn variant(&self, id: Id) -> Checked<&Variant> {
        self.variants.get(&id).map(AsRef::as_ref).ok_or(MISSING)
    }
}
#[cfg(test)]
mod compare_tests {
    use super::*;
    #[test]
    fn compare_conflict_keeps_both() {
        let mut e = Editor::new(Project::new("灯台".into(), 64, 64).unwrap());
        let a = e.project().layers()[0].uid().at("opacity");
        let mut choices = BTreeMap::new();
        for n in [30., 40.] {
            let p = e.project();
            let id = p.next_id(Kind::Variant);
            e.propose(
                Item::new(id, Some(FIRST)),
                p.batch(Origin::Screen, vec![Op::Set(a.clone(), Value::Number(n))]),
                &Grant::manual(),
            )
            .unwrap();
            choices.insert(id, Set::from([1]));
        }
        let before = e.project().clone();
        assert_eq!(e.accept_together(&choices), Err(CONFLICT));
        assert_eq!(e.project(), &before);
    }
    #[test]
    fn a_part_of_a_proposal_and_a_key_move_a_drawn_layer() {
        let mut e = Editor::new(Project::new("箱".into(), 64, 64).unwrap());
        let id = e.project().layers()[0].uid();
        let at = |e: &Editor, t: f64| {
            let p = e.project();
            let mut cache = Cache::default();
            let f = evaluate(p, FIRST, t.into(), &mut cache).unwrap();
            drawing::pose(p, p.layer(id).unwrap(), Some(f)).screen([32., 32.])
        };
        let still = at(&e, 0.);
        let p = e.project();
        let variant = p.next_id(Kind::Variant);
        let set = |k: &str, n| Op::Set(id.at(k), Value::Number(n));
        let ops = vec![set("opacity", 80.), set("position.y", 12.)];
        e.propose(
            Item::new(variant, Some(FIRST)),
            p.batch(Origin::Screen, ops),
            &Grant::manual(),
        )
        .unwrap();
        e.accept(variant, Set::from([2]), String::new(), &Grant::manual())
            .unwrap();
        assert_eq!(at(&e, 0.), [still[0], still[1] + 12.]);
        e.undo();
        assert_eq!(at(&e, 0.), still);
        let key = |t: f64, n: f64| {
            Op::PutKey(Key::new(0, id.at("position.x"), t.into(), Value::Number(n)))
        };
        e.manual(vec![key(0., 0.), key(1., 20.)]).unwrap();
        assert_eq!(at(&e, 0.), still);
        assert_eq!(at(&e, 1.), [still[0] + 20., still[1]]);
    }
    #[test]
    fn compare_merge_keys_and_undo() {
        let mut editor = Editor::new(Project::new("灯台".into(), 100, 100).unwrap());
        let a = editor.project().layers()[0].uid().at("opacity");
        let key = |seconds: f64, n: f64| {
            Op::PutKey(Key::new(0, a.clone(), seconds.into(), Value::Number(n)))
        };
        editor.manual(vec![key(0., 30.), key(1., 210.)]).unwrap();
        let mut choices = BTreeMap::new();
        for (i, n) in [60., 180.].into_iter().enumerate() {
            let p = editor.project();
            let id = p.next_id(Kind::Variant);
            let mut k = p.keys(&a)[i].clone();
            k.value = Value::Number(n);
            editor
                .propose(
                    Item::new(id, Some(FIRST)),
                    p.batch(Origin::Screen, vec![]),
                    &Grant::manual(),
                )
                .unwrap();
            editor.revise_variant(id, Op::PutKey(k)).unwrap();
            choices.insert(id, Set::from([1]));
        }
        let before = editor.project().clone();
        editor.accept_together(&choices).unwrap();
        assert_eq!(editor.project().keys(&a)[0].value, Value::Number(60.));
        assert_eq!(editor.project().keys(&a)[1].value, Value::Number(180.));
        editor.undo();
        assert!(editor.project().same_art(&before));
    }
}
