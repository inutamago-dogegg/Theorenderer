//! 物体ごとの動き。旧版が保持する任意項目にだけ保存する。
use super::*;

const FIELD: &str = "theoMotionMix";
/// 有効な部位番号の範囲外。動きに含まれる全ての部位を重ねる。
pub const ALL_BONES: usize = 4096;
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
                        .is_some_and(|(n, w)| n > ALL_BONES || !(0.0..=1.).contains(&w))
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
    /// 差し替え前のモデルを動きの出所として、形と一緒に一手で残す。
    pub fn replace_with_motion(&mut self, id: Id, ops: Vec<Op>, mix: Mix) -> Checked<()> {
        if self.active.is_some() {
            return Err(LOCKED);
        }
        let p = self.project();
        let next = p.trial(&p.batch(Origin::Screen, ops), &Grant::manual(), false)?;
        let next = Editor::new(next).motion_preview(id, mix, None)?;
        self.commit(next);
        Ok(())
    }

    /// 一度の確定で一手。空の列で元の単独再生に戻す。
    pub fn set_motion_mix(&mut self, id: Id, mix: Mix) -> Checked<()> {
        self.place_motion(id, mix, None)
    }

    pub fn place_motion(&mut self, id: Id, mix: Mix, import: Option<Op>) -> Checked<()> {
        let next = self.motion_preview(id, mix, import)?;
        self.commit(next);
        Ok(())
    }

    pub fn audition_motion(&self, id: Id, clip: Clip, seconds: f64) -> Checked<Project> {
        if !seconds.is_finite() || seconds < 0. {
            return Err(BAD);
        }
        let mut p = self.motion_preview(id, Mix(vec![clip]), None)?;
        p.stamp.audition = Some((id, seconds));
        Ok(p)
    }

    pub fn motion_preview(&self, id: Id, mix: Mix, import: Option<Op>) -> Checked<Project> {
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
        let mut next = match import {
            Some(op @ Op::Imported(..)) => {
                p.trial(&p.batch(Origin::Screen, vec![op]), &Grant::manual(), false)?
            }
            Some(_) => return Err(BAD),
            None => p.clone(),
        };
        for src in mix.0.iter().filter_map(|c| c.source) {
            if next.item(src)?.values.get("type") != Some(&glb) {
                return Err(BAD);
            }
        }
        let extra = &mut next.item_mut(id)?.extra;
        if mix.0.is_empty() {
            extra.remove(FIELD);
        } else {
            extra.insert(FIELD.into(), serde_json::to_value(mix).map_err(|_| BAD)?);
        }
        if next.revision == p.revision {
            next.touch(None);
        }
        Ok(next)
    }
}
