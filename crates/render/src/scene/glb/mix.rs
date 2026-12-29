use super::*;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::{
    collections::{BTreeMap, HashSet},
    io::Read,
};
use theo_core::motion_mix::Mix;

type TargetCache = Option<([u8; 32], Arc<Source>)>;
type ExternalCache = Option<(String, Arc<gltf::Gltf>)>;
thread_local! {
    static TARGET: RefCell<TargetCache> = const {RefCell::new(None)};
    static EXTERNAL: RefCell<ExternalCache> = const {RefCell::new(None)};
}

fn external(file: &theo_core::storage::AssetFile) -> Option<Arc<gltf::Gltf>> {
    EXTERNAL.with(|slot| {
        if let Some((hash, src)) = &*slot.borrow()
            && hash == file.sha256()
        {
            return Some(src.clone());
        }
        let mut data = Vec::new();
        file.open_verified()
            .ok()?
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut data)
            .ok()?;
        let src = Arc::new(bounded(&data)?);
        slot.replace(Some((file.sha256().to_owned(), src.clone())));
        Some(src)
    })
}

const LIMIT: usize = 64 << 20;
const BAD: &str = "動きの番号、骨、GLBの大きさと内容を確認してください。";

#[derive(Debug, Default)]
pub struct BoneMatch {
    /// 動きごとの、対象に対応する部位と対応しない名前。
    pub animated: Vec<(Vec<usize>, Vec<String>)>,
    pub matched: Vec<(usize, usize)>,
    pub source_only: Vec<(usize, String)>,
    pub target_only: Vec<(usize, String)>,
    pub bones: Vec<(usize, String)>,
    pub clips: Vec<(String, f32)>,
}

fn names(file: &gltf::Gltf) -> Vec<String> {
    file.nodes()
        .map(|n| n.name().unwrap_or_default().to_owned())
        .collect()
}

fn unique(names: &[String]) -> HashMap<&str, Option<usize>> {
    let mut map = HashMap::new();
    for (i, name) in names.iter().enumerate() {
        if !name.trim().is_empty() {
            map.entry(name.as_str())
                .and_modify(|n| *n = None)
                .or_insert(Some(i));
        }
    }
    map
}

fn mapping(target: &gltf::Gltf, source: &gltf::Gltf) -> BoneMatch {
    let mut report = BoneMatch::default();
    let a = names(source);
    let b = names(target);
    let from = unique(&a);
    let to = unique(&b);
    let mut used = HashSet::new();
    for (i, name) in a.iter().enumerate() {
        let dest = if std::ptr::eq(target, source) {
            Some(i)
        } else if from.get(name.as_str()) == Some(&Some(i)) {
            to.get(name.as_str()).copied().flatten()
        } else {
            None
        };
        if let Some(j) = dest {
            used.insert(j);
            report.matched.push((i, j));
        } else {
            report.source_only.push((i, name.clone()));
        }
    }
    for (j, name) in b.into_iter().enumerate() {
        if !used.contains(&j) {
            report.target_only.push((j, name.clone()));
        }
        report.bones.push((j, name));
    }
    report
}

fn bounded(bytes: &[u8]) -> Option<gltf::Gltf> {
    if bytes.len() > LIMIT || gltf::binary::Glb::from_slice(bytes).ok()?.json.len() > 4 << 20 {
        return None;
    }
    let file = compressed::open(bytes, &mut vec![])?;
    if file.nodes().count() > 4096
        || file.animations().count() > 4096
        || file
            .nodes()
            .any(|n| n.name().is_some_and(|s| s.len() > 256))
        || file
            .accessors()
            .any(|a| a.count() == 0 || a.count() > 1_000_000)
        || file.blob.as_ref().is_some_and(|b| b.len() > LIMIT)
    {
        return None;
    }
    let mut budget = 4_000_000usize;
    let mut channels = 0;
    if file.images().count() > 16 {
        return None;
    }
    for a in file.animations() {
        for ch in a.channels() {
            channels += 1;
            if channels > 12288 {
                return None;
            }
            budget = budget.checked_sub(ch.sampler().input().count())?;
            budget = budget.checked_sub(ch.sampler().output().count())?;
        }
    }
    Some(file)
}

fn duration(a: gltf::animation::Animation<'_>, bin: &[u8]) -> Option<f32> {
    let mut end = 0f32;
    for ch in a.channels() {
        let t = ch
            .reader(|b| (b.index() == 0).then_some(bin))
            .read_inputs()?
            .last()?;
        if !t.is_finite() || t < 0. {
            return None;
        }
        end = end.max(t);
    }
    Some(end)
}

