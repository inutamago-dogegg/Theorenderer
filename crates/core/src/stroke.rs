use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Media {
    pub density: bool,
    pub ignore_pressure: bool,
    pub curve: f32,
    pub tilt: f32,
    pub speed: f32,
    pub start: f32,
    pub end: f32,
    pub smooth: f32,
    pub spacing: f32,
    pub scatter: f32,
    pub grain: f32,
    pub softness: f32,
    pub rim: f32,
    pub bleed: f32,
    pub mix: f32,
    pub blur: f32,
    pub square: bool,
    pub tip: Vec<u8>,
}
impl Media {
    fn stamped(&self) -> bool {
        self.square || self.spacing > 0. || self.scatter > 0. || self.tip.len() == 1024
    }
    fn weight(&self, pressure: Option<f32>, tilt: f32, speed: f32) -> f32 {
        let p = if self.ignore_pressure {
            1.
        } else {
            force(pressure).powf(2f32.powf(self.curve))
        };
        (p * (1. + self.tilt * tilt.clamp(0., 1.)) / (1. + self.speed * speed.clamp(0., 3.)))
            .clamp(0., 2.)
    }
}
fn noise(x: u32, y: u32) -> f32 {
    let mut a = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263));
    a = (a ^ (a >> 13)).wrapping_mul(1274126177);
    (a ^ (a >> 16)) as f32 / u32::MAX as f32
}

