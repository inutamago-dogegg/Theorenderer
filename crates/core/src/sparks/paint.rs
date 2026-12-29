use super::*;

struct Stamp {
    pixels: Vec<Pixel>,
    stride: usize,
    bounds: [usize; 4],
}
impl Stamp {
    fn new(p: &Project, l: &Layer, f: &Frame) -> Checked<Self> {
        let (w, h) = p.size();
        if enabled(l) || u64::from(w) * u64::from(h) > 16_777_216 {
            return Err(INVALID);
        }
        let pixels = match &l.content {
            Content::Raster => l
                .rgba(w, h)
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| [c[0], c[1], c[2], c[3]])
                .collect(),
            Content::Vector(lines) => drawing::raster(
                &drawing::at_frame(lines, drawing::frame_number(p, f.time.seconds())),
                w,
                h,
            ),
            Content::Shape => {
                let circle = matches!(placement::value(f,l.uid(),"shape"),Some(Value::Text(s)) if s=="circle");
                let width = placement::number(f, l.uid(), "width").clamp(1., 512.) as usize;
                let height = placement::number(f, l.uid(), "height").clamp(1., 512.) as usize;
                let mut pixels = vec![[255; 4]; width * height];
                if circle {
                    for (i, c) in pixels.iter_mut().enumerate() {
                        let x = ((i % width) as f64 + 0.5) * 2. / width as f64 - 1.;
                        let y = ((i / width) as f64 + 0.5) * 2. / height as f64 - 1.;
                        if x * x + y * y > 1. {
                            c[3] = 0;
                        }
                    }
                }
                return Ok(Self {
                    pixels,
                    stride: width,
                    bounds: [0, 0, width, height],
                });
            }
            _ => return Err("粒には絵か形を選んでください。"),
        };
        let stride = w as usize;
        let (mut left, mut top, mut right, mut bottom) = (stride, h as usize, 0, 0);
        for (i, c) in pixels.iter().enumerate() {
            if c[3] > 0 {
                left = left.min(i % stride);
                top = top.min(i / stride);
                right = right.max(i % stride + 1);
                bottom = bottom.max(i / stride + 1);
            }
        }
        if right == 0 {
            return Err("粒に使う絵に何か描いてください。");
        }
        Ok(Self {
            pixels,
            stride,
            bounds: [left, top, right - left, bottom - top],
        })
    }
    fn sample(&self, x: f64, y: f64, size: f64) -> Pixel {
        let [left, top, w, h] = self.bounds;
        let scale = w.max(h) as f64 / size;
        let u = (x * scale + w as f64 / 2.).floor();
        let v = (y * scale + h as f64 / 2.).floor();
        if u < 0. || v < 0. || u >= w as f64 || v >= h as f64 {
            return [0; 4];
        }
        self.pixels[(top + v as usize) * self.stride + left + u as usize]
    }
}

fn over(dst: &mut Pixel, c: Pixel) {
    let a = u32::from(c[3]) * 255;
    let b = u32::from(dst[3]) * (255 - u32::from(c[3]));
    if a == 0 {
        return;
    }
    for i in 0..3 {
        dst[i] = ((u32::from(c[i]) * a + u32::from(dst[i]) * b + (a + b) / 2) / (a + b)) as u8;
    }
    dst[3] = ((a + b + 127) / 255) as u8;
}

