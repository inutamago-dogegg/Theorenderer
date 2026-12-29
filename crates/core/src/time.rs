use super::*;
use std::cmp::Ordering;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Time {
    Seconds { seconds: f64 },
    Fraction { num: i64, den: u64 },
}
impl From<f64> for Time {
    fn from(seconds: f64) -> Self {
        Self::Seconds { seconds }
    }
}
impl Time {
    pub fn seconds(self) -> f64 {
        match self {
            Self::Seconds { seconds } => seconds,
            Self::Fraction { num, den } => num as f64 / den as f64,
        }
    }
    pub fn valid(self) -> bool {
        self.seconds().is_finite()
    }
    pub fn fraction(num: i64, den: u64) -> Checked<Self> {
        if den == 0 {
            return Err(INVALID);
        }
        let (mut a, mut b) = (num.unsigned_abs(), den);
        while b != 0 {
            (a, b) = (b, a % b)
        }
        Ok(Self::Fraction {
            num: (num as i128 / a as i128) as i64,
            den: den / a,
        })
    }
    pub fn compare(self, other: Self) -> Ordering {
        match (self, other) {
            (Self::Fraction { num: a, den: b }, Self::Fraction { num: c, den: d }) => {
                (a as i128 * d as i128).cmp(&(c as i128 * b as i128))
            }
            (Self::Seconds { seconds: a }, Self::Seconds { seconds: b }) => {
                a.partial_cmp(&b).unwrap_or(Ordering::Equal)
            }
            (Self::Seconds { seconds: a }, Self::Fraction { num, den }) => {
                let ordinary = a
                    .partial_cmp(&(num as f64 / den as f64))
                    .unwrap_or(Ordering::Equal);
                if !a.is_finite() || den == 0 {
                    return ordinary;
                }
                let s = a.to_string();
                let decimals = s.split_once('.').map_or(0, |p| p.1.len());
                let Some(scale) = 10i128.checked_pow(decimals as u32) else {
                    return ordinary;
                };
                let Some(l) = s
                    .replace('.', "")
                    .parse::<i128>()
                    .ok()
                    .and_then(|x| x.checked_mul(den as i128))
                else {
                    return ordinary;
                };
                (num as i128)
                    .checked_mul(scale)
                    .map_or(ordinary, |r| l.cmp(&r))
            }
            _ => other.compare(self).reverse(),
        }
    }
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq)]
pub enum Curve {
    Hold,
    #[default]
    Linear,
    Bezier([[f64; 2]; 2]),
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Key {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_range: Option<([f64; 2], Option<Box<Value>>)>,
    pub id: u64,
    pub target: Id,
    pub property: String,
    pub time: Time,
    pub value: Value,
    #[serde(default)]
    pub curve: Curve,
    #[serde(default)]
    pub manual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<Box<Accent>>,
    #[serde(default, flatten)]
    pub extra: Extra,
}
impl Key {
    pub fn new(id: u64, a: Addr, time: Time, value: Value) -> Self {
        Self {
            id,
            target: a.0,
            property: a.1,
            time,
            value,
            curve: Curve::Linear,
            manual: true,
            active_range: None,
            accent: None,
            extra: Extra::new(),
        }
    }
    pub fn addr(&self) -> Addr {
        self.target.at(&self.property)
    }
}
impl Editor {
    pub fn set_fps(&mut self, fps: Time) -> Checked<()> {
        if !fps.valid() || fps.seconds() <= 0. {
            return Err(INVALID);
        }
        let mut next = self.project().clone();
        next.fps = Some(fps);
        next.revision = next.revision.checked_add(1).ok_or(INVALID)?;
        self.commit(next);
        Ok(())
    }
}
impl Project {
    /// 値ごと、時刻順に並んだキー。時間欄も評価と同じ列を読む。
    pub fn motion_keys(&self) -> &[Key] {
        &self.motion.keys
    }
}
impl Motion {
    pub fn track(&self, a: &Addr) -> &[Key] {
        let before = self
            .keys
            .partition_point(|k| (k.target, &k.property) < (a.0, &a.1));
        let part = &self.keys[before..];
        &part[..part.partition_point(|k| k.target == a.0 && k.property == a.1)]
    }
    pub(crate) fn neighbors(&self, a: &Addr, t: Time) -> &[Key] {
        let keys = self.track(a);
        let n = keys.partition_point(|k| k.time.compare(t).is_le());
        let start = n.saturating_sub(1);
        let end = if n > 0 && keys[start].time.compare(t).is_eq() {
            n
        } else {
            (n + 1).min(keys.len())
        };
        &keys[start..end]
    }
    pub(crate) fn sort(&mut self) {
        Arc::make_mut(&mut self.keys).sort_by(|a, b| {
            (a.target, &a.property)
                .cmp(&(b.target, &b.property))
                .then_with(|| a.time.compare(b.time))
        })
    }
    pub(crate) fn put(&mut self, mut k: Key) -> Checked<()> {
        if !k.time.valid() {
            return Err(INVALID);
        }
        if let Time::Fraction { num, den } = k.time {
            k.time = Time::fraction(num, den)?
        }
        if let Some(old) = self
            .track(&k.addr())
            .iter()
            .find(|i| i.time.compare(k.time).is_eq())
        {
            if k.id != 0 && old.id != k.id {
                return Err("同じ時刻にキーがあります。別の時刻を指定してください。");
            }
            k.id = old.id;
        }
        if k.id == 0 {
            k.id = self.last_id.checked_add(1).ok_or(INVALID)?
        }
        let keys = Arc::make_mut(&mut self.keys);
        if k.id > self.last_id
            && keys.last().is_none_or(|last| {
                last.addr() < k.addr()
                    || last.addr() == k.addr() && last.time.compare(k.time).is_lt()
            })
        {
            self.last_id = k.id;
            keys.push(k);
            return Ok(());
        }
        if let Some(old) = keys.iter_mut().find(|x| x.id == k.id) {
            if old.addr() != k.addr() {
                return Err(INVALID);
            }
            *old = k
        } else {
            if k.id <= self.last_id {
                return Err(INVALID);
            }
            self.last_id = k.id;
            keys.push(k)
        }
        self.sort();
        Ok(())
    }
    pub(crate) fn raw_sample(&self, a: &Addr, time: Time) -> Checked<Option<(Value, Vec<u64>)>> {
        let keys = self.track(a);
        let outside = |k: &Key| {
            k.active_range
                .as_ref()
                .is_some_and(|([start, end], _)| time.seconds() < *start || time.seconds() >= *end)
        };
        let filtered;
        let keys = if keys.iter().any(outside) {
            filtered = keys
                .iter()
                .filter_map(|k| {
                    if !outside(k) {
                        return Some(k.clone());
                    }
                    let original = k.active_range.as_ref()?.1.as_deref()?;
                    Some(Key {
                        value: original.clone(),
                        ..k.clone()
                    })
                })
                .collect::<Vec<_>>();
            filtered.as_slice()
        } else {
            keys
        };
        let n = keys.partition_point(|k| k.time.compare(time).is_le());
        let Some(left) = keys.get(n.saturating_sub(1)) else {
            return Ok(None);
        };
        if n == 0 || n == keys.len() || left.time.compare(time).is_eq() || left.curve == Curve::Hold
        {
            return Ok(Some((left.value.clone(), vec![left.id])));
        }
        let right = &keys[n];
        let t =
            (time.seconds() - left.time.seconds()) / (right.time.seconds() - left.time.seconds());
        let blend = |x: f64, y: f64| {
            if let Curve::Bezier([a, b]) = left.curve {
                let bez = |s: f64, u: f64, v: f64, end: f64| {
                    3. * s * (1. - s) * ((1. - s) * u + s * v) + s * s * s * end
                };
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..48 {
                    let mid = (lo + hi) * 0.5;
                    if bez(mid, a[0], b[0], 1.) < t {
                        lo = mid
                    } else {
                        hi = mid
                    }
                }
                let z = bez((lo + hi) * 0.5, a[1], b[1], if x == y { 0. } else { 1. });
                if x == y { x + z } else { x + (y - x) * z }
            } else {
                x + (y - x) * t
            }
        };
        use Value::*;
        let v = match (&left.value, &right.value) {
            (Number(x), Number(y)) => Number(blend(*x, *y)),
            (Color(x), Color(y)) => Color(std::array::from_fn(|i| blend(x[i], y[i]))),
            (Vec2(x), Vec2(y)) => Vec2(std::array::from_fn(|i| blend(x[i], y[i]))),
            (Vec3(x), Vec3(y)) => Vec3(std::array::from_fn(|i| blend(x[i], y[i]))),
            _ => left.value.clone(),
        };
        Ok(Some((v, vec![left.id, right.id])))
    }
}

impl Project {
    pub fn motion_factor(&self, id: Id, key: &str) -> f64 {
        match self.read_value(&id.at(key)) {
            Ok(Value::Number(v)) => v,
            _ => 1.,
        }
    }
    pub fn animated_at(&self, a: &Addr, t: Time) -> Checked<Value> {
        match self.motion.sample(a, t)? {
            Some((v, _)) => Ok(v),
            None => self.read_value(a),
        }
    }
    pub fn original_at(&self, a: &Addr, t: Time) -> Checked<Value> {
        Ok(match self.motion.raw_sample(a, t)? {
            Some((v, _)) => v,
            None => self.read_value(a)?,
        })
    }
    pub(crate) fn motion_time(&self, a: &Addr, t: Time) -> Time {
        if !matches!(a.0.0, Kind::Object | Kind::Layer) || self.keys(a).is_empty() {
            return t;
        }
        let speed = self.motion_factor(a.0, "motion.speed");
        if speed == 1. {
            t
        } else {
            (t.seconds() * speed).into()
        }
    }
}
