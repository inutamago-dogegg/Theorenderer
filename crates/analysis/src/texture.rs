use super::*;
#[derive(Debug, PartialEq)]
pub struct Texture {
    /// 縮小画の原寸・3・7・19 px 窓の隣接尺度間の Oklab 差 RMS（細→粗）。
    pub bands: [Measure<f32>; 3],
    /// 原画の明瞭な単調遷移の幅（px）。硬い側 10%、中央値、柔らかい側 90%。
    pub widths: Measure<[f32; 3]>,
    /// 幅を測った中心（原画 px）と幅（px）。
    pub contours: Vec<(Point, f32)>,
    /// 平坦な窓に限った対角高域成分の RMS（線形 Y）。
    pub grain: Measure<f32>,
    /// 採用した 8×8 px 窓の左上（原画 px）。
    pub flat: Vec<Point>,
}
pub(super) fn measure(
    g: &Grid,
    bands: [Measure<f32>; 3],
    cancel: &dyn Fn() -> bool,
) -> Measure<Texture> {
    let [w, h] = g.original;
    let v = &g.raw;
    let mut contours = vec![];
    // 軸を横切る単調な遷移を一度ずつ数え、孤立した急勾配で代表値を決めない。
    for (lines, len, stride, step) in [(h, w, w, 1), (w, h, 1, w)] {
        for row in 0..lines {
            if row % 32 == 0 {
                check(cancel)?
            }
            let base = row * stride;
            let mut i = 0;
            while i + 1 < len {
                let start = i;
                let a = v[base + i * step];
                let d = v[base + (i + 1) * step] - a;
                i += 1;
                if !d.is_finite() || d.abs() < 0.003 {
                    continue;
                }
                while i + 1 < len
                    && (v[base + (i + 1) * step] - v[base + i * step]) * d.signum() > 0.003
                {
                    i += 1
                }
                let span = (v[base + i * step] - a).abs();
                if span >= 0.12 && i - start <= 64 {
                    let p = point(base + start * step, w);
                    let q = point(base + i * step, w);
                    contours.push((
                        [(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5],
                        (i - start) as f32,
                    ))
                }
            }
        }
    }
    let widths = if contours.is_empty() {
        Err(NoContour)
    } else {
        let mut widths: Vec<_> = contours.iter().map(|s| s.1).collect();
        widths.sort_unstable_by(f32::total_cmp);
        Ok([1, 5, 9].map(|q| widths[(widths.len() - 1) * q / 10]))
    };
    let mut flat = vec![];
    let mut energy = 0f64;
    for y in (0..h.saturating_sub(7)).step_by(8) {
        check(cancel)?;
        'tile: for x in (0..w.saturating_sub(7)).step_by(8) {
            let mut sum = 0.;
            let mut sq = 0.;
            let mut high = 0.;
            let mut dx = 0.;
            let mut dy = 0.;
            for j in 0..8 {
                for k in 0..8 {
                    let i = (y + j) * w + x + k;
                    let a = v[i];
                    if !a.is_finite() {
                        continue 'tile;
                    }
                    sum += a;
                    sq += a * a;
                    if j < 7 && k < 7 {
                        let b = v[i + 1];
                        let c = v[i + w];
                        dx += (a - b).powi(2);
                        dy += (a - c).powi(2);
                        high += (a - b - c + v[i + w + 1]).powi(2) * 0.25
                    }
                }
            }
            // 白色雑音では縦横差分の分散は元の約2倍。方向性のある模様と周期模様を除く。
            let var = (sq / 64. - (sum / 64.).powi(2)).max(0.);
            if var > 0.0064
                || var > 1e-6
                    && [dx / 98., dy / 98., high / 49.]
                        .iter()
                        .any(|&s| s < var * 0.48 || s > var * 1.55)
            {
                continue;
            }
            flat.push([x as f32, y as f32]);
            energy += high as f64;
        }
    }
    let grain = if w < 8 || h < 8 {
        Err(TooSmall)
    } else if flat.is_empty() {
        Err(NoFlatArea)
    } else {
        Ok((energy / (flat.len() * 49) as f64).sqrt() as f32)
    };
    Ok(Texture {
        bands,
        widths,
        contours,
        grain,
        flat,
    })
}