impl Editor {
    pub fn begin_grid(&mut self, at: [f32; 2]) -> Result<(), &'static str> {
        self.start_stroke(
            at,
            None,
            Some(self.project.workspace.brush.diameter.round().max(1.)),
            None,
            false,
        )
    }
    pub fn begin(&mut self, at: [f32; 2]) -> Result<(), &'static str> {
        self.begin_pressure(at, None)
    }
    pub fn begin_pressure(
        &mut self,
        at: [f32; 2],
        pressure: Option<f32>,
    ) -> Result<(), &'static str> {
        self.start_stroke(at, pressure, None, None, false)
    }
    /// 粗さと高さは筆の色を変えず、白黒で同じ面に描き足す。
    pub fn begin_surface(
        &mut self,
        at: [f32; 2],
        pressure: Option<f32>,
        gray: Option<bool>,
        first: bool,
    ) -> Result<(), &'static str> {
        self.start_stroke(at, pressure, None, gray, first)
    }
    fn start_stroke(
        &mut self,
        at: [f32; 2],
        pressure: Option<f32>,
        grid: Option<f32>,
        gray: Option<bool>,
        first: bool,
    ) -> Result<(), &'static str> {
        let layer = self.selected()?;
        let selected = &self.project.layers[layer];
        if !self.project.shown_at(selected, self.project.workspace.time) {
            return Err(Layer::OUTSIDE_CEL);
        }
        let grid = if selected.dot_size(self.project.size()).is_some() {
            Some(1.)
        } else {
            grid
        };
        let mut ancestor = self.project.layers[layer].parent;
        while let Some(id) = ancestor {
            let folder = self.project.layer(id)?;
            if folder.fixed || !folder.visible {
                return Err(LOCKED);
            }
            ancestor = folder.parent;
        }
        if !self.project.layers[layer].visible {
            return Err("非表示のレイヤーです。表示してから描いてください。");
        }
        let from_vector = matches!(&selected.content, Content::Vector(v) if v.is_empty())
            && !self.project.workspace.brush.erase
            && self.project.reusable_drawing(layer);
        if selected.fixed || (selected.content != Content::Raster && !from_vector) {
            return Err(LOCKED);
        }
        let mut brush = self.project.workspace.brush.clone();
        if let Some(white) = gray {
            brush.color = [if white { 255 } else { 0 }; 3];
        }
        if grid.is_some() || brush.erase {
            brush.media = Media::default();
        }
        let weight = brush.media.weight(pressure, 0., 0.);
        if !brush.diameter.is_finite() || brush.diameter <= 0. || !at.iter().all(|v| v.is_finite())
        {
            return Err("筆の太さか描画位置を確認してください。");
        }
        if from_vector {
            self.project.layers[layer].content = Content::Raster;
        }
        let selected = &self.project.layers[layer];
        let surface_start = first
            && matches!(self.undo.last(), Some(Change::Batch(old))
            if old.layer(selected.uid()).is_err() && selected.tiles.is_empty());
        self.active = Some(Stroke {
            surface_start,
            scalar: gray.is_some(),
            from_vector,
            grid,
            layer,
            brush,
            last: at,
            pressure: weight,
            path: vec![],
            raw: None,
            distance: 0.,
            next: 0.,
            seed: 0,
            before: Tiles::new(),
            coverage: BTreeMap::new(),
        });
        self.line_pressure(at, pressure)
    }
    pub fn line(&mut self, to: [f32; 2]) -> Result<(), &'static str> {
        self.line_pressure(to, None)
    }
    pub fn line_pressure(
        &mut self,
        to: [f32; 2],
        pressure: Option<f32>,
    ) -> Result<(), &'static str> {
        self.pen_sample(to, pressure, 0., 0.)
    }
    /// Tilt is normalized from upright to horizontal. Speed is in pixels per millisecond.
    pub fn pen_sample(
        &mut self,
        to: [f32; 2],
        pressure: Option<f32>,
        tilt: f32,
        speed: f32,
    ) -> Result<(), &'static str> {
        let s = self
            .active
            .as_mut()
            .ok_or("線が途切れました。もう一度描き始めてください。")?;
        if !to.iter().all(|v| v.is_finite()) {
            return Err("ペンの位置を読み取れません。もう一度描いてください。");
        }
        let m = &s.brush.media;
        let weight = m.weight(pressure, tilt, speed);
        if m.start > 0. || m.end > 0. || m.smooth > 0. || m.speed > 0. {
            let Some((last, w)) = s.raw.replace((to, weight)) else {
                s.path.push((to, weight));
                return Ok(());
            };
            if last == to {
                return Ok(());
            }
            let lerp = |a: [f32; 2], b: [f32; 2], t: f32| {
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            };
            let strength = m.smooth * 0.5;
            let end = lerp(to, last, strength);
            let start = s.last;
            // 最初の移動で初めて速さが分かる。確定時の描き直しにも同じ値を使う。
            let w = if s.distance == 0. && m.speed > 0. {
                s.path[0].1 = weight;
                weight
            } else {
                w
            };
            if s.distance == 0. {
                s.pressure = if m.start > 0. { 0. } else { w };
            }
            let steps = if strength > 0. || m.start > 0. || m.end > 0. {
                ((to[0] - last[0]).hypot(to[1] - last[1]) / 6.)
                    .ceil()
                    .clamp(if m.end > 0. { 2. } else { 1. }, 32.) as usize
            } else {
                1
            };

            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let pt = if strength == 0. {
                    lerp(start, end, t)
                } else {
                    lerp(lerp(start, last, t), lerp(last, end, t), t)
                };
                let power = w + (weight - w) * t;
                if self.active.as_ref().unwrap().brush.media.end > 0. {
                    self.active.as_mut().unwrap().path.push((pt, power));
                }
                self.segment(pt, power, f32::INFINITY);
            }
        } else {
            self.segment(to, weight, f32::INFINITY);
        }
        Ok(())
    }
    fn segment(&mut self, to: [f32; 2], weight: f32, total: f32) {
        let s = self.active.as_mut().unwrap();
        let m = &s.brush.media;
        let [a, b] = s.last;
        let dx = to[0] - a;
        let dy = to[1] - b;
        let len = dx.hypot(dy);
        let from = s.distance;
        s.distance += len;
        let taper = |d: f32| {
            (d / m.start.max(0.001)).min(1.) * ((total - d) / m.end.max(0.001)).clamp(0., 1.)
        };
        let width = if m.start > 0. || total.is_finite() {
            weight * taper(s.distance)
        } else {
            weight
        };
        if m.stamped() {
            let prev = s.pressure;
            let diameter = s.brush.diameter;
            let step = (diameter * m.spacing.max(0.08)).max(0.5);
            let scatter = diameter * m.scatter;
            // 入りの先端は太さがゼロ。最初の有効な点を間隔の起点にする。
            let mut next = if s.seed == 0 && prev == 0. && width > 0. {
                from + len * 0.5
            } else {
                s.next
            };
            if s.seed == 0 && prev == 0. && width == 0. {
                s.last = to;
                s.next = s.distance;
                return;
            }
            while next <= from + len && next - from < 100000. {
                let t = ((next - from) / len.max(0.0001)).clamp(0., 1.);
                let s = self.active.as_mut().unwrap();
                let jitter = |k| scatter * (noise(s.seed, k) - 0.5);
                let pos = [a + t * dx + jitter(1), b + t * dy + jitter(2)];
                s.seed = s.seed.wrapping_add(1);
                s.last = pos;
                s.pressure = prev + (width - prev) * t;
                let size = s.pressure;
                self.raster(pos, size);
                let old = next;
                next += step;
                if next == old {
                    break;
                }
            }
            let s = self.active.as_mut().unwrap();
            s.next = next;
            s.last = to;
            s.pressure = width;
        } else {
            self.raster(to, width);
        }
    }
    fn raster(&mut self, to: [f32; 2], weight: f32) {
        let s = self.active.as_mut().unwrap();
        let m = &s.brush.media;
        let snap = |v: f32| s.grid.map_or(v, |g| ((v / g).floor() + 0.5) * g);
        let p = &mut self.project;
        let (w, h) = p.layers[s.layer].dot_size(p.size()).unwrap_or(p.size());
        let whole = p.size();
        let local = |[x, y]: [f32; 2]| {
            [
                x * (w as f32 / whole.0 as f32),
                y * (h as f32 / whole.1 as f32),
            ]
            .map(snap)
        };
        let [a, b] = local(s.last);
        s.last = to;
        let [x, y] = local(to);
        let dx = x - a;
        let dy = y - b;
        let prev = s.pressure;
        s.pressure = weight;
        let r = s
            .grid
            .unwrap_or(s.brush.diameter * 0.5 * prev.max(s.pressure) * (1. + m.bleed) + 0.5);
        let protect = p.layers[s.layer].protect_alpha;
        let (canvas_w, canvas_h) = p.size();
        let tiles = &mut p.layers[s.layer].tiles;
        let skip_inner = if s.grid.is_none()
            && !m.stamped()
            && prev == weight
            && m.rim == 0.
            && (dx != 0. || dy != 0.)
            && !s.coverage.is_empty()
        {
            (r - 1. - s.brush.diameter * weight * (m.softness + m.bleed))
                .max(0.)
                .powi(2)
        } else {
            0.
        };
        // この線分で触れる範囲を、タイルの行ごとに求める。
        let rows: Vec<_> = ((b.min(y) - r) as u32..((b.max(y) + r).ceil() as u32).min(h))
            .map(|j| {
                // この走査行から筆半径以内の線分だけを調べる。
                let (left, right) = if dy.abs() < f32::EPSILON {
                    (a.min(x), a.max(x))
                } else {
                    let near = |v: f32| a + dx * ((j as f32 + 0.5 - b + v) / dy).clamp(0., 1.);
                    let (lo, hi) = (near(-r), near(r));
                    (lo.min(hi), lo.max(hi))
                };
                (j, (left - r) as u32..((right + r).ceil() as u32).min(w))
            })
            .collect();
        let mut work = Vec::new();
        for band in rows.chunk_by(|a, b| a.0 / SIDE == b.0 / SIDE) {
            let left = band.iter().map(|r| r.1.start).min().unwrap() / SIDE;
            let right = band.iter().map(|r| r.1.end).max().unwrap().div_ceil(SIDE);
            for tx in left..right {
                let k = u64::from(band[0].0 / SIDE) << 32 | u64::from(tx);
                work.push((k, tx * SIDE, band, s.coverage.remove(&k)));
            }
        }
        // 一筆の中で、これより濃く重なる所はない。
        let full = if m.rim > 0. { 255 } else { s.brush.opacity };
        let selection = &self.selection;
        let (project_w, project_h) = whole;
        let area = &*tiles;
        let stroke = &*s;
        // 線分からの距離で塗り、一筆の中では被覆率の最大値だけを使う。
        // 混色も描く前の絵だけを読むので、タイルごとに分けて計算できる。
        let done = priority::spread(work, 6, |(k, side, band, mut covered)| {
            let s = stroke;
            let old = area.get(&k);
            let original = s.before.get(&k).or(old);
            let mut painted: Option<Vec<Pixel>> = None;
            for (j, columns) in band {
                let j = *j;
                for i in columns.start.max(side)..columns.end.min(side + SIDE) {
                    let n = ((j % SIDE) * SIDE + i - side) as usize;
                    if covered.as_ref().is_some_and(|c: &Vec<u8>| c[n] >= full) {
                        continue;
                    }
                    let u = i as f32 + 0.5 - a;
                    let v = j as f32 + 0.5 - b;
                    if u * u + v * v < skip_inner {
                        continue;
                    }
                    let t = ((u * dx + v * dy) / (dx * dx + dy * dy).max(f32::MIN_POSITIVE))
                        .clamp(0., 1.);
                    let radius = 0.5 + s.brush.diameter * 0.5 * (prev + (s.pressure - prev) * t);
                    let alpha = if let Some(g) = s.grid {
                        let cu = snap(i as f32) - a;
                        let cv = snap(j as f32) - b;
                        let step = if dx.abs() >= dy.abs() && dx != 0. {
                            cu / dx
                        } else if dy != 0. {
                            cv / dy
                        } else {
                            0.
                        };
                        if !(0.0..=1.).contains(&step)
                            || (dx * step / g).round() * g != cu
                            || (dy * step / g).round() * g != cv
                        {
                            continue;
                        }
                        s.brush.opacity
                    } else {
                        let x = u - t * dx;
                        let y = v - t * dy;
                        let power = prev + (weight - prev) * t;
                        if power <= 0. {
                            continue;
                        }
                        let dist = if m.square || m.tip.len() == 1024 {
                            x.abs().max(y.abs())
                        } else {
                            (x * x + y * y).sqrt()
                        };
                        let mut edge = radius;
                        if m.bleed > 0. {
                            edge += m.bleed * (radius - 0.5) * noise(i / 3, j / 3);
                        }
                        let mut mask =
                            ((edge - dist) / (1. + m.softness * (radius - 0.5))).clamp(0., 1.);
                        if m.grain > 0. {
                            mask *= 1. - m.grain * noise(i, j);
                        }
                        if m.tip.len() == 1024 {
                            let index = |v: f32| ((v / radius + 1.) * 16.).clamp(0., 31.) as usize;
                            mask *= m.tip[index(y) * 32 + index(x)] as f32 / 255.;
                        }
                        (mask * s.brush.opacity as f32 * if m.density { power.min(1.) } else { 1. })
                            .round() as u8
                    };
                    let alpha = selection.as_ref().map_or(alpha, |area| {
                        let center = |n: u32, pixels: u32, canvas: u32| {
                            ((u64::from(n) * 2 + 1) * u64::from(canvas) / (2 * u64::from(pixels)))
                                as u32
                        };
                        let mask = area.at(center(i, w, canvas_w), center(j, h, canvas_h));
                        (u16::from(alpha) * u16::from(mask) / 255) as u8
                    });
                    if alpha == 0 {
                        continue;
                    }
                    let cover = covered.get_or_insert_with(|| vec![0; 4096]);

                    let depth = if m.rim > 0. {
                        let d = ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt();
                        (255. * (1. - d / (radius * (1. + m.bleed))).clamp(0., 1.))
                            .round()
                            .max(1.) as u8
                    } else {
                        alpha
                    };
                    if depth <= cover[n] {
                        continue;
                    }
                    cover[n] = depth;
                    let original = original.map_or([0; 4], |t| t[n]);
                    let alpha = if m.rim > 0. {
                        let inside = (radius
                            - ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt())
                            / radius;
                        (alpha as f32 * (1. - m.rim * (inside * 4.).clamp(0., 1.)))
                            .round()
                            .max(1.) as u8
                    } else {
                        alpha
                    };
                    let mut pixel = paint(original, &s.brush, alpha);
                    if m.mix > 0. || m.blur > 0. {
                        let mut sum = [0u32; 4];
                        let span = (radius * 0.35).max(1.) as u32;
                        for (x, y) in [
                            (i.saturating_sub(span), j),
                            (i.saturating_add(span).min(project_w - 1), j),
                            (i, j.saturating_sub(span)),
                            (i, j.saturating_add(span).min(project_h - 1)),
                            (i, j),
                        ] {
                            let (key, index) = offset(x, y);
                            if let Some(tile) = s.before.get(&key).or_else(|| area.get(&key)) {
                                let c = tile[index];
                                for n in 0..3 {
                                    sum[n] += u32::from(c[n]) * u32::from(c[3]);
                                }
                                sum[3] += u32::from(c[3]);
                            }
                        }
                        let amount = alpha as f32 / 255.;
                        let retained = original[3] as f32 * (1. - amount);
                        let incoming = sum[3] as f32 * amount / 5.;
                        let blurred_alpha = retained + incoming;
                        for n in 0..3 {
                            let avg = if sum[3] > 0 {
                                sum[n] as f32 / sum[3] as f32
                            } else {
                                0.
                            };
                            let ink = pixel[n] as f32;
                            let mixed =
                                ink + (avg - ink) * m.mix * amount * (sum[3] as f32 / 255.).min(1.);
                            let blurred = (original[n] as f32 * retained + avg * incoming)
                                / blurred_alpha.max(f32::EPSILON);
                            pixel[n] = (mixed + (blurred - mixed) * m.blur).round() as u8;
                        }
                        pixel[3] = (pixel[3] as f32 + (blurred_alpha - pixel[3] as f32) * m.blur)
                            .round() as u8;
                        if pixel[3] == 0 {
                            pixel = [0; 4];
                        }
                    }
                    if protect {
                        if original[3] == 0 || s.brush.erase {
                            continue;
                        }
                        pixel[3] = original[3];
                    }
                    let now = match &painted {
                        Some(t) => t[n],
                        None => old.map_or([0; 4], |t| t[n]),
                    };
                    if now == pixel {
                        continue;
                    }
                    painted.get_or_insert_with(|| {
                        old.map_or_else(|| vec![[0; 4]; 4096], |t| t.to_vec())
                    })[n] = pixel;
                }
            }
            (k, covered, painted)
        });
        for (k, covered, painted) in done {
            if let Some(c) = covered {
                s.coverage.insert(k, c);
            }
            if let Some(t) = painted {
                let old = tiles.insert(k, Arc::new(t));
                s.before
                    .entry(k)
                    .or_insert_with(|| old.unwrap_or_else(|| Arc::new(vec![[0; 4]; 4096])));
            }
        }
    }
    pub fn finish(&mut self, cancel: bool) -> usize {
        if !cancel
            && let Some(s) = self.active.as_mut()
            && let Some((end, w)) = s.raw
        {
            if s.distance == 0. {
                s.pressure = w;
                self.raster(end, w);
            } else if s.brush.media.end > 0. {
                let mut path = std::mem::take(&mut s.path);
                let layer = &mut self.project.layers[s.layer];
                for (k, t) in std::mem::take(&mut s.before) {
                    layer.tiles.insert(k, t);
                }
                let total = s.distance + (end[0] - s.last[0]).hypot(end[1] - s.last[1]);
                if end != s.last {
                    path.push((end, w));
                }
                s.coverage.clear();
                s.distance = 0.;
                s.next = 0.;
                s.seed = 0;
                s.last = path[0].0;
                s.pressure = if s.brush.media.start > 0. {
                    0.
                } else {
                    path[0].1
                };
                for (pt, power) in path.into_iter().skip(1) {
                    self.segment(pt, power, total);
                }
            } else if s.last != end {
                self.segment(end, w, f32::INFINITY);
            }
        }
        let Some(s) = self.active.take() else {
            return 0;
        };
        let count = s.before.len();
        if s.from_vector {
            let layer = &mut self.project.layers[s.layer];
            let tiles = std::mem::take(&mut layer.tiles);
            layer.content = Content::Vector(vec![]);
            if cancel || !tiles.values().any(|t| t.iter().any(|p| p[3] != 0)) {
                return 0;
            }
            let id = self.project.next_id(Kind::Layer);
            let raster = Layer::screen(
                id.1,
                self.project.layers[s.layer].stage,
                String::new(),
                Content::Raster,
            );
            let mut ops = self.project.drawing_ops(raster, s.layer + 1);
            ops.push(Op::PatchTiles(id, tiles));
            if self.manual(ops).is_err() {
                return 0;
            }
            let colors = &mut self.project.workspace.colors;
            colors.retain(|c| *c != s.brush.color);
            colors.insert(0, s.brush.color);
            colors.truncate(6);
            return count;
        }
        if s.surface_start && (cancel || count == 0) {
            if let Some(mut change) = self.undo.pop() {
                self.swap(&mut change);
            }
            return 0;
        }
        if count > 0 {
            let id = self.project.layers[s.layer].uid();
            let mut change = Change::Paint(id, s.before, self.project.revision);
            // 仮描画を外し、確定時にほかの入口と同じ列として検査する。
            self.swap(&mut change);
            if !cancel {
                let Change::Paint(_, after, _) = change else {
                    unreachable!()
                };
                let before = after
                    .keys()
                    .map(|k| {
                        (
                            *k,
                            self.project.layers[s.layer]
                                .tiles
                                .get(k)
                                .cloned()
                                .unwrap_or_else(|| Arc::new(vec![[0; 4]; 4096])),
                        )
                    })
                    .collect();
                if let Some(group) = self.project.layers[s.layer].values.get("drawing_group")
                    && matches!(group,Value::Text(s) if !s.is_empty())
                {
                    let ops = self
                        .project
                        .layers
                        .iter()
                        .filter(|l| {
                            l.content == Content::Raster
                                && l.values.get("drawing_group") == Some(group)
                        })
                        .map(|l| Op::PatchTiles(l.uid(), after.clone()))
                        .collect();
                    return if self.manual(ops).is_ok() { count } else { 0 };
                }
                let batch = self
                    .project
                    .batch(Origin::Screen, vec![Op::PatchTiles(id, after)]);
                let Ok(next) = self.project.trial(&batch, &Grant::manual(), false) else {
                    return 0;
                };
                if next.same_art(&self.project) {
                    return 0;
                }
                let change = Change::Paint(id, before, self.project.revision);
                self.project = next;
                if !s.brush.erase && !s.scalar {
                    let colors = &mut self.project.workspace.colors;
                    colors.retain(|c| *c != s.brush.color);
                    colors.insert(0, s.brush.color);
                    colors.truncate(6);
                }
                // 最初の筆跡は描く先のレイヤーと一緒に戻す。
                if !s.surface_start {
                    self.undo.push(change);
                }
                self.redo.clear()
            }
        }
        count
    }
}
fn paint(mut dst: Pixel, b: &Brush, alpha: u8) -> Pixel {
    let a = u32::from(alpha);
    let back = u32::from(dst[3]) * (255 - a);
    if b.erase {
        dst[3] = ((back + 127) / 255) as u8;
        if dst[3] == 0 {
            return [0; 4];
        }
        return dst;
    }
    let sum = a * 255 + back;
    for (v, c) in dst.iter_mut().zip(b.color) {
        *v = ((u32::from(c) * a * 255 + u32::from(*v) * back + sum / 2) / sum) as u8
    }
    dst[3] = ((sum + 127) / 255) as u8;
    dst
}
fn force(p: Option<f32>) -> f32 {
    p.filter(|v| v.is_finite()).unwrap_or(1.).clamp(0., 1.)
}

