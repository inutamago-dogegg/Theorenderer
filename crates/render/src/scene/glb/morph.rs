use super::*;

pub(super) fn sample(
    values: impl Iterator<Item = f32>,
    count: usize,
    lo: usize,
    hi: usize,
    t: f32,
) -> Option<Vec<f32>> {
    let values: Vec<_> = values.take(1_000_001).collect();
    let n = values.len().checked_div(count)?;
    if !(1..=64).contains(&n) || values.len() > 1_000_000 || n * count != values.len() {
        return None;
    }
    (0..n)
        .map(|i| {
            let a = *values.get(lo * n + i)?;
            let b = *values.get(hi * n + i)?;
            Some(a + (b - a) * t)
        })
        .collect()
}

pub(super) fn apply<P, N, T>(
    targets: impl Iterator<Item = (Option<P>, Option<N>, Option<T>)>,
    weights: &[f32],
    pos: &mut [Vec3],
    normals: &mut [Vec3],
) -> Option<()>
where
    P: Iterator<Item = [f32; 3]>,
    N: Iterator<Item = [f32; 3]>,
{
    if weights.is_empty() {
        return Some(());
    }
    if weights.len() > 64 || pos.len().checked_mul(weights.len())? > 16_000_000 {
        return None;
    }
    let mut count = 0;
    for (i, (p, n, _)) in targets.enumerate() {
        let w = *weights.get(i)?;
        if !w.is_finite() {
            return None;
        }
        count += 1;
        if let Some(mut offsets) = p {
            for v in &mut *pos {
                *v += Vec3::from(offsets.next()?) * w;
            }
        }
        if let Some(mut offsets) = n {
            for v in &mut *normals {
                *v += Vec3::from(offsets.next()?) * w;
                if !v.is_finite() {
                    return None;
                }
            }
        }
    }
    (count == weights.len()).then_some(())
}
