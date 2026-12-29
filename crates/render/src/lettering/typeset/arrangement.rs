use super::*;
use theo_core::{
    Frame, Id, Project,
    placement::{self, CopyPose, number, value},
};

struct Letter {
    pose: CopyPose,
    scale: f64,
    alpha: f64,
    remaining: f64,
}

fn guide(p: &Project, f: &Frame, node: Id) -> Option<Vec<([f64; 2], f64)>> {
    let layer = p.layer(value(f, node, "textPath")?.id()?).ok()?;
    let Content::Vector(lines) = &layer.content else {
        return None;
    };
    let Value::Text(key) = value(f, node, "textLine")? else {
        return None;
    };
    let id = key.parse::<u64>().ok()?;
    let points = theo_core::drawing::flatten(lines.iter().find(|l| l.id == id)?);
    let transform = theo_core::drawing::pose(p, layer, Some(f));
    let mut prev = transform.screen(points.first()?.xy);
    let mut path = vec![(prev, 0.)];
    let mut length = 0.;
    for point in points {
        let [x, y] = transform.screen(point.xy);
        let distance = (x - prev[0]).hypot(y - prev[1]);
        if distance > 0. {
            length += distance;
            path.push((point.xy, length));
            prev = [x, y];
        }
    }
    (length > 0.).then_some(path)
}