#[cfg(test)]
mod brush_tests {
    use super::*;
    #[test]
    fn short_stamped_taper_leaves_ink() {
        let mut e = Editor::new(Project::new("短い払い".into(), 64, 64).unwrap());
        let b = &mut e.workspace().brush;
        b.diameter = 24.;
        b.media.start = 4.;
        b.media.end = 4.;
        b.media.spacing = 1.;
        b.media.tip = vec![255; 1024];
        e.begin([20.5, 32.5]).unwrap();
        e.line([24.5, 32.5]).unwrap();
        e.finish(false);
        assert!(e.project().layers()[0].pixel(21, 32)[3] > 0);
        e.undo();
        assert_eq!(e.project().layers()[0].pixel(21, 32)[3], 0);
    }
    #[test]
    fn blur_spreads_color_without_a_black_fringe() {
        let mut e = Editor::new(Project::new("ぼかし".into(), 64, 64).unwrap());
        let b = &mut e.workspace().brush;
        b.color = [255, 110, 40];
        b.diameter = 1.;
        e.begin([30.5, 32.5]).unwrap();
        e.finish(false);
        let b = &mut e.workspace().brush;
        b.diameter = 12.;
        b.opacity = 128;
        b.media.blur = 1.;
        e.begin([32.5, 32.5]).unwrap();
        e.finish(false);
        assert_eq!(e.project().layers()[0].pixel(32, 32), [255, 110, 40, 26]);
    }
    #[test]
    fn short_taper_keeps_ink_and_fast_start_stays_thin() {
        let mut e = Editor::new(Project::new("入り抜き".into(), 128, 64).unwrap());
        let m = &mut e.workspace().brush.media;
        m.start = 2.;
        m.end = 2.;
        e.begin([10.5, 10.5]).unwrap();
        e.line([14.5, 10.5]).unwrap();
        e.finish(false);
        assert_eq!(e.project().layers()[0].pixel(12, 10)[3], 255);
        let m = &mut e.workspace().brush.media;
        m.start = 0.;
        m.speed = 1.;
        e.begin([20.5, 32.5]).unwrap();
        e.pen_sample([100.5, 32.5], None, 0., 2.).unwrap();
        e.finish(false);
        let layer = &e.project().layers()[0];
        assert_eq!(layer.pixel(20, 32)[3], 255);
        assert_eq!(layer.pixel(20, 36)[3], 0);
    }
    #[test]
    fn dynamics_save_and_disable() {
        let mut b = Brush {
            media: Media {
                density: true,
                curve: 1.,
                tilt: 0.5,
                speed: 0.5,
                tip: vec![123; 1024],
                ..Default::default()
            },
            ..Default::default()
        };
        let saved = serde_json::to_vec(&b).unwrap();
        assert_eq!(serde_json::from_slice::<Brush>(&saved).unwrap(), b);
        let m = &mut b.media;
        assert_eq!(m.weight(Some(0.5), 0., 0.), 0.25);
        assert!(m.weight(Some(0.5), 1., 0.) > 0.25);
        assert!(m.weight(Some(0.5), 0., 1.) < 0.25);
        m.ignore_pressure = true;
        assert_eq!(m.weight(Some(0.1), 0., 0.), 1.);
    }
    #[test]
    fn pressure_density_and_taper() {
        let mut e = Editor::new(Project::new("筆".into(), 256, 64).unwrap());
        e.workspace().brush.media.density = true;
        e.begin_pressure([12.5, 32.5], Some(0.25)).unwrap();
        e.line_pressure([124.5, 32.5], Some(1.)).unwrap();
        e.finish(false);
        let layer = &e.project().layers()[0];
        assert_eq!(layer.pixel(12, 32)[3], 64);
        assert_eq!(layer.pixel(124, 32)[3], 255);
        e.workspace().brush.media = Media {
            start: 12.,
            end: 15.,
            smooth: 0.7,
            ..Default::default()
        };
        e.begin([12.5, 12.5]).unwrap();
        e.line([240.5, 12.5]).unwrap();
        e.finish(false);
        let l = &e.project().layers()[0];
        assert_eq!(l.pixel(12, 15)[3], 0);
        assert_eq!(l.pixel(240, 15)[3], 0);
        assert!((35..190).all(|x| l.pixel(x, 15)[3] == 255));
    }
    #[test]
    fn large_brush_latency() {
        let mut e = Editor::new(Project::new("大きな筆".into(), 4096, 4096).unwrap());
        e.workspace().brush.diameter = 500.;
        e.workspace().brush.opacity = 128;
        e.begin([512.5, 2048.5]).unwrap();
        let mut times = vec![];
        for i in 1..=48 {
            let start = std::time::Instant::now();
            e.line([512.5 + 48. * i as f32, 2048.5]).unwrap();
            times.push(start.elapsed());
        }
        e.finish(false);
        times.sort();
        eprintln!(
            "4096×4096 直径500px 入力から画素更新まで 中央値 {:?} 95% {:?}",
            times[24], times[45]
        );
        let layer = &e.project().layers()[0];
        for x in 512..2816 {
            assert_eq!(layer.pixel(x, 2048)[3], 128);
            assert_eq!(layer.pixel(x, 2298)[3], 64);
        }
    }
}
