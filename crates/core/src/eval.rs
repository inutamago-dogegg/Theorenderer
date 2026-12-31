pub mod dynamics;
mod plan;
use super::*;
use fields::{fields_for, inherit, lookup, wire_scale};
pub(crate) use plan::Plan;
use plan::{base, op};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::sync::atomic::{AtomicU64, Ordering};
use validate::ensure;

#[derive(Clone, Debug)]
pub(crate) struct Stamp {
    pub serial: u64,
    pub rewire: bool,
    pub old_motion: Option<Motion>,
    pub audition: Option<(Id, f64)>,
    previous: u64,
    dirty: Option<Vec<Addr>>,
}
impl Default for Stamp {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            serial: NEXT.fetch_add(1, Ordering::Relaxed),
            previous: 0,
            dirty: None,
            rewire: false,
            old_motion: None,
            audition: None,
        }
    }
}
// 計算の世代は作品の内容ではない。
impl PartialEq for Stamp {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Project {
    /// 画面の計算が今の編集に対するものか、作品を複製せずに調べる。
    pub fn render_stamp(&self) -> u64 {
        self.stamp.serial
    }
    pub(crate) fn touch(&mut self, dirty: Option<Vec<Addr>>) {
        self.stamp = Stamp {
            previous: self.stamp.serial,
            dirty,
            ..Stamp::default()
        };
        self.revision += 1;
    }
    pub fn keys(&self, a: &Addr) -> &[Key] {
        self.motion.track(a)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Placed,
    Shared(Id),
    Keys(Vec<u64>),
    Wire(Id, Addr),
    Node(Id),
    Correction(Id),
}
#[derive(Clone, Debug, PartialEq)]
pub struct StepValue {
    pub source: Source,
    pub value: Value,
    pub active: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub value: Value,
    pub source: Source,
    pub steps: Vec<StepValue>,
}
#[derive(Default, Debug, PartialEq)]
pub struct Counts {
    pub failed_at: Option<Addr>,
    pub computed: Map<Addr, u32>,
    pub interpolated: Map<Addr, u32>,
    pub transforms: Map<Id, u32>,
    pub hits: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    stamp: Stamp,
    pub project: String,
    pub revision: u64,
    pub stage: Id,
    pub time: Time,
    pub values: Map<Addr, Resolved>,
    pub transforms: Map<Id, Matrix>,
    pub outlines: Map<Id, crate::placement::Outline>,
    pub broken_outlines: Set<Id>,
    pub copy_transforms: Map<(Id, i64), Matrix>,
    pub point_values: Map<Addr, Value>,
    pub copy_layers: Map<(Id, i64), [f64; 5]>,
    pub layers: Vec<Id>,
    pub assets: Vec<Id>,
    pub motion_mixes: Map<Id, motion_mix::Mix>,
    pub motion_files: Map<Id, AssetFile>,
}
impl Frame {
    /// 一覧の試し再生だけに別の時計を使う。作品のキーやほかの物は動かさない。
    pub fn motion_time(&self, mix: &motion_mix::Mix) -> f64 {
        if let Some((id, seconds)) = self.stamp.audition
            && self
                .motion_mixes
                .get(&id)
                .is_some_and(|m| std::ptr::eq(m, mix))
        {
            return seconds;
        }
        self.time.seconds()
    }

    /// 編集を取り消して別の変更をした場合も区別する、プロセス内だけの識別子。
    pub fn render_stamp(&self) -> u64 {
        self.stamp.serial
    }
    pub fn current(&self, p: &Project, s: Id, t: Time) -> bool {
        self.stamp.serial == p.stamp.serial
            && self.project == p.project_id
            && self.revision == p.revision
            && self.stage == s
            && self.time.compare(t).is_eq()
    }
}
#[derive(Default)]
pub struct Cache {
    #[cfg(test)]
    pub(crate) reverse: bool,
    stamp: u64,
    plan: Plan,
    frame: Option<Frame>,
    pub counts: Counts,
    history: dynamics::History,
}
impl Cache {
    pub fn into_frame(self) -> Option<Frame> {
        self.frame
    }
    pub fn last(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }
}
#[cfg(feature = "replay")]
thread_local! {
    static EVALUATION: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
}

#[cfg(feature = "replay")]
pub fn measure_values(active: bool) -> std::time::Duration {
    EVALUATION
        .replace(active.then_some(std::time::Duration::ZERO))
        .unwrap_or_default()
}

pub fn evaluate<'a>(p: &Project, stage: Id, t: Time, cache: &'a mut Cache) -> Checked<&'a Frame> {
    #[cfg(feature = "replay")]
    if let Some(total) = EVALUATION.take() {
        let start = std::time::Instant::now();
        let result = evaluate_frame(p, stage, t, cache);
        EVALUATION.set(Some(total + start.elapsed()));
        return result;
    }
    evaluate_frame(p, stage, t, cache)
}

