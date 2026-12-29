//! 固定した区間だけを元の動きに重ねる。時刻は計算と同じ 1/60 秒単位。
use super::*;
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub start: usize,
    pub end: usize,
    pub step: usize,
}

impl Range {
    fn check(self) -> Checked<()> {
        ensure(self.start <= self.end && self.end <= LIMIT && (1..=LIMIT).contains(&self.step))
    }
}

#[derive(Debug, PartialEq)]
pub struct Status {
    pub range: Range,
    pub keys: bool,
    pub stale: bool,
}

// 先頭は両端、次は間隔とキー使用の有無。以降は時刻と位置。
fn header(data: &[[f64; 2]]) -> Checked<(Range, bool)> {
    let &[[a, b], [s, k], ..] = data else {
        return Err(INVALID);
    };
    let range = Range {
        start: a as usize,
        end: b as usize,
        step: s as usize,
    };
    range.check()?;
    ensure(
        a == range.start as f64
            && b == range.end as f64
            && s == range.step as f64
            && (k == 0. || k == 1.)
            && data.len() == 3 + (range.end - range.start).div_ceil(range.step),
    )?;
    Ok((range, k == 1.))
}

pub(crate) fn validate_range(i: &Item) -> Checked<()> {
    if !i.values.contains_key("fixedRange") {
        return ensure(!i.values.contains_key("fixedSource"));
    }
    let data = saved(i, "fixedRange");
    let (r, _) = header(data)?;
    ensure(
        matches!(i.values.get("fixedSource"), Some(Value::Text(s)) if s.len()==64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
    )?;
    for (n, [t, x]) in data[2..].iter().enumerate() {
        ensure(*t == (r.start + n * r.step).min(r.end) as f64 && x.is_finite())?;
        if n > 0 {
            ensure((*x - data[n + 1][1]).is_finite())?;
        }
    }
    Ok(())
}

fn interpolate([a, x]: [f64; 2], [b, y]: [f64; 2], t: usize) -> f64 {
    if t as f64 == a {
        return x;
    }
    if t as f64 == b {
        return y;
    }
    let u = (t as f64 / HZ - a / HZ) / (b / HZ - a / HZ);
    x + (y - x) * u
}

fn at(data: &[[f64; 2]], r: Range, t: usize) -> f64 {
    let n = 2 + (t - r.start) / r.step;
    interpolate(data[n], data[(n + 1).min(data.len() - 1)], t)
}

pub(super) fn position(p: &Project, i: &Item, t: usize) -> Checked<Option<f64>> {
    let data = saved(i, "fixedRange");
    if data.is_empty() {
        return Ok(None);
    }
    let (r, keys) = header(data)?;
    if !(r.start..=r.end).contains(&t) {
        return Ok(None);
    }
    if keys
        && let Some((v, _)) = p
            .motion
            .sample(&i.id.at("fixedValue"), Time::fraction(t as i64, 60)?)?
    {
        return Ok(Some(v.number()?));
    }
    Ok(Some(at(data, r, t)))
}

// 画面上の配置や無関係な計算の変更では古くしない。
fn signature(p: &Project, id: Id, plan: &Plan) -> Checked<String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut incoming = Map::<Addr, Vec<&Addr>>::new();
    for (a, targets) in &plan.down {
        for b in targets {
            incoming.entry(b.clone()).or_default().push(a);
        }
    }
    let mut todo = vec![id.at("out")];
    let mut seen = Set::new();
    while let Some(a) = todo.pop() {
        if !seen.insert(a.clone()) {
            continue;
        }
        let actual =
            a.1.strip_prefix("$base.")
                .map_or_else(|| a.clone(), |s| a.0.at(s));
        let item = p.item(a.0).ok();
        let value = item.and_then(|i| i.values.get(&actual.1));
        let fallback = if value.is_none() && a.1 != "out" {
            p.read_value(&actual).ok()
        } else {
            None
        };
        let inputs = incoming.get(&a);
        let record = (
            &a,
            value.or(fallback.as_ref()),
            p.keys(&actual),
            inputs,
            item.map(op),
            plan.adjustments.get(&a),
        );
        hash.update(serde_json::to_vec(&record).map_err(|_| INVALID)?);
        for &src in inputs.into_iter().flatten() {
            if src.0 != id || !matches!(src.1.as_str(), "fixedRange" | "fixedValue") {
                todo.push(src.clone());
            }
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// 計算中に揺れや流れの入力が変わった場合は、前の結果を採らない。
pub fn matches_source(p: &Project, id: Id, ops: &[Op]) -> Checked<bool> {
    let source = signature(p, id, &Plan::new(p)?)?;
    Ok(ops.iter().any(
        |op| matches!(op, Op::Set(a, Value::Text(s)) if *a == id.at("fixedSource") && s == &source),
    ))
}

pub fn status(p: &Project, id: Id) -> Checked<Option<Status>> {
    let i = p.item(id)?;
    let data = saved(i, "fixedRange");
    if data.is_empty() {
        return Ok(None);
    }
    let (range, keys) = header(data)?;
    let current = signature(p, id, &Plan::new(p)?)?;
    Ok(Some(Status {
        range,
        keys,
        stale: i.values.get("fixedSource") != Some(&Value::Text(current)),
    }))
}

fn check_cancel(cancel: &Option<Arc<AtomicBool>>) -> Checked<()> {
    if cancel.as_ref().is_some_and(|f| f.load(Ordering::Relaxed)) {
        return Err("固定を中止しました。");
    }
    Ok(())
}

pub fn freeze_range(
    p: &Project,
    id: Id,
    r: Range,
    cancel: Option<Arc<AtomicBool>>,
) -> Checked<Vec<Op>> {
    freeze_with_progress(p, id, r, cancel, Default::default())
}

/// 先頭から計算し終えたコマ数。途中の位置は作品に書き込まない。
pub fn freeze_with_progress(
    p: &Project,
    id: Id,
    r: Range,
    cancel: Option<Arc<AtomicBool>>,
    done: Arc<std::sync::atomic::AtomicUsize>,
) -> Checked<Vec<Op>> {
    r.check()?;
    check_cancel(&cancel)?;
    let i = p.item(id)?;
    let plan = Plan::new(p)?;
    let mut frames = saved(i, "bake").to_vec();
    advance(
        p,
        &plan,
        i,
        &mut frames,
        r.end,
        &mut History {
            cancel: cancel.clone(),
            progress: Some((id, done)),
            ..History::default()
        },
    )?;
    let mut data = vec![[r.start as f64, r.end as f64], [r.step as f64, 0.]];
    let mut t = r.start;
    loop {
        data.push([t as f64, frames[t][0]]);
        if t == r.end {
            break;
        }
        t = (t + r.step).min(r.end);
    }
    for pair in data[2..].windows(2) {
        ensure((pair[1][1] - pair[0][1]).is_finite())?;
    }
    let source = signature(p, id, &plan)?;
    check_cancel(&cancel)?;
    Ok(vec![
        Op::Set(id.at("fixedSource"), Value::Text(source)),
        Op::Set(id.at("fixedRange"), Value::Points(data)),
    ])
}

pub fn release(i: &Item) -> Checked<Vec<Op>> {
    header(saved(i, "fixedRange"))?;
    Ok(vec![
        Op::Clear(i.id.at("fixedRange")),
        Op::Clear(i.id.at("fixedSource")),
    ])
}

pub fn to_keys(
    p: &Project,
    id: Id,
    error: f64,
    cancel: Option<Arc<AtomicBool>>,
) -> Checked<Vec<Op>> {
    ensure(error.is_finite() && error >= 0.)?;
    let addr = id.at("fixedValue");
    if !p.keys(&addr).is_empty() {
        return Err("固定した位置にキーがあります。");
    }
    let mut data = saved(p.item(id)?, "fixedRange").to_vec();
    let (r, _) = header(&data)?;
    let mut keep = Set::from([r.start, r.end]);
    let mut pending = vec![(r.start, r.end)];
    while let Some((a, b)) = pending.pop() {
        check_cancel(&cancel)?;
        let left = [a as f64, at(&data, r, a)];
        let right = [b as f64, at(&data, r, b)];
        let mut worst = error;
        let mut split = None;
        for t in a + 1..b {
            let diff = (interpolate(left, right, t) - at(&data, r, t)).abs();
            if !diff.is_finite() || diff > worst {
                worst = diff;
                split = Some(t);
            }
        }
        if let Some(t) = split {
            keep.insert(t);
            if keep.len() > 2048 {
                return Err("キーが2048個を超えます。区間を短くするか、許す差を広げてください。");
            }
            pending.extend([(a, t), (t, b)]);
        }
    }
    let mut ops = Vec::new();
    for t in keep {
        ops.push(Op::PutKey(Key::new(
            0,
            addr.clone(),
            Time::fraction(t as i64, 60)?,
            Value::Number(at(&data, r, t)),
        )));
    }
    check_cancel(&cancel)?;
    data[1][1] = 1.;
    ops.push(Op::Set(id.at("fixedRange"), Value::Points(data)));
    Ok(ops)
}

/// 残してあるキーと固定時の点を切り替える。キー自体は変更しない。
pub fn use_keys(p: &Project, id: Id, enabled: bool) -> Checked<Vec<Op>> {
    let mut data = saved(p.item(id)?, "fixedRange").to_vec();
    header(&data)?;
    ensure(!enabled || !p.keys(&id.at("fixedValue")).is_empty())?;
    data[1][1] = if enabled { 1. } else { 0. };
    Ok(vec![Op::Set(id.at("fixedRange"), Value::Points(data))])
}

#[cfg(test)]
mod tests;
