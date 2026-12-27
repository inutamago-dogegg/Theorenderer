use super::*;
use image::imageops;
type ResultOf<T> = Result<T, &'static str>;
const READ: &str = "コマを読み込めません。記録は残っています。原本と区間を確認してください。";
const WORK: &str =
    "作品の絵を作れません。資料は残っています。制作画面で舞台と素材を確認してください。";
const RANGE: &str = "この範囲では測れません。透明な所を避けて、広く囲み直してください。";
pub(super) struct Input {
    src: Arc<RgbaImage>,
    paths: Vec<PathBuf>,
    kind: String,
    fps: f64,
    span: [f64; 2],
    points: Vec<[f64; 2]>,
    free: bool,
    mode: usize,
    motion: bool,
    work: Option<Project>,
}
fn upload(ctx: &Context, p: &RgbaImage) -> TextureHandle {
    ctx.load_texture(
        "見え方",
        ColorImage::from_rgba_unmultiplied([p.width() as usize, p.height() as usize], p),
        TextureOptions::LINEAR,
    )
}
fn scale(p: &RgbaImage, max: u32) -> RgbaImage {
    let (w, h) = p.dimensions();
    let m = w.max(h);
    if m <= max {
        return p.clone();
    }
    imageops::resize(
        p,
        (w * max / m).max(1),
        (h * max / m).max(1),
        imageops::FilterType::Triangle,
    )
}
fn bytes(p: &RgbaImage) -> Vec<[f32; 4]> {
    p.pixels().map(|x| x.0.map(|v| v as f32 / 255.)).collect()
}
fn image_of(size: [f32; 2], pixels: &[[f32; 4]]) -> a::Image<'_> {
    a::Image {
        width: size[0] as usize,
        height: size[1] as usize,
        space: a::Space::Srgb,
        pixels: a::Pixels::StraightRgba(pixels),
    }
}
fn region(points: &[a::Point], free: bool) -> a::Region<'_> {
    match points {
        [] => a::Region::All,
        [u, v] if !free => a::Region::Rect {
            min: [u[0].min(v[0]), u[1].min(v[1])],
            max: [u[0].max(v[0]), u[1].max(v[1])],
        },
        _ => a::Region::Polygon(points),
    }
}
impl Input {
    pub(super) fn new(
        d: &Doc,
        i: &Item,
        f: &media::Picture,
        draft: &Draft,
        s: &Study,
        pair: bool,
    ) -> Self {
        let need_frames = s.mode == 4 || (s.mode == 5 && s.tab == 4);
        let mut ids = if need_frames {
            list(i, "frames")
        } else {
            vec![]
        };
        if need_frames && ids.is_empty() {
            ids.extend(i.link("asset"))
        }
        ids.retain(|id| {
            d.editor
                .project()
                .asset_file(*id)
                .is_ok_and(|f| !f.path().as_os_str().is_empty())
        });
        let paths = ids
            .into_iter()
            .map(|id| {
                d.editor
                    .project()
                    .asset_file(id)
                    .map(|a| a.path().to_owned())
            })
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_default();
        let [x, y] = match (draft.start, draft.end) {
            (Some(x), Some(y)) if x != y => [x.min(y), x.max(y)],
            _ => [0., f.duration],
        };
        let fps = i
            .values
            .get("fps")
            .and_then(|v| v.number().ok())
            .unwrap_or(24.);
        let span = if s.mode == 4 {
            [f.time, (f.time + f.interval).min(f.duration)]
        } else {
            [x, y]
        };
        Self {
            src: f.pixels.clone(),
            paths,
            kind: text(i, "type").into(),
            fps,
            span,
            points: if s.part { s.points.clone() } else { vec![] },
            free: s.free,
            mode: s.mode,
            motion: s.mode == 5 && s.tab == 4,
            work: pair.then(|| d.editor.project().clone()),
        }
    }
    fn points(&self, [w, h]: [f32; 2]) -> Vec<a::Point> {
        self.points
            .iter()
            .map(|p| [p[0] as f32 * w, p[1] as f32 * h])
            .collect()
    }
    fn still(&self, ctx: &Context, p: &RgbaImage, cancel: &dyn Fn() -> bool) -> ResultOf<Side> {
        let size = [p.width() as f32, p.height() as f32];
        let mut side = Side {
            size,
            ..Default::default()
        };
        if self.mode == 5 {
            let pts = self.points(size);
            side.data = Some(
                a::analyze(image_of(size, &bytes(p)), region(&pts, self.free), cancel)
                    .map_err(|_| RANGE)?,
            );
            return Ok(side);
        }
        let mut small = scale(p, 960);
        if self.mode == 2 {
            small = imageops::blur(&small, small.width().max(small.height()) as f32 / 48.);
        } else if self.mode == 7 {
            imageops::flip_horizontal_in_place(&mut small)
        } else {
            for px in small.pixels_mut() {
                let [r, g, b, _] = px.0.map(f32::from);
                let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let gain = [r, g, b]
                    .into_iter()
                    .map(|x| (x - y).abs())
                    .fold(127., f32::max);
                for x in &mut px.0[..3] {
                    *x = match self.mode {
                        3 => (128. + (*x as f32 - y) * 127. / gain) as u8,
                        6 => {
                            if y < 85. {
                                0
                            } else if y < 170. {
                                128
                            } else {
                                255
                            }
                        }
                        _ => y.round() as u8,
                    }
                }
            }
        }
        side.picture = Some(upload(ctx, &small));
        Ok(side)
    }
    fn sequence(
        &self,
        ctx: &Context,
        cancel: &dyn Fn() -> bool,
        mut read: impl FnMut(f64) -> ResultOf<(f64, RgbaImage)>,
    ) -> ResultOf<Side> {
        let [start, end] = self.span;
        let n = if self.mode == 4 {
            1
        } else {
            ((end - start) * self.fps).ceil().clamp(1., 47.) as usize
        };
        let mut images = vec![];
        let mut size = [0.; 2];
        let mut original = [0.; 2];
        let mut diff = None;
        for j in 0..=n {
            if cancel() {
                return Err(READ);
            }
            let (seconds, p) = read(start + (end - start) * j as f64 / n as f64)?;
            if images.last().is_some_and(|(t, _)| *t >= seconds) {
                continue;
            }
            original = [p.width() as f32, p.height() as f32];
            let mut small = scale(&p, 384);
            let wh = [small.width() as f32, small.height() as f32];
            if j > 0 && wh != size {
                return Err("コマの大きさが違います。同じ大きさの区間を選んでください。");
            }
            size = wh;
            if self.mode == 4 && j == 1 {
                let prev = scale(&self.src, 384);
                if small.dimensions() != prev.dimensions() {
                    return Err(READ);
                }
                for (px, b) in small.pixels_mut().zip(prev.pixels()) {
                    let v = (0..3).map(|k| px[k].abs_diff(b[k])).max().unwrap_or(0);
                    px.0 = [
                        v.saturating_mul(3),
                        v.saturating_mul(3),
                        v.saturating_mul(3),
                        255,
                    ];
                }
                diff = Some(upload(ctx, &small));
            }
            images.push((seconds, bytes(&small)));
        }
        if images.len() < 2 {
            return Err("別のコマが必要です。前のコマに戻るか、長い区間を選んでください。");
        }
        if self.mode == 4 {
            return Ok(Side {
                picture: diff,
                ..Default::default()
            });
        }
        if self.points.is_empty() {
            let mut changed_pixels = RgbaImage::new(size[0] as u32, size[1] as u32);
            let changes = images
                .windows(2)
                .map(|pair| {
                    let (t, before) = &pair[0];
                    let (u, after) = &pair[1];
                    let mut changed = 0;
                    for ((a, b), pixel) in before.iter().zip(after).zip(changed_pixels.pixels_mut())
                    {
                        if (0..3).any(|k| (a[k] * a[3] - b[k] * b[3]).abs() >= 8. / 255.)
                            || (a[3] - b[3]).abs() >= 8. / 255.
                        {
                            changed += 1;
                            pixel.0 = [255, 211, 83, 110];
                        }
                    }
                    ([*t, *u], 100. * changed as f64 / before.len() as f64)
                })
                .collect();
            return Ok(Side {
                size,
                changes,
                mask: Some(upload(ctx, &changed_pixels)),
                ..Default::default()
            });
        }
        let pts = self.points(size);
        let frames = images
            .iter()
            .map(|(seconds, p)| a::Frame {
                seconds: *seconds,
                image: image_of(size, p),
            })
            .collect::<Vec<_>>();
        let mut m = a::motion(&frames, region(&pts, self.free), cancel)
            .map_err(|_| "動きを追えません。背景を残して、動く所を囲んでください。")?;
        for s in &mut m.curve {
            s.px_per_second *= f64::from(original[0] / size[0]);
        }
        Ok(Side {
            size,
            motion: Some(m),
            error: Some("長辺384 px以内、最大48枚を等間隔に指定。間の変化は未測定です。"),
            ..Default::default()
        })
    }
    pub(super) fn run(
        self,
        ctx: &Context,
        cancel: &dyn Fn() -> bool,
        c: theo_media::Cancel,
    ) -> Answer {
        let left = if self.motion || self.mode == 4 {
            let path = self.paths.first().ok_or(READ)?;
            let mut video = if self.kind == "video" {
                Some(theo_media::Video::open(path, c.clone()).map_err(|_| READ)?)
            } else {
                None
            };
            let mut first = true;
            self.sequence(ctx, cancel, |t| {
                if self.kind == "sequence" {
                    let j = ((t * self.fps).round() as usize).min(self.paths.len() - 1);
                    return Ok((
                        j as f64 / self.fps,
                        theo_media::picture(&self.paths[j], &c)
                            .map_err(|_| READ)?
                            .pixels,
                    ));
                }
                let f = if let Some(v) = &mut video {
                    // 可変間隔の動画では平均の一コマ分だけ進めても同じ絵になる。
                    if self.mode == 4 && !first {
                        return v
                            .next_frame()
                            .map_err(|_| READ)?
                            .map(|f| (f.seconds, f.pixels))
                            .ok_or("最後のコマです。一つ前に戻ってください。");
                    }
                    first = false;
                    v.at(t.min(v.info.duration.next_down()))
                } else {
                    theo_media::frame_at(path, t, &c)
                }
                .map_err(|_| READ)?;
                Ok((f.seconds, f.pixels))
            })?
        } else {
            self.still(ctx, &self.src, cancel)?
        };
        let mut out = Output {
            left,
            right: None,
            problem: None,
        };
        if self.mode != 5 || cancel() {
            return Ok(out);
        }
        if let Some(p) = &self.work {
            let work = || -> ResultOf<Side> {
                if cancel() {
                    return Err(WORK);
                }
                let r = render::Renderer::new().map_err(|_| WORK)?;
                let (w, h) = p.size();
                let frame = |t: f64| {
                    if cancel() {
                        return Err(WORK);
                    }
                    RgbaImage::from_raw(
                        w,
                        h,
                        r.frame_at(p, p.selected_stage(), t.into())
                            .map_err(|_| WORK)?,
                    )
                    .ok_or(WORK)
                };
                let start = p.workspace.time;
                let pic = frame(start)?;
                let mut side = if self.motion {
                    self.sequence(ctx, cancel, |t| {
                        let time = start + t - self.span[0];
                        Ok((time, frame(time)?))
                    })?
                } else {
                    self.still(ctx, &pic, cancel)?
                };
                side.picture = Some(upload(ctx, &pic));
                Ok(side)
            };
            match work() {
                Ok(s) => out.right = Some(s),
                Err(e) => out.problem = Some(e),
            }
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_rectangle_and_cancel() {
        let p = RgbaImage::from_fn(100, 64, |x, _| {
            if x < 25 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let buf = bytes(&p);
        let im = image_of([100., 64.], &buf);
        let v = a::analyze(im, a::Region::All, &|| false).unwrap();
        assert!(v.palette.iter().any(|c| (c.fraction - 0.25).abs() < 0.001));
        let r = region(&[[25., 64.], [0., 0.]], false);
        assert_eq!(a::analyze(im, r, &|| false).unwrap().palette.len(), 1);
        assert_eq!(a::analyze(im, r, &|| true), Err(a::Reason::Cancelled));
    }
}