fn ranks(count: usize, order: &str, seed: u64) -> Vec<usize> {
    let mut indexes: Vec<_> = (0..count).collect();
    match order {
        "reverse" => indexes.reverse(),
        "center" => indexes.sort_by_key(|i| (2 * i + 1).abs_diff(count)),
        "random" => indexes.sort_by_key(|&i| {
            let mut z = (i as u64 ^ seed).wrapping_add(0x9e3779b97f4a7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            z ^ (z >> 31)
        }),
        _ => {}
    }
    let mut ranks = vec![0; count];
    for (rank, i) in indexes.into_iter().enumerate() {
        ranks[i] = rank;
    }
    ranks
}

fn layout(
    p: &Project,
    f: &Frame,
    node: Id,
    unit: &str,
    v: &Values,
    s: &Settings,
    all: &[Cell<'_>],
) -> Vec<Letter> {
    let vertical = flag(v, "vertical");
    let mut groups = Vec::new();
    let mut start = 0;
    for (i, c) in all.iter().enumerate() {
        let separator = c.value.contains('\n') || (unit == "word" && c.ch.is_whitespace());
        if separator {
            if start < i {
                groups.push(start..i);
            }
            start = i + 1;
        } else if unit == "letter" && !c.pair {
            groups.push(start..i + 1);
            start = i + 1;
        }
    }
    if start < all.len() {
        groups.push(start..all.len());
    }
    let count = groups.len();
    let order = match value(f, node, "textOrder") {
        Some(Value::Choice(x)) => x.as_str(),
        _ => "forward",
    };
    let ranks = ranks(count, order, node.1);
    let n = |k| number(f, node, k);
    let path = guide(p, f, node);
    let follow = value(f, node, "followPath") == Some(&Value::Bool(true));
    let [ox, oy] = origin(v, p.size());
    let mut result = Vec::new();
    let min_step = groups
        .iter()
        .filter(|r| r.len() > 1)
        .map(|r| {
            all[r.clone()]
                .iter()
                .map(|c| f64::from(c.advance))
                .sum::<f64>()
        })
        .fold(0., f64::max);
    for (mut pose, range) in placement::text_poses(f, node, count, min_step)
        .into_iter()
        .zip(groups)
    {
        let index = pose.slot as usize;
        if let Some(path) = &path {
            let closed = path[0].0 == path.last().unwrap().0;
            let intervals = if closed {
                count
            } else {
                count.saturating_sub(1).max(1)
            };
            let t = index as f64 / intervals as f64 * path.last().unwrap().1;
            let j = path
                .partition_point(|&(_, d)| d < t)
                .clamp(1, path.len() - 1);
            let ([x, y], a) = path[j - 1];
            let ([u, w], b) = path[j];
            let k = (t - a) / (b - a);
            pose.offset = [x + (u - x) * k - ox, y + (w - y) * k - oy, 0.];
            pose.angle = n("turn").to_radians() + if follow { (w - y).atan2(u - x) } else { 0. };
        }
        let time =
            f.time.seconds() - pose.delay - n("textStart") - ranks[index] as f64 * n("textDelay");
        let remaining = 1. - (time / n("textDuration").max(0.001)).clamp(0., 1.);
        let scale = pose.scale * (1. + remaining * (n("textScale") / 100. - 1.));
        let alpha = pose.alpha * (1. + remaining * (n("textAlpha") / 100. - 1.));
        pose.angle += (num(v, "rotation", 0.) + remaining * n("textTurn")).to_radians();
        if vertical && follow {
            pose.angle -= std::f64::consts::FRAC_PI_2;
        }
        let (sin, cos) = pose.angle.sin_cos();
        let row = &all[range];
        let mut along = -row.iter().map(|c| f64::from(c.advance)).sum::<f64>() / 2.;
        for (i, c) in row.iter().enumerate() {
            let second = i > 0 && row[i - 1].pair;
            let advance = if second {
                -f64::from(row[i - 1].advance)
            } else {
                f64::from(c.advance)
            };
            let u = along + advance * 0.5;
            let shift = f64::from(c.shift);
            let (x, y) = if vertical { (shift, u) } else { (u, -shift) };
            let fix = s.fixes.get(&c.index).cloned().unwrap_or_default();
            let mut at = pose.clone();
            at.slot = c.index as i64;
            at.offset[0] += (x * cos - y * sin) * scale + remaining * n("textX") + fix.offset[0];
            at.offset[1] += (x * sin + y * cos) * scale + remaining * n("textY") + fix.offset[1];
            at.color = fix.color.or(at.color);
            result.push(Letter {
                pose: at,
                scale: scale * fix.scale,
                alpha,
                remaining,
            });
            along += f64::from(c.advance);
        }
    }
    result
}

pub fn letter_positions(p: &Project, f: &Frame, id: Id) -> Vec<CopyPose> {
    let Some(node) = placement::generator(f, id) else {
        return vec![];
    };
    let Some(unit) = placement::text_unit(f, node) else {
        return vec![];
    };
    let Ok(layer) = p.layer(id) else {
        return vec![];
    };
    let mut v = layer.values.clone();
    for (addr, x) in &f.values {
        if addr.0 == id {
            v.insert(addr.1.clone(), x.value.clone());
        }
    }
    let Ok(s) = Settings::read(&v) else {
        return vec![];
    };
    let mut positions: Vec<_> = layout(p, f, node, unit, &v, &s, &cells(&v, &s))
        .into_iter()
        .map(|x| x.pose)
        .collect();
    let [x, y] = origin(&v, p.size());
    for pose in &mut positions {
        pose.offset[0] += x - number(f, id, "position.x");
        pose.offset[1] += y - number(f, id, "position.y");
    }
    positions
}

pub(in crate::lettering) fn arranged(
    p: &Project,
    f: &Frame,
    node: Id,
    unit: &str,
    v: &Values,
    s: &Settings,
) -> Vec<(Path, Glyph)> {
    let all = cells(v, s);
    let vertical = flag(v, "vertical");
    let mut painter = Painter {
        dims: p.size(),
        vertical,
        latin: s.latin,
        shapes: vec![],
        edges: 0,
        rotated: true,
    };
    let [ox, oy] = origin(v, p.size());
    for letter in layout(p, f, node, unit, v, s, &all) {
        if letter.scale <= 0. || letter.alpha <= 0. {
            continue;
        }
        let i = letter.pose.slot as usize;
        let cell = &all[i];
        let mut g = cell.glyph;
        let size = (g.size * letter.scale as f32).min(2048.);
        let center = [
            (ox + letter.pose.offset[0]) as f32,
            (oy + letter.pose.offset[1]) as f32,
        ];
        g.size = size;
        g.p = center.map(|x| x - size * 0.5);
        let second = i > 0 && all[i - 1].pair;
        if second {
            g.p[0] += size * 0.5;
        }
        if let Some(color) = letter.pose.color {
            g.ink = color.map(|x| (255. * x).round() as u8);
        }
        if value(f, node, "textTint") == Some(&Value::Bool(true))
            && let Some(Value::Color(color)) = value(f, node, "textColor")
        {
            for (dst, src) in g.ink.iter_mut().zip(color) {
                *dst = (f64::from(*dst) * (1. - letter.remaining) + src * 255. * letter.remaining)
                    .round() as u8;
            }
        }
        g.ink[3] = (f64::from(g.ink[3]) * letter.alpha).round() as u8;
        let begin = painter.shapes.len();
        for ch in cell
            .value
            .chars()
            .filter(|ch| !matches!(*ch, '\u{200d}' | '\u{fe0f}' | '\r'))
        {
            painter.add(ch, cell.font, g, cell.pair || second);
        }
        for span in s.spans.iter().filter(|span| span.range.contains(&i)) {
            let Some(ruby) = &span.style.ruby else {
                continue;
            };
            let n = characters(ruby).count();
            let a = (i - span.range.start) * n / span.range.len();
            let b = (i + 1 - span.range.start) * n / span.range.len();
            let small = (size * 0.45).min(size / (b - a).max(1) as f32);
            for (j, r) in characters(ruby).skip(a).take(b - a).enumerate() {
                let u = (size - small * (b - a) as f32) * 0.5 + j as f32 * small;
                let [x, y] = g.p;
                let pos = if vertical {
                    [x + size, y + u]
                } else {
                    [x + u, y - small]
                };
                for ch in r.chars() {
                    painter.add(
                        ch,
                        cell.font,
                        Glyph {
                            p: pos,
                            size: small,
                            bold: false,
                            ..g
                        },
                        false,
                    );
                }
            }
        }
        let (sin, cos) = (letter.pose.angle as f32).sin_cos();
        for (path, glyph) in &mut painter.shapes[begin..] {
            path.opacity = Some(letter.alpha as f32);
            let [x, y] = glyph.p;
            let h = glyph.size;
            let dx = x + h * 0.5 - center[0];
            let dy = y + h * 0.5 - center[1];
            glyph.p = [
                center[0] + dx * cos - dy * sin - h * 0.5,
                center[1] + dx * sin + dy * cos - h * 0.5,
            ];
            for (a, b) in &mut path.edges {
                for point in [a, b] {
                    let u = point[0] - h * 0.5;
                    let w = h * 0.36 - point[1];
                    *point = [h * 0.5 + u * cos - w * sin, h * 0.36 - u * sin - w * cos];
                }
            }
        }
    }
    painter.shapes
}
