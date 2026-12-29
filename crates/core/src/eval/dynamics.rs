use super::*;
pub mod range;

// 作品の表示速度と独立した固定刻み。位置と速度を一緒に残す。
pub const HZ: f64 = 60.;
pub const LIMIT: usize = 36000;
pub fn tick(seconds: f64) -> usize {
    (seconds * HZ + 1e-9).floor() as usize
}
pub fn saved<'a>(i: &'a Item, key: &str) -> &'a [[f64; 2]] {
    match i.values.get(key) {
        Some(Value::Points(v)) => v,
        _ => &[],
    }
}
#[derive(Default)]
pub(super) struct History {
    pub(super) stamp: u64,
    pub(super) frames: Map<Id, Vec<[f64; 2]>>,
    active: Set<Id>,
    progress: Option<(Id, std::sync::Arc<std::sync::atomic::AtomicUsize>)>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}
impl History {
    pub(super) fn affects_motion(&self, plan: &Plan, a: &Addr) -> bool {
        if self.frames.is_empty() {
            return false;
        }
        let down = plan.expand(vec![a.clone(), base(a)]);
        self.frames.keys().any(|id| down.contains(&id.at("out")))
    }
    pub(super) fn update(&mut self, p: &Project, plan: &Plan) {
        if self.stamp != p.stamp.previous || p.stamp.rewire || p.stamp.dirty.is_none() {
            self.frames.clear();
        } else if !self.frames.is_empty()
            && let Some(dirty) = &p.stamp.dirty
        {
            for a in dirty {
                // 入れ替えた固定区間と同じ長さでも、末尾の位置と速度は異なる。
                if a.1 == "bake" {
                    self.frames.remove(&a.0);
                }
                let down = plan.expand(vec![a.clone(), base(a)]);
                // 補間の変化は、変更したキーより前から始まることがある。
                let mut first = None;
                for (id, frames) in &mut self.frames {
                    if !down.contains(&id.at("out")) {
                        continue;
                    }
                    let start = *first.get_or_insert_with(|| {
                        let Some(old) = &p.stamp.old_motion else {
                            return 0;
                        };
                        let left = old.track(a);
                        let right = p.keys(a);
                        let common = left.iter().zip(right).take_while(|(l, r)| l == r).count();
                        if common == 0 {
                            return 0;
                        }
                        let previous = &left[common - 1];
                        if previous.curve == Curve::Hold {
                            return [left.get(common), right.get(common)]
                                .into_iter()
                                .flatten()
                                .map(|k| tick(k.time.seconds()))
                                .min()
                                .unwrap_or(0);
                        }
                        if previous.time.seconds() < 0. {
                            0
                        } else {
                            tick(previous.time.seconds()).saturating_add(1)
                        }
                    });
                    let fixed = p.item(*id).map_or(0, |i| saved(i, "bake").len());
                    frames.truncate(start.max(fixed));
                }
            }
        }
        self.stamp = p.stamp.serial;
    }
}
pub(super) fn sample(w: &mut Work<'_>, id: Id) -> Checked<f64> {
    let at = tick(w.time.seconds()).min(LIMIT);
    let i = w.p.item(id)?;
    if let Some(x) = range::position(w.p, i, at)? {
        return Ok(x);
    }
    let past = saved(i, "bake");
    if let Some(pair) = past.get(at) {
        return Ok(pair[0]);
    }
    if let Some(pair) = w.history.frames.get(&id).and_then(|v| v.get(at)) {
        return Ok(pair[0]);
    }
    ensure(w.history.active.len() < 64 && w.history.active.insert(id))?;
    let mut frames = w
        .history
        .frames
        .remove(&id)
        .unwrap_or_else(|| past.to_vec());
    let result = advance(w.p, w.plan, i, &mut frames, at, w.history);
    w.history.active.remove(&id);
    result?;
    let x = frames[at][0];
    w.history.frames.insert(id, frames);
    Ok(x)
}
fn advance(
    p: &Project,
    plan: &Plan,
    i: &Item,
    frames: &mut Vec<[f64; 2]>,
    end: usize,
    history: &mut History,
) -> Checked<()> {
    ensure(end <= LIMIT && matches!(op(i), "spring" | "flow"))?;
    let id = i.id;
    let stage = i.stage.ok_or(INVALID)?;
    let prior = Frame {
        stamp: p.stamp.clone(),
        project: p.project_id.clone(),
        revision: p.revision,
        stage,
        time: 0.0.into(),
        values: Map::new(),
        transforms: Map::new(),
        outlines: Map::new(),
        broken_outlines: Set::new(),
        copy_transforms: Map::new(),
        copy_layers: Map::new(),
        point_values: Map::new(),
        layers: vec![],
        assets: vec![],
        motion_mixes: Map::new(),
        motion_files: Map::new(),
    };
    let mut counts = Counts::default();
    let todo = Set::new();
    let mut w = Work {
        history,
        p,
        plan,
        time: 0.0.into(),
        prior: &prior,
        todo: &todo,
        values: Map::new(),
        visiting: Set::new(),
        counts: &mut counts,
    };
    let [mut x, mut v] = frames.last().copied().unwrap_or([0.; 2]);
    let input = id.at("input");
    for k in frames.len()..=end {
        if w.history
            .cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(INVALID);
        }
        w.time = (k as f64 / HZ).into();
        w.values.clear();
        if k == 0 {
            x = w.get(&id.at("offset"))?.number()?
        } else {
            let goal = w.get(&input)?.number()?;
            if op(i) == "spring" {
                v += (96. * (goal - x) - 9. * v) / HZ;
            } else {
                v = goal
            }
            x += v / HZ;
        }
        ensure(x.is_finite() && v.is_finite())?;
        frames.push([x, v]);
        if let Some((target, done)) = &w.history.progress
            && *target == id
        {
            done.store(k + 1, Ordering::Relaxed);
        }
    }
    Ok(())
}
pub fn freeze(p: &Project, id: Id, end: usize) -> Checked<Vec<Op>> {
    freeze_until(p, id, end, None)
}
pub fn freeze_until(
    p: &Project,
    id: Id,
    end: usize,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> Checked<Vec<Op>> {
    let i = p.item(id)?;
    let past = saved(i, "bake");
    ensure(end >= past.len())?;
    let mut frames = past.to_vec();
    advance(
        p,
        &Plan::new(p)?,
        i,
        &mut frames,
        end,
        &mut History {
            cancel,
            ..History::default()
        },
    )?;
    Ok(vec![Op::Set(id.at("bake"), Value::Points(frames))])
}
pub fn revise(i: &Item, from: usize) -> Checked<Vec<Op>> {
    let past = saved(i, "bake");
    ensure(from < past.len())?;
    Ok(vec![
        Op::Set(i.id.at("previousBake"), Value::Points(past.to_vec())),
        Op::Set(i.id.at("bake"), Value::Points(past[..from].to_vec())),
    ])
}
pub fn swap(i: &Item) -> Vec<Op> {
    ["bake", "previousBake"]
        .into_iter()
        .zip(["previousBake", "bake"])
        .map(|(a, b)| Op::Set(i.id.at(a), Value::Points(saved(i, b).to_vec())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flow_reads_the_wire_at_each_tick() {
        let mut e = Editor::new(Project::new("速くなる流れ".into(), 320, 200).unwrap());
        let clock = Id(Kind::Node, 1);
        let flow = Id(Kind::Node, 2);
        e.manual(vec![
            Op::Create(Item::new(clock, Some(FIRST)).with("op", Value::Choice("time".into()))),
            Op::Create(Item::new(flow, Some(FIRST)).with("op", Value::Choice("flow".into()))),
            Op::Create(
                Item::new(Id(Kind::Wire, 1), Some(FIRST))
                    .with("from", Value::Address(clock.at("out")))
                    .with("to", Value::Address(flow.at("input"))),
            ),
        ])
        .unwrap();
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        assert!(freeze_until(e.project(), flow, 60, Some(flag)).is_err());
        assert!(saved(e.project().item(flow).unwrap(), "bake").is_empty());
        e.manual(freeze(e.project(), flow, 60).unwrap()).unwrap();
        let data = saved(e.project().item(flow).unwrap(), "bake");
        assert!((data[60][0] - 61. / 120.).abs() < 1e-12);
        let mut cache = Cache::default();
        let f = evaluate(
            e.project(),
            FIRST,
            Time::fraction(1, 2).unwrap(),
            &mut cache,
        )
        .unwrap();
        assert_eq!(f.values[&flow.at("out")].value, Value::Number(data[30][0]));
    }
    #[test]
    fn changed_key_reuses_the_held_prefix() {
        let mut e = Editor::new(Project::new("流れ".into(), 320, 200).unwrap());
        let id = Id(Kind::Node, 1);
        let mut first = Key::new(0, id.at("input"), 0.0.into(), Value::Number(1.));
        first.curve = Curve::Hold;
        let mut middle = Key::new(0, id.at("input"), 1.0.into(), Value::Number(2.));
        middle.curve = Curve::Hold;
        e.manual(vec![
            Op::Create(Item::new(id, Some(FIRST)).with("op", Value::Choice("flow".into()))),
            Op::PutKey(first),
            Op::PutKey(middle.clone()),
        ])
        .unwrap();
        let mut cache = Cache::default();
        evaluate(e.project(), FIRST, 2.0.into(), &mut cache).unwrap();
        let old = cache.history.frames[&id].clone();
        middle.value = Value::Number(-3.);
        e.manual(vec![Op::PutKey(middle)]).unwrap();
        cache.history.update(e.project(), &cache.plan);
        assert_eq!(cache.history.frames[&id], old[..60]);
        let mut cold = Cache::default();
        let expected = evaluate(e.project(), FIRST, 2.0.into(), &mut cold).unwrap();
        let actual = evaluate(e.project(), FIRST, 2.0.into(), &mut cache).unwrap();
        assert_eq!(actual.values[&id.at("out")], expected.values[&id.at("out")]);
        assert_eq!(old[..60], cache.history.frames[&id][..60]);
        assert_ne!(old[60], cache.history.frames[&id][60]);
    }
    #[test]
    fn rewind_revise_and_reopen() {
        for kind in ["spring", "flow"] {
            let mut e = Editor::new(Project::new(kind.into(), 320, 200).unwrap());
            let id = Id(Kind::Node, 1);
            let node = Item::new(id, Some(FIRST))
                .with("op", Value::Choice(kind.into()))
                .with("input", Value::Number(3.));
            e.manual(vec![Op::Create(node)]).unwrap();
            let read = |p: &Project, k: usize, cache: &mut Cache| {
                evaluate(p, FIRST, (k as f64 / HZ).into(), cache)
                    .unwrap()
                    .values[&id.at("out")]
                    .value
                    .number()
                    .unwrap()
            };
            let mut cache = Cache::default();
            let live: Vec<_> = (0..=120)
                .map(|k| read(e.project(), k, &mut cache))
                .collect();
            assert_ne!(live[0], live[30]);
            if kind == "flow" {
                assert!((live[120] - 6.).abs() < 1e-12)
            }
            assert_eq!(read(e.project(), 37, &mut cache), live[37]);
            e.manual(freeze(e.project(), id, 120).unwrap()).unwrap();
            let mut ops = revise(e.project().item(id).unwrap(), 60).unwrap();
            ops.push(Op::Set(id.at("input"), Value::Number(-2.)));
            e.manual(ops).unwrap();
            assert_eq!(read(e.project(), 59, &mut cache), live[59]);
            let changed = read(e.project(), 60, &mut cache);
            assert_ne!(changed, live[60]);
            e.manual(freeze(e.project(), id, 120).unwrap()).unwrap();
            let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .join(format!("motion-{kind}-{}", e.project().project_id));
            storage::Writer::new(dir.clone())
                .submit(e.project(), storage::Mode::Create)
                .recv()
                .unwrap()
                .unwrap();
            let mut e = Editor::new(storage::open(&dir).unwrap());
            assert_eq!(read(e.project(), 60, &mut cache), changed);
            assert_eq!(read(e.project(), 59, &mut cache), live[59]);
            let revised_tail = read(e.project(), 121, &mut cache);
            e.manual(swap(e.project().item(id).unwrap())).unwrap();
            let restored_tail = read(e.project(), 121, &mut cache);
            assert_ne!(restored_tail, revised_tail);
            assert_eq!(restored_tail, read(e.project(), 121, &mut Cache::default()));
            assert_eq!(read(e.project(), 120, &mut cache), live[120]);
            e.undo();
            assert_eq!(read(e.project(), 60, &mut cache), changed);
            assert!(freeze(e.project(), id, LIMIT + 1).is_err());
        }
    }
}
