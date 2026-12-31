use super::*;
use crate::validate::ensure;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct View {
    selected: u64,
    time: f64,
    zoom: f32,
    pan: [f32; 2],
    pub selection: Vec<Id>,
}

impl Layer {
    pub fn stage_source(&self) -> Option<Id> {
        Some(Id(Kind::Stage, self.extra.get("sourceStage")?.as_u64()?))
    }
    pub fn hold_last(&self) -> bool {
        self.values.get("holdLast") != Some(&Value::Bool(false))
    }
}

impl Project {
    pub fn stage_ids(&self) -> Vec<Id> {
        let mut ids: Vec<_> = self.items(Kind::Stage).collect();
        ids.sort_by_key(|i| (i.order, i.id));
        ids.into_iter().map(|i| i.id).collect()
    }
    pub fn stage_name(&self, id: Id) -> String {
        self.item(id)
            .ok()
            .and_then(|i| match i.values.get("name")? {
                Value::Text(name) if !name.trim().is_empty() => Some(name.as_str()),
                _ => None,
            })
            .map(str::to_owned)
            .unwrap_or_else(|| format!("キャンバス {}", id.1))
    }
    pub fn stage_size(&self, id: Id) -> (u32, u32) {
        self.item(id)
            .ok()
            .and_then(|i| {
                let size = i.extra.get("canvasSize")?.as_array()?;
                Some((
                    u32::try_from(size.first()?.as_u64()?).ok()?,
                    u32::try_from(size.get(1)?.as_u64()?).ok()?,
                ))
            })
            .unwrap_or((self.width, self.height))
    }
    pub fn stage_duration(&self, id: Id) -> f64 {
        match self.read_value(&id.at("duration")) {
            Ok(Value::Time(t)) if t.seconds() > 0. => t.seconds(),
            _ => 6.,
        }
    }
    pub fn can_place_stage(&self, host: Id, source: Id) -> bool {
        let mut todo = vec![source];
        let mut seen = BTreeSet::new();
        while let Some(s) = todo.pop() {
            if s == host || s.0 != Kind::Stage || self.item(s).is_err() {
                return false;
            }
            if seen.insert(s) {
                todo.extend(self.layers_in(s).filter_map(Layer::stage_source));
            }
        }
        true
    }
    pub(crate) fn remember_stage(&mut self, selection: Vec<Id>) {
        let id = self.selected_stage();
        let w = &mut self.workspace;
        w.stage_views.insert(
            id,
            View {
                selected: w.selected,
                time: w.time,
                zoom: w.zoom,
                pan: w.pan,
                selection,
            },
        );
    }
    pub(crate) fn visit(&mut self, id: Id) -> Checked<Vec<Id>> {
        let view = self.workspace.stage_views.get(&id);
        let selected = self
            .layers_in(id)
            .find(|l| view.is_some_and(|v| v.selected == l.id))
            .or_else(|| self.layers_in(id).next())
            .ok_or(MISSING)?
            .id;
        let selection = view
            .map(|v| {
                v.selection
                    .iter()
                    .copied()
                    .filter(|&x| self.stage_of(x) == Ok(Some(id)))
                    .collect()
            })
            .unwrap_or_default();
        let w = &mut self.workspace;
        let view = w.stage_views.get(&id);
        w.selected = selected;
        w.time = view.map_or(0., |v| v.time);
        w.zoom = view.map_or(1., |v| v.zoom);
        w.pan = view.map_or([0.; 2], |v| v.pan);
        Ok(selection)
    }
    pub fn stage_selection(&self) -> Vec<Id> {
        let s = self.selected_stage();
        self.workspace
            .stage_views
            .get(&s)
            .map(|v| {
                v.selection
                    .iter()
                    .copied()
                    .filter(|&x| self.stage_of(x) == Ok(Some(s)))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub(crate) fn set_stage_size(&mut self, s: Id, size: (u32, u32)) -> Checked<()> {
        ensure(size.0 > 0 && size.1 > 0 && size.0.checked_mul(size.1).is_some())?;
        if self.layers_in(s).any(|l| {
            l.tiles.keys().any(|&k| {
                k as u32 >= size.0.div_ceil(SIDE) || (k >> 32) >= u64::from(size.1.div_ceil(SIDE))
            })
        }) {
            return Err("端の線を内側に移してから、大きさを変えてください。");
        }
        self.item_mut(s)?
            .extra
            .insert("canvasSize".into(), serde_json::json!(size));
        Ok(())
    }
    pub fn set_stage_pixels(&mut self, layer: u64, pixels: Arc<Vec<u8>>, at: Time) {
        if let Some(l) = self.layers.iter_mut().find(|l| l.id == layer) {
            // 次の場面の下に残す間は、終わりの時刻を過ぎても描く。
            if l.is_cut() && l.exposure().is_some_and(|[_, end]| at.seconds() >= end) {
                l.values.remove("end");
            }
            l.stage_pixels = Some(pixels);
        }
    }
    pub fn for_stage(&self, s: Id) -> Checked<Self> {
        let mut p = self.clone();
        if s != self.selected_stage() {
            p.visit(s)?;
        }
        Ok(p)
    }
}

fn remap(values: &mut BTreeMap<String, Value>, map: &impl Fn(Id) -> Id) {
    for v in values.values_mut() {
        remap_value(v, map)
    }
}
fn remap_value(v: &mut Value, map: &impl Fn(Id) -> Id) {
    match v {
        Value::Ref(Some(id)) | Value::Element(id, _) | Value::Address(Addr(id, _)) => {
            *id = map(*id)
        }
        Value::List(ids) => {
            for id in ids {
                *id = map(*id)
            }
        }
        Value::Frames(frames) => {
            for (id, _) in frames {
                *id = map(*id)
            }
        }
        _ => {}
    }
}

impl Editor {
    pub fn switch_stage(&mut self, id: Id, selection: Vec<Id>) -> Checked<Vec<Id>> {
        self.selected()?;
        self.project.remember_stage(selection);
        let result = self.project.visit(id)?;
        self.selection = None;
        Ok(result)
    }
    pub(crate) fn commit_stage(&mut self, mut p: Project) -> Checked<()> {
        self.selected()?;
        p.validate()?;
        p.touch(None);
        self.commit(p);
        Ok(())
    }
    pub fn configure_stage(&mut self, name: &str, size: (u32, u32), seconds: f64) -> Checked<()> {
        let mut p = self.project.clone();
        let s = p.selected_stage();
        if name.trim().is_empty() {
            return Err("キャンバスの名前を入力してください。");
        }
        ensure(seconds.is_finite() && seconds > 0.)?;
        if size != p.size() {
            p.set_stage_size(s, size)?;
        }
        let old = p.stage_duration(s);
        if seconds != old {
            p.follow_length(s, old, seconds)?;
            p.item_mut(s)?
                .values
                .insert("duration".into(), Value::Time(seconds.into()));
        }
        p.item_mut(s)?
            .values
            .insert("name".into(), Value::Text(name.trim().into()));
        self.commit_stage(p)
    }
    pub fn move_stage(&mut self, up: bool) -> Checked<()> {
        let ids = self.project.stage_ids();
        let current = self.project.selected_stage();
        let i = ids.iter().position(|s| *s == current).ok_or(MISSING)?;
        let j = if up {
            i.saturating_sub(1)
        } else {
            (i + 1).min(ids.len() - 1)
        };
        self.move_stage_to(current, ids[j])
    }
    pub fn move_stage_to(&mut self, source: Id, target: Id) -> Checked<()> {
        let mut ids = self.project.stage_ids();
        let index = |id| ids.iter().position(|s| *s == id).ok_or(MISSING);
        let (i, j) = (index(source)?, index(target)?);
        if i == j {
            return Ok(());
        }
        ids.remove(i);
        ids.insert(j, source);
        let mut p = self.project.clone();
        for (n, id) in ids.into_iter().enumerate() {
            p.item_mut(id)?.order = n as i64;
        }
        self.commit_stage(p)
    }
    pub fn add_stage(&mut self, copy: bool, selection: Vec<Id>) -> Checked<Id> {
        let mut p = self.project.clone();
        let old = p.selected_stage();
        p.remember_stage(selection);
        let id = p.next_id(Kind::Stage);
        let mut item = if copy {
            p.item(old)?.clone()
        } else {
            Item::new(id, None)
        };
        item.id = id;
        item.order = p
            .items(Kind::Stage)
            .map(|i| i.order)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        item.extra
            .insert("canvasSize".into(), serde_json::json!(p.size()));
        if copy {
            item.values.insert(
                "name".into(),
                Value::Text(format!("{} の複製", p.stage_name(old))),
            );
            let mut ids = BTreeMap::from([(old, id)]);
            let mut items = vec![];
            for i in self.project.world.items.values().filter(|i| {
                i.stage == Some(old)
                    && !matches!(
                        i.id.0,
                        Kind::Variant | Kind::Reference | Kind::Note | Kind::Measurement
                    )
            }) {
                let mut next = (**i).clone();
                next.stage = Some(id);
                next.id = p.next_id(i.id.0);
                ids.insert(i.id, next.id);
                p.create(next.clone())?;
                items.push(next.id);
            }
            for l in self.project.layers_in(old) {
                ids.insert(l.uid(), Id(Kind::Layer, p.next));
                p.next = p.next.checked_add(1).ok_or(INVALID)?;
            }
            let map = |x: Id| ids.get(&x).copied().unwrap_or(x);
            remap(&mut item.values, &map);
            for key in items {
                remap(&mut p.item_mut(key)?.values, &map);
            }
            for layer in self.project.layers_in(old) {
                let mut l = layer.clone();
                l.id = map(l.uid()).1;
                l.stage = id;
                l.parent = l.parent.map(map);
                l.mask = l.mask.map(map);
                remap(&mut l.values, &map);
                p.layers.push(l);
            }
            for key in self
                .project
                .motion
                .keys
                .iter()
                .filter(|k| ids.contains_key(&k.target))
            {
                let mut k = key.clone();
                k.target = map(k.target);
                k.id = 0;
                remap_value(&mut k.value, &map);
                p.motion.put(k)?;
            }
        } else {
            p.layers.push(Layer::screen(
                p.next,
                id,
                "レイヤー1".into(),
                Content::Raster,
            ));
            p.next = p.next.checked_add(1).ok_or(INVALID)?;
        }
        p.create(item)?;
        p.visit(id)?;
        self.commit_stage(p)?;
        self.selection = None;
        Ok(id)
    }
    pub fn place_stage(&mut self, source: Id, hold: bool) -> Checked<()> {
        let p = self.project();
        let host = p.selected_stage();
        if !p.can_place_stage(host, source) {
            return Err("このキャンバスを含む絵は置けません。");
        }
        let mut l = Layer::screen(p.next, host, p.stage_name(source), Content::Image);
        l.extra.insert("sourceStage".into(), source.1.into());
        l.values.insert("holdLast".into(), Value::Bool(hold));
        let (w, h) = p.stage_size(source);
        l.values.insert("width".into(), Value::Number(w.into()));
        l.values.insert("height".into(), Value::Number(h.into()));
        self.manual(vec![Op::Layer(Box::new(l), p.layers.len())])
    }
    pub fn set_stage_hold(&mut self, hold: bool) -> Checked<()> {
        let layer = &self.project.layers[self.selected()?];
        ensure(layer.stage_source().is_some())?;
        self.manual(vec![Op::Set(layer.uid().at("holdLast"), Value::Bool(hold))])
    }
    pub fn delete_stage(&mut self) -> Checked<()> {
        let mut p = self.project.clone();
        let s = p.selected_stage();
        let others: Vec<_> = p.stage_ids().into_iter().filter(|&id| id != s).collect();
        let &next = others.first().ok_or("最後のキャンバスは削除できません。")?;
        let mut removed = BTreeSet::from([s]);
        p.layers.retain(|l| {
            if l.stage == s || l.stage_source() == Some(s) {
                removed.insert(l.uid());
                false
            } else {
                true
            }
        });
        // 下の絵がなくなった切り抜きを、無関係な絵に付け替えない。
        let mut previous = BTreeMap::new();
        for l in &self.project.layers {
            if l.clip
                && previous
                    .get(&(l.stage, l.parent))
                    .is_some_and(|id| removed.contains(id))
                && let Some(upper) = p.layers.iter_mut().find(|x| x.id == l.id)
            {
                upper.clip = false;
            }
            previous.insert((l.stage, l.parent), l.uid());
        }
        for l in &mut p.layers {
            if l.mask.is_some_and(|x| removed.contains(&x)) {
                l.mask = None;
            }
        }
        Arc::make_mut(&mut p.world).items.retain(|id, i| {
            if *id == s || i.stage == Some(s) {
                removed.insert(*id);
                false
            } else {
                true
            }
        });
        loop {
            let count = removed.len();
            Arc::make_mut(&mut p.world).items.retain(|id, i| {
                if matches!(
                    id.0,
                    Kind::EffectUse | Kind::Correction | Kind::Wire | Kind::Paint
                ) && i
                    .values
                    .values()
                    .flat_map(Value::refs)
                    .any(|r| removed.contains(&r))
                {
                    removed.insert(*id);
                    return false;
                }
                true
            });
            if count == removed.len() {
                break;
            }
        }
        p.variants.retain(|id, _| !removed.contains(id));
        Arc::make_mut(&mut p.motion.keys).retain(|k| !removed.contains(&k.target));
        p.workspace.stage_views.remove(&s);
        for &other in &others {
            if p.layers_in(other).next().is_none() {
                p.layers.push(Layer::screen(
                    p.next,
                    other,
                    "レイヤー1".into(),
                    Content::Raster,
                ));
                p.next = p.next.checked_add(1).ok_or(INVALID)?;
            }
        }
        p.close_gaps()?;
        p.visit(next)?;
        self.commit_stage(p)?;
        self.selection = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_undo_restores_the_order_after_moving_across_several_canvases() {
        let mut e = Editor::new(Project::new("並び".into(), 32, 24).unwrap());
        let middle = e.add_stage(false, vec![]).unwrap();
        let last = e.add_stage(false, vec![]).unwrap();
        e.move_stage_to(FIRST, last).unwrap();
        assert_eq!(e.project().stage_ids(), [middle, last, FIRST]);
        assert_eq!(e.project().selected_stage(), last);
        e.undo();
        assert_eq!(e.project().stage_ids(), [FIRST, middle, last]);
    }

    #[test]
    fn revisit_independent_stage_after_saving_and_undo_its_deletion() {
        let mut e = Editor::new(Project::new("短い線".into(), 32, 24).unwrap());
        e.edit(Edit::Add("点".into())).unwrap();
        let first_layer = e.workspace().selected;
        e.workspace().time = 2.;
        e.workspace().pan = [8., -4.];
        e.workspace().zoom = 3.;
        let s = e.add_stage(false, vec![]).unwrap();
        e.configure_stage("横長", (130, 20), 1.).unwrap();
        let target = Id(Kind::Layer, e.workspace().selected);
        let mut tile = vec![[0; 4]; 4096];
        tile[1] = [14, 22, 170, 255];
        e.manual(vec![Op::PatchTiles(
            target,
            Tiles::from([(2, Arc::new(tile))]),
        )])
        .unwrap();
        e.workspace().time = 0.5;
        e.move_stage(true).unwrap();
        e.switch_stage(FIRST, vec![]).unwrap();
        assert_eq!(e.workspace().selected, first_layer);
        assert_eq!(e.workspace().pan, [8., -4.]);
        assert_eq!(e.workspace().zoom, 3.);
        assert_eq!(e.workspace().time, 2.);
        e.place_stage(s, true).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("stages-{}", e.project().project_id));
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        storage::Writer::new(dir.clone())
            .submit(e.project(), storage::Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let mut e = Editor::new(storage::open(&dir).unwrap());
        assert_eq!(e.project().stage_ids(), [s, FIRST]);
        assert_eq!(e.project().size(), (32, 24));
        e.switch_stage(s, vec![]).unwrap();
        assert_eq!(e.project().size(), (130, 20));
        assert_eq!(e.project().stage_name(s), "横長");
        assert_eq!(e.project().stage_duration(s), 1.);
        assert_eq!(e.workspace().time, 0.5);
        assert_eq!(
            e.project().layer(target).unwrap().pixel(129, 0),
            [14, 22, 170, 255]
        );
        e.delete_stage().unwrap();
        assert_eq!(e.project().layers_in(FIRST).count(), 2);
        e.undo();
        assert_eq!(e.project().selected_stage(), s);
        assert!(
            e.project()
                .layers_in(FIRST)
                .any(|l| l.stage_source() == Some(s))
        );
    }
    #[test]
    fn recovery_keeps_the_remaining_stage_when_the_initial_one_was_deleted() {
        let mut e = Editor::new(Project::new("二つの線".into(), 32, 32).unwrap());
        let second = e.add_stage(false, vec![]).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("stage-recovery-{}", e.project().project_id));
        std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
        let writer = storage::Writer::new(dir.clone());
        writer
            .submit(e.project(), storage::Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        e.switch_stage(FIRST, vec![]).unwrap();
        e.delete_stage().unwrap();
        writer
            .submit(e.project(), storage::Mode::Recovery)
            .recv()
            .unwrap()
            .unwrap();
        let recovered = storage::recover(&dir).unwrap();
        assert_eq!(recovered.stage_ids(), [second]);
        assert_eq!(recovered.selected_stage(), second);
        assert_eq!(storage::open(&dir).unwrap().stage_ids(), [FIRST, second]);
    }
    #[test]
    fn timed_stroke_reaches_the_edge_of_a_wider_stage() {
        let mut e = Editor::new(Project::new("点".into(), 32, 24).unwrap());
        e.add_stage(false, vec![]).unwrap();
        e.configure_stage("横長", (130, 24), 2.).unwrap();
        let target = Id(Kind::Layer, e.workspace().selected);
        let color = [14, 22, 170, 255];
        e.manual(vec![Op::TimedPixels(
            target,
            TimedPixels {
                times: [0., 1.],
                pixels: vec![(129, 0, color)],
            },
        )])
        .unwrap();
        let frame = e.project().with_pixels_at(0.5).unwrap();
        assert_eq!(frame.layer(target).unwrap().pixel(129, 0), color);
    }
    #[test]
    fn duplicate_keeps_its_own_motion_and_rejects_indirect_loops() {
        let mut e = Editor::new(Project::new("点".into(), 24, 24).unwrap());
        e.edit(Edit::Key(1., 42.)).unwrap();
        let copy = e.add_stage(true, vec![]).unwrap();
        let uid = e.project().layers_in(copy).next().unwrap().uid();
        e.edit(Edit::Key(1., 73.)).unwrap();
        assert_eq!(e.project().value(uid.1, "opacity", 1.), Some(73.));
        assert_eq!(e.project().value(1, "opacity", 1.), Some(42.));
        e.place_stage(FIRST, true).unwrap();
        let last = e.add_stage(false, vec![]).unwrap();
        e.place_stage(copy, false).unwrap();
        e.switch_stage(FIRST, vec![]).unwrap();
        assert!(e.place_stage(FIRST, true).is_err());
        assert!(e.place_stage(last, true).is_err());
    }
}
