use super::*;
use validate::ensure;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Accent {
    pub name: String,
    pub after: Option<u64>,
    // 揺れ、溜め、行き過ぎ、追従。手直しの時刻はキーからの秒数。
    pub amounts: [Option<f64>; 4],
    pub fixes: Vec<(f64, f64)>,
    // fixes のうち、前後につなぐ点の時刻と片側の長さ（キーからの秒数）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<(f64, f64)>,
    pub muted: bool,
}
impl Motion {
    pub(crate) fn check_links(&self) -> Checked<()> {
        let mut links = BTreeMap::new();
        for k in self.keys.iter() {
            if let Some(a) = &k.accent {
                ensure(
                    a.spans
                        .iter()
                        .all(|(t, w)| t.is_finite() && w.is_finite() && *w > 0.)
                        && a.amounts.iter().flatten().all(|v| v.is_finite())
                        && a.fixes.iter().all(|(t, v)| t.is_finite() && v.is_finite()),
                )?;
                links.insert(k.id, a.as_ref());
            }
        }
        let mut done = std::collections::BTreeSet::new();
        for &id in links.keys() {
            let mut path = std::collections::BTreeSet::new();
            let mut at = id;
            while !done.contains(&at) {
                if !path.insert(at) {
                    return Err(
                        "結べません。動きが一周して元に戻ります。元の動きは残っています。別の節目を選んでください。",
                    );
                }
                let Some(parent) = links[&at].after else {
                    break;
                };
                if links.get(&parent).is_none_or(|a| a.name.is_empty()) {
                    return Err(
                        "結んだキーがあるため節目を外せません。元の動きは残っています。先に結び付きを外してください。",
                    );
                }
                at = parent;
            }
            done.extend(path);
        }
        Ok(())
    }
    pub(crate) fn sample(&self, a: &Addr, time: Time) -> Checked<Option<(Value, Vec<u64>)>> {
        self.sample_mode(a, time, true)
    }
    fn sample_mode(
        &self,
        a: &Addr,
        time: Time,
        detail: bool,
    ) -> Checked<Option<(Value, Vec<u64>)>> {
        let mut result = self.raw_sample(a, time)?;
        let Some((Value::Number(out), _)) = &mut result else {
            return Ok(result);
        };
        let base = *out;
        let keys = self.track(a);
        let mut shake_total = 0.;
        let mut left = None;
        let mut right = None;
        for (i, k) in keys.iter().enumerate() {
            let Some(ac) = k.accent.as_deref().filter(|v| !v.muted) else {
                continue;
            };
            let t = time.seconds() - k.time.seconds();
            let [shake, wind, over, follow] = ac.amounts.map(|v| v.unwrap_or_default());
            let sign = match (i.checked_sub(1).map(|j| &keys[j].value), &k.value) {
                (Some(Value::Number(x)), Value::Number(y)) if y < x => -1.,
                _ => 1.,
            };
            if detail && (0.0..1.).contains(&t) {
                let wave = sign * shake * (t * std::f64::consts::TAU * 3.).sin() * (1. - t).powi(2);
                shake_total += wave;
                *out += wave;
            }
            if (-0.4..0.).contains(&t) {
                *out -= sign * wind * (-t * std::f64::consts::PI / 0.4).sin()
            }
            if (0.0..0.4).contains(&t) {
                *out += sign * over * (t * std::f64::consts::PI / 0.4).sin()
            }
            if follow != 0. {
                let source = ac
                    .after
                    .and_then(|id| self.keys.iter().find(|k| k.id == id))
                    .map_or_else(|| a.clone(), Key::addr);
                let late = (time.seconds() - 0.1).max(0.);
                if let Some((Value::Number(v), _)) = self.raw_sample(&source, late.into())? {
                    let origin = if source == *a {
                        base
                    } else if let Value::Number(start) = self.track(&source)[0].value {
                        start
                    } else {
                        continue;
                    };
                    *out += follow * (v - origin);
                }
            }
            for &(dt, v) in &ac.fixes {
                if let Some(width) = ac.span(dt) {
                    if detail {
                        let distance = t - dt;
                        let side = if distance >= 0. {
                            &mut left
                        } else {
                            &mut right
                        };
                        if side.is_none_or(|(d, _, _): (f64, f64, f64)| distance.abs() < d) {
                            *side = Some((distance.abs(), width, v));
                        }
                    }
                } else if detail && (t - dt).abs() < 1e-7 {
                    *out += v
                }
            }
        }
        // 隣の点を越えず、両端で傾きがゼロになるように差をつなぐ。
        for (point, other) in [(left, right), (right, left)] {
            if let Some((distance, width, delta)) = point {
                let span = other.map_or(width, |(d, _, _)| width.min(distance + d));
                if distance < span {
                    let u = 1. - distance / span;
                    *out += (delta - shake_total) * u * u * (3. - 2. * u);
                }
            }
        }
        Ok(result)
    }
}
impl Accent {
    pub fn span(&self, dt: f64) -> Option<f64> {
        self.spans
            .iter()
            .find(|(at, _)| (*at - dt).abs() < 1e-7)
            .map(|x| x.1)
    }
    pub fn remove_fix(&mut self, dt: f64) {
        self.fixes.retain(|(at, _)| (*at - dt).abs() >= 1e-7);
        self.spans.retain(|(at, _)| (*at - dt).abs() >= 1e-7);
    }
}
impl Project {
    // 追従を含む基準からの差を残す。揺れの強さが変わっても中心で打ち消す。
    pub fn retouch(&self, a: &Addr, time: Time, wanted: f64, width: f64) -> Option<Key> {
        let at = time.seconds();
        let mut owner = None;
        let mut radius = width;
        for k in self.keys(a) {
            let Some(ac) = k.accent.as_deref().filter(|ac| !ac.muted) else {
                continue;
            };
            let dt = at - k.time.seconds();
            if let Some(existing) = ac.span(dt) {
                radius = existing;
                owner = Some(k);
                break;
            }
            if (ac.amounts[0].is_some() || ac.amounts[3].is_some())
                && owner.is_none_or(|old: &Key| dt.abs() < (at - old.time.seconds()).abs())
            {
                owner = Some(k);
            }
        }
        let mut key = owner?.clone();
        let dt = at - key.time.seconds();
        let (Value::Number(mut base), _) = self.motion.sample_mode(a, time, false).ok()?? else {
            return None;
        };
        for k in self.keys(a).iter().filter(|k| k.id != key.id) {
            if let Some(ac) = k.accent.as_deref().filter(|ac| !ac.muted) {
                for &(offset, v) in &ac.fixes {
                    if (at - k.time.seconds() - offset).abs() < 1e-7 && ac.span(offset).is_none() {
                        base += v;
                    }
                }
            }
        }
        let ac = key.accent.as_mut()?;
        ac.remove_fix(dt);
        ac.fixes.push((dt, wanted - base));
        ac.spans.push((dt, radius));
        Some(key)
    }
}

