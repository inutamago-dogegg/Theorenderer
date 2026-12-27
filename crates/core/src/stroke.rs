use super::*;
impl Editor {
    pub fn begin_grid(&mut self, at: [f32; 2]) -> Result<(), &'static str> {
        self.start_stroke(
            at,
            None,
            Some(self.project.workspace.brush.diameter.round().max(1.)),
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
        self.start_stroke(at, pressure, None)
    }
    fn start_stroke(
        &mut self,
        at: [f32; 2],
        pressure: Option<f32>,
        grid: Option<f32>,
    ) -> Result<(), &'static str> {
        let layer = self.selected()?;
        let selected = &self.project.layers[layer];
        if !selected.shown_at(self.project.workspace.time) {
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
        if self.project.layers[layer].fixed || self.project.layers[layer].content != Content::Raster
        {
            return Err(LOCKED);
        }
        let brush = self.project.workspace.brush.clone();
        if !brush.diameter.is_finite() || brush.diameter <= 0. || !at.iter().all(|v| v.is_finite())
        {
            return Err("ブラシの太さか描画位置を確認してください。");
        }
        self.active = Some(Stroke {
            grid,
            layer,
            brush,
            last: at,
            pressure: force(pressure),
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
        let s = self
            .active
            .as_mut()
            .ok_or("線が途切れました。もう一度描き始めてください。")?;
        if !to.iter().all(|v| v.is_finite()) {
            return Err("ペンの位置を読み取れません。もう一度描いてください。");
        }
        let snap = |v: f32| s.grid.map_or(v, |g| ((v / g).floor() + 0.5) * g);
        let p = &mut self.project;
        let (w, h) = p.layers[s.layer].dot_size(p.size()).unwrap_or(p.size());
        let local = |[x, y]: [f32; 2]| {
            [
                x * (w as f32 / p.width as f32),
                y * (h as f32 / p.height as f32),
            ]
            .map(snap)
        };
        let [a, b] = local(s.last);
        s.last = to;
        let [x, y] = local(to);
        let dx = x - a;
        let dy = y - b;
        let prev = s.pressure;
        s.pressure = force(pressure);
        let r = s
            .grid
            .unwrap_or(s.brush.diameter * 0.5 * prev.max(s.pressure) + 0.5);
        let protect = p.layers[s.layer].protect_alpha;
        let tiles = &mut p.layers[s.layer].tiles;
        // 線分からの距離で塗り、一筆の中では被覆率の最大値だけを使う。
        for j in (b.min(y) - r) as u32..((b.max(y) + r).ceil() as u32).min(h) {
            // この走査行から筆半径以内の線分だけを調べる。
            let (left, right) = if dy.abs() < f32::EPSILON {
                (a.min(x), a.max(x))
            } else {
                let near = |v: f32| a + dx * ((j as f32 + 0.5 - b + v) / dy).clamp(0., 1.);
                let (lo, hi) = (near(-r), near(r));
                (lo.min(hi), lo.max(hi))
            };
            for i in (left - r) as u32..((right + r).ceil() as u32).min(w) {
                let u = i as f32 + 0.5 - a;
                let v = j as f32 + 0.5 - b;
                let t =
                    ((u * dx + v * dy) / (dx * dx + dy * dy).max(f32::MIN_POSITIVE)).clamp(0., 1.);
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
                    ((radius - ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt()).clamp(0., 1.)
                        * s.brush.opacity as f32)
                        .round() as u8
                };
                if alpha == 0 {
                    continue;
                }
                let (k, n) = offset(i, j);
                let cover = s.coverage.entry(k).or_insert_with(|| vec![0; 4096]);
                if alpha <= cover[n] {
                    continue;
                }
                cover[n] = alpha;
                let original = s
                    .before
                    .get(&k)
                    .or_else(|| tiles.get(&k))
                    .map_or([0; 4], |t| t[n]);
                let mut pixel = paint(original, &s.brush, alpha);
                if protect {
                    if original[3] == 0 || s.brush.erase {
                        continue;
                    }
                    pixel[3] = original[3];
                }
                if tiles.get(&k).map_or([0; 4], |t| t[n]) == pixel {
                    continue;
                }
                let tile = tiles
                    .entry(k)
                    .or_insert_with(|| Arc::new(vec![[0; 4]; 4096]));
                s.before.entry(k).or_insert_with(|| tile.clone());
                Arc::make_mut(tile)[n] = pixel;
            }
        }
        Ok(())
    }
    pub fn finish(&mut self, cancel: bool) -> usize {
        let Some(s) = self.active.take() else {
            return 0;
        };
        let count = s.before.len();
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
                if !s.brush.erase {
                    let colors = &mut self.project.workspace.colors;
                    colors.retain(|c| *c != s.brush.color);
                    colors.insert(0, s.brush.color);
                    colors.truncate(6);
                }
                self.undo.push(change);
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