/// 同じファイルなら source を省略。名前のない骨も番号で区別する。
pub fn inspect_motion(target: &[u8], source: Option<&[u8]>) -> Result<BoneMatch> {
    catch_unwind(|| {
        let target = bounded(target)?;
        let external = match source {
            Some(bytes) => Some(bounded(bytes)?),
            None => None,
        };
        let src = external.as_ref().unwrap_or(&target);
        let mut report = mapping(&target, src);
        for a in src.animations() {
            let mut parts = Vec::new();
            let mut missing = Vec::new();
            for channel in a.channels() {
                let node = channel.target().node();
                if let Some((_, dest)) = report.matched.iter().find(|(n, _)| *n == node.index()) {
                    parts.push(*dest);
                } else if let Some(name) = node.name() {
                    missing.push(name.to_owned());
                }
            }
            parts.sort_unstable();
            parts.dedup();
            missing.sort();
            missing.dedup();
            report.animated.push((parts, missing));
            let title = a
                .name()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("動き {}", a.index() + 1));
            report
                .clips
                .push((title, duration(a, src.blob.as_deref()?)?));
        }
        Some(report)
    })
    .ok()
    .flatten()
    .ok_or_else(|| Error::other(BAD))
}

impl Model {
    pub(in crate::scene) fn mixed(
        bytes: &[u8],
        mix: &Mix,
        frame: &Frame,
        clip: usize,
        time: f32,
        morph: bool,
    ) -> Result<Self> {
        mix.check().map_err(Error::other)?;
        let mut model = Self::default();
        catch_unwind(AssertUnwindSafe(|| {
            if bytes.len() > LIMIT {
                return None;
            }
            let key: [u8; 32] = Sha256::digest(bytes).into();
            let mut source = TARGET.with(|slot| {
                if let Some((hash, src)) = &*slot.borrow()
                    && hash == &key
                {
                    return Some(src.clone());
                }
                bounded(bytes)?;
                let src = Arc::new(model.prepare(bytes)?);
                slot.replace(Some((key, src.clone())));
                Some(src)
            });
            source.as_ref()?;
            model.load(bytes, clip, time, &mut source, morph, Some((mix, frame)))
        }))
        .ok()
        .flatten()
        .ok_or_else(|| Error::other(BAD))?;
        Ok(model)
    }
}

fn blend(a: Mat4, b: Mat4, w: f32) -> Option<Mat4> {
    if w == 0. {
        return Some(a);
    }
    if w == 1. {
        return Some(b);
    }
    let (s, r, t) = a.to_scale_rotation_translation();
    let (u, q, v) = b.to_scale_rotation_translation();
    let m = Mat4::from_scale_rotation_translation(s.lerp(u, w), r.slerp(q, w), t.lerp(v, w));
    m.is_finite().then_some(m)
}

fn subtree(file: &gltf::Gltf, root: usize) -> Option<HashSet<usize>> {
    let mut stack = vec![file.nodes().nth(root)?];
    let mut seen = HashSet::new();
    while let Some(node) = stack.pop() {
        if seen.insert(node.index()) {
            stack.extend(node.children());
        }
    }
    Some(seen)
}