#[test]
fn motion_accents() {
    let a = Id(Kind::Object, 1).at("position.y");
    let mut m = Motion::default();
    let mut begin = Key::new(1, a.clone(), 0.0.into(), Value::Number(0.));
    let mut end = Key::new(2, a.clone(), 1.0.into(), Value::Number(2.));
    begin.accent = Some(Box::new(Accent {
        name: "出発".into(),
        after: Some(2),
        ..Default::default()
    }));
    end.accent = Some(Box::new(Accent {
        name: "停止".into(),
        after: Some(1),
        ..Default::default()
    }));
    m.put(begin).unwrap();
    m.put(end.clone()).unwrap();
    assert!(m.check_links().unwrap_err().contains("一周"));
    end.accent.as_mut().unwrap().after = None;
    for (i, t) in [1.05, 0.8, 1.2, 0.9].into_iter().enumerate() {
        let ac = end.accent.as_mut().unwrap();
        ac.amounts = [None; 4];
        ac.amounts[i] = Some(1.);
        m.put(end.clone()).unwrap();
        m.check_links().unwrap();
        let base = m.raw_sample(&a, t.into()).unwrap();
        let effect = m.sample(&a, t.into()).unwrap();
        assert_ne!(base, effect);
        end.accent.as_mut().unwrap().fixes = vec![(t - 1., 0.5)];
        m.put(end.clone()).unwrap();
        assert_ne!(m.sample(&a, t.into()).unwrap(), effect);
        end.accent.as_mut().unwrap().muted = true;
        m.put(end.clone()).unwrap();
        assert_eq!(base, m.sample(&a, t.into()).unwrap());
        let ac = end.accent.as_mut().unwrap();
        ac.muted = false;
        ac.fixes.clear();
    }
}

#[test]
fn retouch_keeps_the_pose_when_shake_changes_and_follows_a_revised_target() {
    let mut p = Project::new("球".into(), 64, 64).unwrap();
    let id = p.layers()[0].uid();
    let x = id.at("position.x");
    let y = id.at("position.y");
    let mut origin = Key::new(1, x.clone(), 0.0.into(), Value::Number(0.));
    origin.accent = Some(Box::new(Accent {
        name: "始まり".into(),
        ..Default::default()
    }));
    let mut end = Key::new(2, x, 1.0.into(), Value::Number(10.));
    let mut k = Key::new(3, y.clone(), 0.0.into(), Value::Number(1.));
    k.accent = Some(Box::new(Accent {
        after: Some(1),
        amounts: [Some(2.), None, None, Some(1.)],
        ..Default::default()
    }));
    for key in [origin, end.clone(), k] {
        p.motion.put(key).unwrap();
    }
    let sample = |p: &Project, t: f64| p.animated_at(&y, t.into()).unwrap().number().unwrap();
    let before = p.clone();
    for value in [6., 8.] {
        let key = p.retouch(&y, 0.4.into(), value, 0.2).unwrap();
        p.motion.put(key).unwrap();
        assert!((sample(&p, 0.4) - value).abs() < 1e-8);
    }
    for t in [0.15, 0.65] {
        assert_eq!(sample(&p, t), sample(&before, t));
    }
    for edge in [0.2, 0.6] {
        for t in [edge - 1e-6, edge + 1e-6] {
            assert!((sample(&p, t) - sample(&before, t)).abs() < 1e-8);
        }
    }
    let mut key = p.keys(&y)[0].clone();
    let ac = key.accent.as_mut().unwrap();
    assert_eq!(ac.fixes.len(), 1);
    ac.amounts[0] = Some(7.);
    p.motion.put(key).unwrap();
    assert!((sample(&p, 0.4) - 8.).abs() < 1e-8);
    let prior = sample(&p, 0.4) - sample(&before, 0.4);
    end.value = Value::Number(20.);
    p.motion.put(end.clone()).unwrap();
    let mut revised = before;
    revised.motion.put(end).unwrap();
    assert!(sample(&p, 0.4) > 8.);
    assert!((sample(&p, 0.4) - sample(&revised, 0.4) - prior).abs() < 1e-8);
}
