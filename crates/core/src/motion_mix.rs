//! 物体ごとの動き。旧版が保持する任意項目にだけ保存する。
use super::*;

const FIELD: &str = "theoMotionMix";
const BAD: &str = "動きの素材、時間、重ねる範囲を確認してください。";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    /// None は物体自身の GLB。
    pub source: Option<Id>,
    pub index: usize,
    pub start: f64,
    pub length: f64,
    pub speed: f64,
    pub repeat: bool,
    pub blend: bool,
    /// 対象モデルのノード番号と強さ。指定なしは土台。
    pub overlay: Option<(usize, f32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Mix(pub Vec<Clip>);

impl Mix {
    pub fn check(&self) -> Checked<()> {
        if self.0.len() > 128
            || self.0.iter().any(|c| {
                c.index >= 4096
                    || !(0.0..=86400.).contains(&c.start)
                    || !(0.000001..=86400.).contains(&c.length)
                    || !(0.01..=100.).contains(&c.speed)
                    || c.source.is_some_and(|id| id.0 != Kind::Asset || id.1 == 0)
                    || c.overlay
                        .is_some_and(|(n, w)| n >= 4096 || !(0.0..=1.).contains(&w))
            })
        {
            return Err(BAD);
        }
        Ok(())
    }
}

pub fn read(item: &Item) -> Checked<Option<Mix>> {
    let Some(raw) = item.extra.get(FIELD) else {
        return Ok(None);
    };
    let rows = raw.as_array().filter(|a| a.len() <= 128).ok_or(BAD)?;
    let mix = Mix::deserialize(raw).map_err(|_| BAD)?;
    mix.check()?;
    Ok((!rows.is_empty()).then_some(mix))
}

impl Editor {
    /// 一度の確定で一手。空の列で元の単独再生に戻す。
    pub fn set_motion_mix(&mut self, id: Id, mix: Mix) -> Checked<()> {
        mix.check()?;
        let p = self.project();
        if self.active.is_some() || p.fixed().contains(&id) {
            return Err(LOCKED);
        }
        let glb = Value::Choice("glb".into());
        if p.revision == u64::MAX
            || id.0 != Kind::Object
            || p.item(id)?.values.get("shape") != Some(&glb)
        {
            return Err(BAD);
        }
        for src in mix.0.iter().filter_map(|c| c.source) {
            if p.item(src)?.values.get("type") != Some(&glb) {
                return Err(BAD);
            }
        }
        let mut next = p.clone();
        let extra = &mut next.item_mut(id)?.extra;
        if mix.0.is_empty() {
            extra.remove(FIELD);
        } else {
            extra.insert(FIELD.into(), serde_json::to_value(mix).map_err(|_| BAD)?);
        }
        next.touch(None);
        self.commit(next);
        Ok(())
    }
}