fn sample(
    file: &gltf::Gltf,
    index: usize,
    time: f32,
    map: &HashMap<usize, usize>,
    mask: Option<&HashSet<usize>>,
    pose: &mut [Mat4],
    warnings: &mut Vec<String>,
) -> Option<()> {
    let bin = file.blob.as_deref()?;
    for ch in file.animations().nth(index)?.channels() {
        let Some(&j) = map.get(&ch.target().node().index()) else {
            continue;
        };
        if mask.is_some_and(|set| !set.contains(&j)) {
            continue;
        }
        let reader = ch.reader(|b| (b.index() == 0).then_some(bin));
        let times: Vec<_> = reader.read_inputs()?.collect();
        if times.iter().any(|x| !x.is_finite()) || times.windows(2).any(|p| p[0] >= p[1]) {
            return None;
        }
        let hi = times
            .partition_point(|t| *t <= time)
            .min(times.len().checked_sub(1)?);
        let lo = hi.saturating_sub(1);
        let w = match ch.sampler().interpolation() {
            Interpolation::Step => {
                if time >= times[hi] {
                    1.
                } else {
                    0.
                }
            }
            Interpolation::CubicSpline => {
                warnings.push(format!("動き {} の曲線補間は使えません", index + 1));
                continue;
            }
            _ if lo == hi => 0.,
            _ => ((time - times[lo]) / (times[hi] - times[lo])).clamp(0., 1.),
        };
        let m = pose.get_mut(j)?;
        let (mut s, mut r, mut t) = m.to_scale_rotation_translation();
        let vector =
            |v: Vec<[f32; 3]>| Some(Vec3::from(*v.get(lo)?).lerp(Vec3::from(*v.get(hi)?), w));
        match reader.read_outputs()? {
            ReadOutputs::Translations(v) => t = vector(v.collect())?,
            ReadOutputs::Scales(v) => s = vector(v.collect())?,
            ReadOutputs::Rotations(v) => {
                let v: Vec<_> = v.into_f32().collect();
                r = Quat::from_array(*v.get(lo)?)
                    .normalize()
                    .slerp(Quat::from_array(*v.get(hi)?).normalize(), w);
            }
            _ => {
                warnings.push(format!("動き {} の形の変化は使えません", index + 1));
                continue;
            }
        }
        *m = Mat4::from_scale_rotation_translation(s, r, t);
        if !m.is_finite() {
            return None;
        }
    }
    Some(())
}

pub(super) fn apply(
    target: &Source,
    mix: &Mix,
    frame: &Frame,
    local: &mut [Mat4],
    warnings: &mut Vec<String>,
) -> Option<()> {
    let now = frame.motion_time(mix);
    let rest = local.to_vec();
    let mut active: Vec<_> = mix
        .0
        .iter()
        .filter(|c| now >= c.start && now < c.start + c.length)
        .collect();
    active.sort_by(|a, b| {
        a.overlay
            .is_some()
            .cmp(&b.overlay.is_some())
            .then(a.start.total_cmp(&b.start))
    });
    let mut files = BTreeMap::new();
    let mut budget = 128usize << 20;
    let mut work = 8_000_000usize;
    let mut previous_end: Option<f64> = None;
    for c in active {
        let src: &gltf::Gltf = if let Some(id) = c.source {
            if let std::collections::btree_map::Entry::Vacant(entry) = files.entry(id) {
                let file = frame.motion_files.get(&id)?;
                let size = usize::try_from(file.bytes()).ok()?;
                budget = budget.checked_sub(size)?;
                if size > LIMIT {
                    return None;
                }
                entry.insert(external(file)?);
            }
            files.get(&id)?.as_ref()
        } else {
            &target.file
        };
        for ch in src.animations().nth(c.index)?.channels() {
            work = work
                .checked_sub(ch.sampler().input().count())?
                .checked_sub(ch.sampler().output().count())?;
        }
        let report = mapping(&target.file, src);
        if !report.source_only.is_empty() || !report.target_only.is_empty() {
            warnings.push(format!(
                "動き {} で名前が合わない部位は、動き側に {} 個、物体側に {} 個あります",
                c.index + 1,
                report.source_only.len(),
                report.target_only.len()
            ));
        }
        let map = report.matched.into_iter().collect();
        let end = f64::from(duration(
            src.animations().nth(c.index)?,
            src.blob.as_deref()?,
        )?);
        let elapsed = (now - c.start) * c.speed;
        let time = if c.repeat && end > 0. {
            elapsed.rem_euclid(end)
        } else {
            elapsed.min(end)
        };
        let (mut pose, mask, weight) = if let Some((root, strength)) = c.overlay {
            let mask = if root == theo_core::motion_mix::ALL_BONES {
                None
            } else {
                Some(subtree(&target.file, root)?)
            };
            (local.to_vec(), mask, strength)
        } else {
            let mut weight = 1.;
            if c.blend
                && let Some(until) = previous_end
            {
                let overlap = until.min(c.start + c.length) - c.start;
                let x = ((now - c.start) / overlap).clamp(0., 1.);
                weight = (x * x * (3. - 2. * x)) as f32;
            }
            previous_end = Some(c.start + c.length);
            (rest.clone(), None, weight)
        };
        sample(
            src,
            c.index,
            time as f32,
            &map,
            mask.as_ref(),
            &mut pose,
            warnings,
        )?;
        for (m, p) in local.iter_mut().zip(pose) {
            if *m != p {
                *m = blend(*m, p, weight)?;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests;
