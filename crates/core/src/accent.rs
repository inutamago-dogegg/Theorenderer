use super::*;
use validate::ensure;
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Accent {
    pub name: String,
    pub after: Option<u64>,
    // 揺れ、溜め、行き過ぎ、追従。手直しの時刻はキーからの秒数。
    pub amounts: [Option<f64>; 4],
    pub fixes: Vec<(f64, f64)>,
    pub muted: bool,
}
impl Motion {
    pub(crate) fn check_links(&self) -> Checked<()> {
        let mut links = BTreeMap::new();
        for k in self.keys.iter() {
            if let Some(a) = &k.accent {
                ensure(
                    a.amounts.iter().flatten().all(|v| v.is_finite())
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
        let mut result = self.raw_sample(a, time)?;
        let Some((Value::Number(out), _)) = &mut result else {
            return Ok(result);
        };
        let base = *out;
        let keys = self.track(a);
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
            if (0.0..1.).contains(&t) {
                *out += sign * shake * (t * std::f64::consts::TAU * 3.).sin() * (1. - t).powi(2)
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
                if (t - dt).abs() < 1e-7 {
                    *out += v
                }
            }
        }
        Ok(result)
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