fn evaluate_frame<'a>(p: &Project, stage: Id, t: Time, cache: &'a mut Cache) -> Checked<&'a Frame> {
    ensure(t.valid() && stage.0 == Kind::Stage)?;
    p.item(stage)?;
    cache.counts = Counts::default();
    let same = cache
        .frame
        .as_ref()
        .is_some_and(|f| f.stage == stage && f.project == p.project_id);
    let mut changed = vec![];
    let mut key_change = false;
    let full = if same && p.stamp.serial == cache.stamp {
        false
    } else if same
        && p.stamp.previous == cache.stamp
        && let Some(d) = &p.stamp.dirty
    {
        if let Some(old) = &p.stamp.old_motion {
            key_change = true;
            changed.extend(
                p.motion_keys()
                    .iter()
                    .filter(|k| {
                        k.accent
                            .as_ref()
                            .is_some_and(|a| a.after.is_some() && a.amounts[3].is_some())
                    })
                    .map(Key::addr),
            );
            for a in d {
                let t = p.motion_time(a, t);
                if old.neighbors(a, t) != p.motion.neighbors(a, t)
                    || cache.history.affects_motion(&cache.plan, a)
                    || old
                        .track(a)
                        .iter()
                        .chain(p.motion.track(a))
                        .any(|k| k.accent.is_some())
                {
                    changed.push(a.clone())
                }
            }
        } else {
            changed.extend(d.iter().cloned())
        }
        false
    } else {
        true
    };
    let rewire = !full && p.stamp.previous == cache.stamp && p.stamp.rewire;
    let new_plan = if full || key_change || rewire {
        Some(Plan::new(p)?)
    } else {
        None
    };
    let plan = new_plan.as_ref().unwrap_or(&cache.plan);
    if !full && !cache.frame.as_ref().unwrap().time.compare(t).is_eq() {
        changed.extend(plan.timed.iter().cloned());
        if new_plan.is_some() {
            changed.extend(cache.plan.timed.iter().cloned());
        }
    }
    if !full && changed.is_empty() {
        if let Some(plan) = new_plan {
            cache.plan = plan;
        }
        let frame = cache.frame.as_mut().unwrap();
        frame.time = t;
        frame.revision = p.revision;
        frame.stamp = p.stamp.clone();
        cache.stamp = p.stamp.serial;
        return Ok(frame);
    }

    let mut empty = Frame {
        stamp: p.stamp.clone(),
        project: p.project_id.clone(),
        revision: p.revision,
        stage,
        time: t,
        values: Map::new(),
        transforms: Map::new(),
        outlines: Map::new(),
        broken_outlines: Set::new(),
        copy_transforms: Map::new(),
        point_values: Map::new(),
        copy_layers: Map::new(),
        layers: vec![],
        assets: vec![],
        motion_mixes: Map::new(),
        motion_files: Map::new(),
    };
    let mut objects = Set::new();
    let todo = if full {
        let mut all = Set::new();
        for i in p.world.items.values().filter(|i| {
            i.stage.is_none_or(|s| s == stage) && (i.id.0 != Kind::Stage || i.id == stage)
        }) {
            if i.id.0 == Kind::Object {
                objects.insert(i.id);
                if let Some(mix) = motion_mix::read(i)? {
                    for src in mix.0.iter().filter_map(|c| c.source) {
                        empty
                            .motion_files
                            .entry(src)
                            .or_insert(p.asset_file(src)?.clone());
                    }
                    empty.motion_mixes.insert(i.id, mix);
                }
            }
            if i.id.0 == Kind::Asset {
                empty.assets.push(i.id)
            }
            for f in fields_for(i.id.0) {
                if matches!(f.name, "watchedPorts" | "watchedInput") {
                    continue;
                }
                if f.initial.is_some() || i.values.contains_key(f.name) {
                    all.insert(i.id.at(f.name));
                }
            }
        }
        for l in p.layers_in(stage) {
            empty.layers.push(l.uid());
            for f in fields_for(Kind::Layer) {
                if p.read_value(&l.uid().at(f.name)).is_ok() {
                    all.insert(l.uid().at(f.name));
                }
            }
        }
        all.extend(
            plan.timed
                .iter()
                .chain(plan.wires.keys())
                .filter(|a| p.stage_of(a.0).is_ok_and(|s| s.is_none_or(|v| v == stage)))
                .cloned(),
        );
        all
    } else {
        let mut roots = changed.clone();
        roots.extend(changed.iter().map(base));
        let mut all = if rewire {
            cache.plan.expand(roots.clone())
        } else {
            Set::new()
        };
        all.extend(plan.expand(roots));
        all.retain(|a| {
            !matches!(a.1.as_str(), "watchedPorts" | "watchedInput")
                && !a.1.starts_with('$')
                && p.stage_of(a.0).is_ok_and(|s| s.is_none_or(|s| s == stage))
        });
        let mut next: Vec<_> = all
            .iter()
            .filter(|a| {
                a.0.0 == Kind::Object
                    && matches!(
                        a.1.split('.').next(),
                        Some("position" | "rotation" | "scale")
                    )
            })
            .map(|a| a.0)
            .collect();
        while let Some(id) = next.pop() {
            if objects.insert(id)
                && let Some(cs) = plan.children.get(&id)
            {
                next.extend(cs)
            }
        }
        all
    };
    let prior = if full {
        &empty
    } else {
        cache.frame.as_ref().unwrap()
    };
    if cache.history.stamp != p.stamp.serial {
        cache.history.update(p, plan);
    }
    let mut work = Work {
        history: &mut cache.history,
        p,
        plan,
        time: t,
        prior,
        todo: &todo,
        values: Map::new(),
        visiting: Set::new(),
        counts: &mut cache.counts,
    };
    #[cfg(test)]
    let reverse = cache.reverse;
    #[cfg(not(test))]
    let reverse = false;
    if reverse {
        for a in todo.iter().rev() {
            work.get(a)?;
        }
    } else {
        for a in &todo {
            work.get(a)?;
        }
    }
    let mut matrices = Map::new();
    for id in &objects {
        work.matrix(*id, &objects, &mut matrices)?;
    }
    let changes = work.values;
    if full {
        cache.frame = Some(empty);
    }
    if let Some(plan) = new_plan {
        cache.plan = plan
    }
    let frame = cache.frame.as_mut().unwrap();
    if rewire {
        frame.values.retain(|addr, _| p.stage_of(addr.0).is_ok());
    }
    frame.values.extend(changes);
    p.follow_reels(frame);
    frame.transforms.extend(matrices);
    frame.revision = p.revision;
    frame.stamp = p.stamp.clone();
    frame.time = t;
    frame.broken_outlines.clear();
    frame.outlines.clear();
    frame.copy_transforms.clear();
    frame.copy_layers.clear();
    frame.point_values.clear();
    let mut delays = Map::<Id, Vec<(i64, f64)>>::new();
    for item in p.items(Kind::Node).filter(|i| i.stage == Some(stage)) {
        if matches!(item.values.get("form"), Some(Value::Choice(form)) if matches!(form.as_str(), "face" | "solid"))
        {
            let current = crate::placement::Outline::linked(p, item);
            if let Some(outline) = current {
                frame.outlines.insert(item.id, outline);
            } else {
                frame.broken_outlines.insert(item.id);
                if let Some(Value::Points(points)) = item.values.get("outlinePoints")
                    && points.len() <= 256
                    && let Some(saved) = crate::placement::Outline::new(points.clone())
                {
                    frame.outlines.insert(item.id, saved);
                }
            }
        }
        if let Some(Value::Element(owner, key)) = item.values.get("element")
            && let Ok(slot) = key.parse::<i64>()
        {
            let delay = crate::placement::number(frame, item.id, "copyDelay");
            if delay != 0. {
                if owner.0 == Kind::Layer {
                    let all = frame.values.keys().cloned().collect();
                    let mut delayed = Work {
                        history: &mut cache.history,
                        p,
                        plan: &cache.plan,
                        time: (t.seconds() - delay).max(0.).into(),
                        prior: frame,
                        todo: &all,
                        values: Map::new(),
                        visiting: Set::new(),
                        counts: &mut cache.counts,
                    };
                    let mut samples = vec![];
                    for field in ["shiftX", "shiftY", "copyScale", "copyAlpha", "color"] {
                        let addr = item.id.at(field);
                        if frame.values.contains_key(&addr) {
                            samples.push((addr.clone(), delayed.get(&addr)?));
                        }
                    }
                    frame.point_values.extend(samples);
                } else {
                    delays.entry(*owner).or_default().push((slot, delay));
                }
            }
        }
    }
    if !delays.is_empty() {
        let all = frame.values.keys().cloned().collect();
        let sources = frame
            .transforms
            .keys()
            .chain(&frame.layers)
            .copied()
            .collect::<Vec<_>>();
        for source in sources {
            let Some(node) = crate::placement::generator(frame, source) else {
                continue;
            };
            let Some(group) = delays.get(&node) else {
                continue;
            };
            for &(slot, delay) in group {
                let mut delayed = Work {
                    history: &mut cache.history,
                    p,
                    plan: &cache.plan,
                    time: (t.seconds() - delay).max(0.).into(),
                    prior: frame,
                    todo: &all,
                    values: Map::new(),
                    visiting: Set::new(),
                    counts: &mut cache.counts,
                };
                if source.0 == Kind::Object {
                    let transform =
                        delayed.matrix(source, &Set::from([source]), &mut Map::new())?;
                    frame.copy_transforms.insert((source, slot), transform);
                } else {
                    let mut values = [0.; 5];
                    for (v, field) in values.iter_mut().zip([
                        "position.x",
                        "position.y",
                        "rotation",
                        "scale.x",
                        "scale.y",
                    ]) {
                        *v = delayed.get(&source.at(field))?.number()?;
                    }
                    frame.copy_layers.insert((source, slot), values);
                }
            }
        }
    }
    cache.stamp = p.stamp.serial;
    Ok(frame)
}
struct Work<'a> {
    p: &'a Project,
    plan: &'a Plan,
    time: Time,
    prior: &'a Frame,
    todo: &'a Set<Addr>,
    values: Map<Addr, Resolved>,
    visiting: Set<Addr>,
    counts: &'a mut Counts,
    history: &'a mut dynamics::History,
}
impl Work<'_> {
    fn get(&mut self, a: &Addr) -> Checked<Value> {
        if let Some(r) = self.values.get(a).or_else(|| {
            if self.todo.contains(a) {
                None
            } else {
                self.prior.values.get(a)
            }
        }) {
            self.counts.hits += 1;
            return Ok(r.value.clone());
        }
        if !self.visiting.insert(a.clone()) || self.visiting.len() > 512 {
            return Err(CYCLE);
        }
        *self.counts.computed.entry(a.clone()).or_default() += 1;
        let r = self.resolve(a).inspect_err(|_| {
            self.counts.failed_at.get_or_insert_with(|| a.clone());
        })?;
        let out = r.value.clone();
        self.values.insert(a.clone(), r);
        self.visiting.remove(a);
        Ok(out)
    }
    fn lower(&mut self, a: &Addr) -> Checked<Resolved> {
        let shared = self
            .p
            .item(a.0)
            .ok()
            .filter(|i| !i.values.contains_key(&a.1))
            .and_then(|i| inherit(i, &a.1));
        let (mut value, mut source) = if let Some(s) = shared {
            (self.get(&s)?, Source::Shared(s.0))
        } else {
            (self.p.read_value(a)?, Source::Placed)
        };
        let mut steps = vec![StepValue {
            source: source.clone(),
            value: value.clone(),
            active: true,
        }];
        if let Some((v, ids)) = self.p.motion.sample(a, self.p.motion_time(a, self.time))? {
            *self.counts.interpolated.entry(a.clone()).or_default() += 1;
            let delta = a.0.0 == Kind::Correction && a.1 == "delta";
            value = if delta { add(&value, &v)? } else { v };
            source = Source::Keys(ids);
            steps[0].active = delta;
            steps.push(StepValue {
                source: source.clone(),
                value: value.clone(),
                active: true,
            });
        }
        Ok(Resolved {
            value,
            source,
            steps,
        })
    }
    fn resolve(&mut self, a: &Addr) -> Checked<Resolved> {
        if a.0.0 == Kind::Node && a.1 == "out" {
            let v = self.node(a.0)?;
            if let Value::Number(x) = v {
                ensure(x.is_finite())?
            }
            return Ok(Resolved {
                value: v,
                source: Source::Node(a.0),
                steps: vec![],
            });
        }
        let mut r = self.lower(a)?;
        if let Some((id, from)) = self.plan.wires.get(a) {
            r.value = self.get(from)?;
            if let Value::Number(x) = &mut r.value {
                *x *= wire_scale(a) / wire_scale(from);
            } else if matches!(r.value, Value::Color(_)) {
                r.value = self.p.kept_color(a, self.p.light_color(from, r.value));
            }
            r.source = Source::Wire(*id, from.clone());
            for s in &mut r.steps {
                s.active = false
            }
            r.steps.push(StepValue {
                source: r.source.clone(),
                value: r.value.clone(),
                active: true,
            });
        }
        if matches!(a.0.0, Kind::Layer | Kind::Object)
            && let Value::Number(v) = &mut r.value
        {
            match a.1.as_str() {
                "position.x" => *v += self.p.motion_factor(a.0, "motion.x"),
                "position.y" => *v += self.p.motion_factor(a.0, "motion.y"),
                "position.z" => *v += self.p.motion_factor(a.0, "motion.z"),
                "scale.x" | "scale.y" | "scale.z" => *v *= self.p.motion_factor(a.0, "motion.size"),
                _ => {}
            }
        }
        if let Some(ids) = self.plan.adjustments.get(a) {
            for id in ids {
                let enabled = self.get(&id.at("enabled"))? == Value::Bool(true);
                let delta = self.get(&id.at("delta"))?;
                if enabled {
                    r.value = add(&r.value, &delta)?
                }
                r.steps.push(StepValue {
                    source: Source::Correction(*id),
                    value: delta,
                    active: enabled,
                });
            }
        }
        lookup(a)?.check(&r.value)?;
        Ok(r)
    }
    fn node(&mut self, id: Id) -> Checked<Value> {
        let i = self.p.item(id)?;
        let clock = if matches!(op(i), "wave" | "noise" | "cycle")
            && self.plan.wires.contains_key(&id.at("clock"))
        {
            self.get(&id.at("clock"))?.number()?
        } else {
            self.time.seconds()
        };
        if matches!(op(i), "spring" | "flow") {
            return dynamics::sample(self, id).map(Value::Number);
        }
        let mut n = |s: &str| self.get(&id.at(s))?.number();
        let x = match op(i) {
            "hlsl" => {
                let Some(Value::Text(src)) = i.values.get("source") else {
                    return Err(INVALID);
                };
                crate::formula::run(src, n("input")?).map_err(|_| INVALID)?
            }
            "time" => self.time.seconds(),

            "array" => n("copies")?,
            "adjust" => n("shiftX")?,
            "constant" | "coordinate" => n("input")?,
            "subtract" => n("input")? - n("other")?,
            "divide" => {
                let d = n("other")?;
                if d == 0. { 0. } else { n("input")? / d }
            }
            "range" | "curve" => {
                let lo = n("low")?;
                let width = n("high")? - lo;
                let t = if width == 0. {
                    0.
                } else {
                    (n("input")? - lo) / width
                };
                if op(i) == "curve" {
                    let t = t.clamp(0., 1.);
                    t * t * (3. - 2. * t)
                } else {
                    let a = n("min")?;
                    a + (n("max")? - a) * t
                }
            }
            "if" => {
                if n("ratio")? > 0. {
                    n("input")?
                } else {
                    n("other")?
                }
            }
            "mix" => {
                let t = n("ratio")?.clamp(0., 1.);
                n("input")? * (1. - t) + n("other")? * t
            }
            "gray" => {
                let v = n("input")?.clamp(0., 1.);
                return Ok(Value::Color([v, v, v, 1.]));
            }
            "brightness" => {
                let Value::Color([r, g, b, _]) = self.get(&id.at("color"))? else {
                    return Err(INVALID);
                };
                0.2126 * r + 0.7152 * g + 0.0722 * b
            }
            "gradient" => {
                let t = n("ratio")?.clamp(0., 1.);
                let (Value::Color(a), Value::Color(b)) =
                    (self.get(&id.at("color"))?, self.get(&id.at("end"))?)
                else {
                    return Err(INVALID);
                };
                return Ok(Value::Color(std::array::from_fn(|k| {
                    a[k] * (1. - t) + b[k] * t
                })));
            }
            "color" => return self.get(&id.at("color")),
            "add" => n("input")? + n("other")?,
            "multiply" => n("input")? * n("other")?,
            "wave" | "cycle" => {
                let amp = n("input")?;
                let period = n("period")?;
                let phase = n("phase")?;
                ensure(period > 0.)?;
                let angle = clock * std::f64::consts::TAU / period + phase.to_radians();
                n("offset")?
                    + amp
                        * if op(i) == "cycle" {
                            (1. - angle.cos()) * 0.5
                        } else {
                            angle.sin()
                        }
            }
            "noise" => {
                let v = n("input")?;
                let offset = n("offset")?;
                let t = clock * n("speed")?;
                ensure(t.is_finite())?;
                let mut seed = self.p.seed ^ id.1;
                if let Some(Value::Int(s)) = i.values.get("seed") {
                    seed ^= *s as u64
                }
                let sample = |at: f64| {
                    let seed = seed ^ at.to_bits();
                    let seed = (seed ^ (seed >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                    let seed = (seed ^ (seed >> 27)).wrapping_mul(0x94d049bb133111eb);
                    (seed ^ (seed >> 31)) as f64 / u64::MAX as f64 * 2. - 1.
                };
                // 以前の作品は時刻ごとの雑音を保つ。
                let noise = if i.values.contains_key("speed")
                    || self.plan.wires.contains_key(&id.at("speed"))
                {
                    let u = t - t.floor();
                    let w = u * u * (3. - 2. * u);
                    sample(t.floor()) * (1. - w) + sample(t.floor() + 1.) * w
                } else {
                    sample(t)
                };
                offset + v * noise
            }
            "base" => {
                let a = i.address("target")?;
                let v = self.lower(a)?.value;
                match v {
                    Value::Number(x) => x / wire_scale(a),
                    _ => return Ok(self.p.light_color(a, v)),
                }
            }
            _ => return Err(INVALID),
        };
        Ok(Value::Number(x))
    }
    fn matrix(&mut self, id: Id, dirty: &Set<Id>, out: &mut Map<Id, Matrix>) -> Checked<Matrix> {
        if let Some(m) = out.get(&id) {
            return Ok(*m);
        }
        let mut chain = vec![];
        let mut cursor = Some(id);
        let mut m = identity();
        while let Some(x) = cursor {
            if let Some(done) = out.get(&x).or_else(|| {
                if dirty.contains(&x) {
                    None
                } else {
                    self.prior.transforms.get(&x)
                }
            }) {
                m = *done;
                break;
            }
            if chain.len() > self.p.world.items.len() {
                return Err(CYCLE);
            }
            chain.push(x);
            cursor = self.p.item(x)?.link("parent");
        }
        for x in chain.into_iter().rev() {
            let mut n = |s: &str| self.get(&x.at(s))?.number();
            let mut local = identity();
            for (axis, s) in ["position.x", "position.y", "position.z"]
                .iter()
                .enumerate()
            {
                local[axis][3] = n(s)?
            }
            for (j, s) in ["rotation.z", "rotation.y", "rotation.x"]
                .iter()
                .enumerate()
            {
                let (sin, cos) = n(s)?.to_radians().sin_cos();
                let (a, b) = ((3 - j) % 3, (4 - j) % 3);
                let mut r = identity();
                r[a][a] = cos;
                r[a][b] = -sin;
                r[b][a] = sin;
                r[b][b] = cos;
                local = mul(local, r)
            }
            for (axis, s) in ["scale.x", "scale.y", "scale.z"].iter().enumerate() {
                let scale = n(s)?;
                for row in &mut local {
                    row[axis] *= scale
                }
            }
            m = mul(m, local);
            ensure(m.iter().flatten().all(|v| v.is_finite()))?;
            out.insert(x, m);
            *self.counts.transforms.entry(x).or_default() += 1;
        }
        Ok(m)
    }
}
pub type Matrix = [[f64; 4]; 4];
fn identity() -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1. } else { 0. }))
}
fn mul(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}
pub(crate) fn add(a: &Value, b: &Value) -> Checked<Value> {
    combine(a, b, 1.)
}
fn combine(a: &Value, b: &Value, sign: f64) -> Checked<Value> {
    use Value::*;
    Ok(match (a, b) {
        (Number(x), Number(y)) => Number(x + sign * y),
        (Color(x), Color(y)) => Color(std::array::from_fn(|i| x[i] + sign * y[i])),
        (Vec2(x), Vec2(y)) => Vec2(std::array::from_fn(|i| x[i] + sign * y[i])),
        (Vec3(x), Vec3(y)) => Vec3(std::array::from_fn(|i| x[i] + sign * y[i])),
        _ => return Err(INVALID),
    })
}