struct BatchPaint<'a> {
    size: (u32, u32),
    tiles: Tiles,
    stamp: Option<Stamp>,
    line: bool,
    color: [f64; 4],
    budget: &'a mut usize,
    remaining_tiles: &'a mut usize,
}
impl BatchPaint<'_> {
    fn draw(&mut self, g: Grain) -> Checked<()> {
        let [x, y] = g.at;
        let r = g.size / 2.;
        let [dx, dy] = if self.line && self.stamp.is_none() {
            g.velocity.map(|v| (v / 30.).clamp(-64., 64.))
        } else {
            [0.; 2]
        };
        let length = dx * dx + dy * dy;
        let span = |x: f64, d: f64, n: u32| {
            ((x.min(x - d) - r - 0.5).floor() as u32).min(n)
                ..((x.max(x - d) + r + 0.5).ceil() as u32).min(n)
        };
        let xs = span(x, dx, self.size.0);
        let ys = span(y, dy, self.size.1);
        *self.budget = self
            .budget
            .checked_sub(xs.len() * ys.len())
            .ok_or("粒が大きすぎます。大きさか数を減らしてください。")?;
        for j in ys {
            for i in xs.clone() {
                let u = i as f64 + 0.5 - x;
                let v = j as f64 + 0.5 - y;
                let mut c = if let Some(stamp) = &self.stamp {
                    stamp.sample(u, v, g.size)
                } else {
                    let t = if length > 0. {
                        (-(u * dx + v * dy) / length).clamp(0., 1.)
                    } else {
                        0.
                    };
                    let a = u + t * dx;
                    let b = v + t * dy;
                    let coverage = (r + 0.5 - (a * a + b * b).sqrt()).clamp(0., 1.).min(g.size);
                    [255, 255, 255, (255. * coverage).round() as u8]
                };
                if c[3] == 0 {
                    continue;
                }
                for (ch, tint) in c.iter_mut().zip(self.color) {
                    *ch = (*ch as f64 * tint).round() as u8;
                }
                c[3] = (c[3] as f64 * g.alpha).round() as u8;
                if c[3] == 0 {
                    continue;
                }
                let (key, index) = offset(i, j);
                let tile = match self.tiles.entry(key) {
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        *self.remaining_tiles = self
                            .remaining_tiles
                            .checked_sub(1)
                            .ok_or("粒が広がりすぎています。範囲を小さくしてください。")?;
                        e.insert(Arc::new(vec![[0; 4]; (SIDE * SIDE) as usize]))
                    }
                };
                over(&mut Arc::make_mut(tile)[index], c);
            }
        }
        Ok(())
    }
}

/// 表示と書き出しで同じ一時レイヤーを使う。保存する作品には触れない。
pub fn at_time(
    p: &Project,
    stage: Id,
    f: &Frame,
    surface: impl FnMut(Id) -> Checked<Vec<Triangle>>,
) -> Checked<Option<Project>> {
    at_quality(p, stage, f, false, surface)
}

pub fn at_quality(
    p: &Project,
    stage: Id,
    f: &Frame,
    draft: bool,
    mut surface: impl FnMut(Id) -> Checked<Vec<Triangle>>,
) -> Checked<Option<Project>> {
    if !p.layers_in(stage).any(enabled) {
        return Ok(None);
    }
    let mut result = p.clone();
    let mut budget = 64_000_000usize;
    let mut remaining_tiles = 8192usize;
    for l in result
        .layers
        .iter_mut()
        .filter(|l| l.stage == stage && enabled(l))
    {
        let faces = match l.values.get("spark_surface").and_then(Value::id) {
            Some(id) => surface(id)?,
            None => vec![],
        };
        let src = Source::new(l, faces)?;
        let settings = Settings::read(l, f)?;
        let stamp = l
            .values
            .get("spark_stamp")
            .and_then(Value::id)
            .map(|id| Stamp::new(p, p.layer(id)?, f))
            .transpose()?;
        let color = match placement::value(f, l.uid(), "spark_color")
            .or_else(|| l.values.get("spark_color"))
        {
            Some(Value::Color(c)) => *c,
            _ => [1.; 4],
        };
        let mut paint = BatchPaint {
            size: p.size(),
            tiles: Tiles::new(),
            stamp,
            line: l.values.get("spark_line") == Some(&Value::Bool(true)),
            color,
            budget: &mut budget,
            remaining_tiles: &mut remaining_tiles,
        };
        settings.visit(
            f.time.seconds()
                - l.values
                    .get("spark_start")
                    .and_then(|v| v.number().ok())
                    .unwrap_or(0.),
            draft,
            p.seed ^ l.id.wrapping_mul(0xd1342543de82ef95),
            &src,
            |g| paint.draw(g),
        )?;
        l.tiles = paint.tiles;
    }
    Ok(Some(result))
}