impl Editor {
    /// 手で指定した仕上がりに合わせる。線があるときは式を残す。
    pub fn set_at(
        &mut self,
        stage: Id,
        a: Addr,
        time: Time,
        value: Value,
        record: bool,
    ) -> Checked<()> {
        let ops = self.edits_at(stage, a, time, value, record)?;
        if ops.is_empty() {
            return Ok(());
        }
        self.manual(ops)
    }
    /// ドラッグ中の表示と確定で同じ編集を使う。
    pub fn edits_at(
        &self,
        stage: Id,
        a: Addr,
        time: Time,
        value: Value,
        record: bool,
    ) -> Checked<Vec<Op>> {
        let f = lookup(&a)?;
        f.check(&value)?;
        let mut cache = Cache::default();
        let frame = evaluate(self.project(), stage, time, &mut cache)?;
        let r = frame.values.get(&a).ok_or(MISSING)?;
        if value == r.value {
            return Ok(vec![]);
        }
        if !matches!(r.source, Source::Wire(..))
            && !r
                .steps
                .iter()
                .any(|s| s.active && matches!(s.source, Source::Correction(_)))
        {
            return Ok(vec![if record || !self.project.keys(&a).is_empty() {
                Op::PutKey(Key::new(0, a, time, value))
            } else {
                Op::Set(a, value)
            }]);
        }
        ensure(f.correction)?;
        let diff = combine(&value, &r.value, -1.)?;
        let zero = combine(&value, &value, -1.)?;
        let old = r.steps.iter().rev().find_map(|s| {
            if let Source::Correction(id) = s.source
                && s.active
            {
                Some(id)
            } else {
                None
            }
        });
        let id = old.unwrap_or_else(|| self.project.next_id(Kind::Correction));
        let mut ops = vec![];
        if old.is_none() {
            ops.push(Op::Create(
                Item::new(id, Some(stage))
                    .with("target", Value::Address(a))
                    .with("delta", zero.clone()),
            ))
        }
        let delta = id.at("delta");
        if record {
            let prior = self
                .project
                .motion
                .sample(&delta, time)?
                .map_or(zero, |x| x.0);
            ops.push(Op::PutKey(Key::new(0, delta, time, add(&prior, &diff)?)));
        } else {
            let prior = if old.is_some() {
                self.project.read_value(&delta)?
            } else {
                zero
            };
            ops.push(Op::Set(delta, add(&prior, &diff)?));
        }
        Ok(ops)
    }
}
