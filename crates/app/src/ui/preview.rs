use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

// One in-flight load. Pick the next card from the current viewport, never a stale queue.
pub(super) struct Load {
    path: PathBuf,
    rx: Receiver<Option<ColorImage>>,
}
impl Load {
    pub(super) fn poll(slot: &mut Option<Self>, recent: &mut [Recent], ctx: &Context) {
        let Some(load) = slot else { return };
        match load.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(image) => {
                if let Some(card) = recent.iter_mut().find(|r| r.path == load.path) {
                    card.preview =
                        image.map(|im| ctx.load_texture("card", im, TextureOptions::LINEAR));
                    card.unavailable = card.preview.is_none();
                }
            }
            Err(_) => {}
        }
        *slot = None;
    }
    pub(super) fn show(
        slot: &mut Option<Self>,
        gpu: Option<&Gpu>,
        card: &mut Recent,
        ui: &Ui,
        r: Rect,
    ) {
        let near = ui.clip_rect().expand2(vec2(0., r.height() * 0.5));
        if !near.intersects(r) {
            card.preview = None;
            card.unavailable = false;
            return;
        }
        let size = (r.size() * ui.pixels_per_point()).ceil();
        let size = [size.x as usize, size.y as usize];
        if card
            .preview
            .as_ref()
            .is_some_and(|t| t.resolution() != size)
        {
            card.preview = None;
        }
        if let Some(t) = &card.preview {
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else if !card.unavailable && slot.is_none() {
            let path = card.path.clone();
            let ctx = ui.ctx().clone();
            let (tx, rx) = mpsc::channel();
            *slot = Some(Self {
                path: path.clone(),
                rx,
            });
            let handles = gpu.map(|g| (g.state.device.clone(), g.state.queue.clone()));
            std::thread::spawn(move || {
                theo_core::priority::background();
                let image = storage::resume(&path).ok().map(|p| {
                    let p = &p.project;
                    small(handles, p, size)
                });
                let _ = tx.send(image);
                ctx.request_repaint();
            });
        }
    }
}

type Device = (eframe::wgpu::Device, eframe::wgpu::Queue);
/// 今のキャンバスを小さく写す。
fn small(device: Option<Device>, p: &Project, size: [usize; 2]) -> ColorImage {
    // 置き直した絵、動き、効果は、描画と同じ道で写す。
    let plain = p.motion_keys().is_empty() && p.items(theo_core::Kind::EffectUse).next().is_none();
    if (!plain
        || p.layers_in(p.selected_stage()).any(|l| {
            !l.values.is_empty()
                || l.blend != theo_core::Blend::Normal
                || matches!(
                    l.content,
                    theo_core::Content::Scene3D
                        | theo_core::Content::Image
                        | theo_core::Content::Text
                        | theo_core::Content::Shape
                )
                || l.is_gradient()
                || l.stage_source().is_some()
        }))
        && let Some((device, queue)) = device
        && let Some(card) = scene_card(&render::Renderer::init(device, queue), p, size)
    {
        return card;
    }
    thumbnail(p, size)
}
/// 置いたキャンバスの中身を変えたかを見分ける。
fn contents(p: &Project, source: theo_core::Id) -> Vec<u8> {
    use std::io::Write;
    let mut out = vec![];
    let mut todo = vec![source];
    let mut done = vec![];
    while let Some(s) = todo.pop() {
        if done.contains(&s) {
            continue;
        }
        done.push(s);
        let _ = write!(out, "{:?}{:?}", p.stage_size(s), p.stage_duration(s));
        for l in p.layers_in(s) {
            let _ = write!(
                out,
                "{}{}{:?}{:?}{:?}{:?}",
                l.id, l.visible, l.blend, l.values, l.parent, l.mask
            );
            if let theo_core::Content::Vector(lines) = &l.content {
                out.extend(theo_core::drawing::stamp(lines));
            }
            for (key, tile) in l.tiles() {
                let _ = write!(out, "{key}{:p}", Arc::as_ptr(tile));
            }
            todo.extend(l.stage_source());
        }
        let here = |id| p.stage_of(id).is_ok_and(|at| at.is_none_or(|at| at == s));
        for i in p.every_item().filter(|i| here(i.id)) {
            let _ = write!(out, "{:?}{:?}", i.id, i.values);
        }
        for k in p.motion_keys().iter().filter(|k| here(k.target)) {
            let _ = write!(out, "{k:?}");
        }
    }
    out
}

// 平面の層だけでは、くり抜いた所から見える球や空が一覧で消える。
pub(super) fn scene_card(
    renderer: &render::Renderer,
    p: &Project,
    size: [usize; 2],
) -> Option<ColorImage> {
    let (w, h) = p.size();
    let rgba = renderer.frame(p, p.workspace.time).ok()?;
    let frame = image::RgbaImage::from_raw(w, h, rgba)?;
    Some(shrink(&frame, size))
}
/// 画面の隅の小さな題字も読めるよう、字のある所だけを一覧の絵の比で切り出す。
fn close_up(frame: &image::RgbaImage, [w, h]: [usize; 2]) -> Option<image::RgbaImage> {
    let mut found: Option<[u32; 4]> = None;
    for (x, y, _) in frame.enumerate_pixels().filter(|(.., p)| p[3] > 0) {
        let [l, t, r, b] = found.unwrap_or([x, y, x, y]);
        found = Some([l.min(x), t.min(y), r.max(x), b.max(y)]);
    }
    let [l, t, r, b] = found?;
    let (dx, dy) = (f64::from(r - l + 1), f64::from(b - t + 1));
    let ratio = w as f64 / h as f64;
    let width = dx.max(dy * ratio) * 1.15;
    let height = width / ratio;
    let left = f64::from(l) + (dx - width) / 2.;
    let top = f64::from(t) + (dy - height) / 2.;
    let mut out = image::RgbaImage::new(width.ceil() as u32, height.ceil() as u32);
    image::imageops::replace(&mut out, frame, -left.round() as i64, -top.round() as i64);
    Some(out)
}
fn shrink(frame: &image::RgbaImage, size: [usize; 2]) -> ColorImage {
    let small = image::imageops::resize(
        frame,
        size[0] as u32,
        size[1] as u32,
        image::imageops::FilterType::Triangle,
    );
    ColorImage::from_rgba_unmultiplied(size, small.as_raw())
}

// Integrate premultiplied sRGB over each card pixel. Empty tiles need no work.
// No project-sized GPU allocation, even for multilayer projects.
pub(super) fn thumbnail(p: &Project, size: [usize; 2]) -> ColorImage {
    reduce(
        p.size(),
        p.white,
        theo_core::drawing::frame_number(p, p.workspace.time),
        size,
        p.screen_layers(p.workspace.time).unwrap_or_default(),
    )
}
fn reduce<'a>(
    (w, h): (u32, u32),
    white: bool,
    frame: u64,
    [dw, dh]: [usize; 2],
    layers: impl IntoIterator<Item = (&'a theo_core::Layer, u8)>,
) -> ColorImage {
    use theo_core::SIDE;

    let background = if white { [255.; 4] } else { [0.; 4] };
    let mut sums = vec![background; dw * dh];
    let sx = dw as f32 / w as f32;
    let sy = dh as f32 / h as f32;
    let mut tiles = std::collections::BTreeMap::new();
    for (l, alpha) in layers {
        let opacity = alpha as f32 / 65025.;
        let expanded = match &l.content {
            _ if l.is_gradient() => {
                theo_core::gradient::Gradient::read(|k| l.values.get(k)).map(|g| {
                    (0..w * h)
                        .map(|i| {
                            g.pixel(
                                i % w,
                                i / w,
                                theo_core::drawing::placed(l, None, (w, h)),
                                l.gradient_area.as_deref(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            }
            theo_core::Content::Vector(lines) => Some(theo_core::drawing::raster(
                &theo_core::drawing::at_frame(lines, frame),
                w,
                h,
            )),
            _ => l.expanded_dots((w, h)),
        };
        if let Some(pixels) = expanded {
            let mut drawn = theo_core::Tiles::new();
            for (index, pixel) in pixels.into_iter().enumerate().filter(|(_, p)| p[3] != 0) {
                let x = index as u32 % w;
                let y = index as u32 / w;
                let key = ((y / SIDE) as u64) << 32 | (x / SIDE) as u64;
                let tile = drawn
                    .entry(key)
                    .or_insert_with(|| Arc::new(vec![[0; 4]; (SIDE * SIDE) as usize]));
                Arc::make_mut(tile)[((y % SIDE) * SIDE + x % SIDE) as usize] = pixel;
            }
            for (key, tile) in drawn {
                tiles
                    .entry(key)
                    .or_insert_with(Vec::new)
                    .push((tile, opacity))
            }
            continue;
        }
        for (&key, data) in l.tiles() {
            tiles
                .entry(key)
                .or_insert_with(Vec::new)
                .push((data.clone(), opacity));
        }
    }
    for (key, layers) in tiles {
        let left = key as u32 * SIDE;
        let top = (key >> 32) as u32 * SIDE;
        for y in top..h.min(top + SIDE) {
            for x in left..w.min(left + SIDE) {
                let i = ((y - top) * SIDE + x - left) as usize;
                let mut color = background;
                for (pixels, opacity) in &layers {
                    let src = pixels[i];
                    let a = src[3] as f32 * opacity;
                    for c in 0..3 {
                        color[c] += (src[c] as f32 - color[c]) * a;
                    }
                    color[3] += (255. - color[3]) * a;
                }
                if color == background {
                    continue;
                }
                let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
                let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
                for j in y0 as usize..dh.min(y1.ceil() as usize) {
                    let height = y1.min((j + 1) as f32) - y0.max(j as f32);
                    for k in x0 as usize..dw.min(x1.ceil() as usize) {
                        let weight = height * (x1.min((k + 1) as f32) - x0.max(k as f32));
                        for c in 0..4 {
                            sums[j * dw + k][c] += (color[c] - background[c]) * weight;
                        }
                    }
                }
            }
        }
    }
    let pixels = sums
        .into_iter()
        .map(|v| {
            let [r, g, b, a] = v.map(|n| n.round() as u8);
            Color32::from_rgba_premultiplied(r, g, b, a)
        })
        .collect();
    ColorImage::new([dw, dh], pixels)
}

/// 小さな絵を、作品の中で置いた位置、角度、大きさに写す。
fn place(from: &ColorImage, dims: (u32, u32), pose: theo_core::drawing::Pose) -> ColorImage {
    let [w, h] = from.resolution();
    let unit = [dims.0 as f64 / w as f64, dims.1 as f64 / h as f64];
    let mut out = ColorImage::filled(from.resolution(), Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            let [u, v] = pose.local([(x as f64 + 0.5) * unit[0], (y as f64 + 0.5) * unit[1]]);
            let (u, v) = ((u / unit[0]).floor(), (v / unit[1]).floor());
            if u >= 0. && v >= 0. && u < w as f64 && v < h as f64 {
                out[(x, y)] = from[(u as usize, v as usize)];
            }
        }
    }
    out
}
// Only compare tile identities after an edit. The worker shares immutable tile data.
#[derive(Default)]
pub(super) struct LayerImages {
    pub device: Option<Device>,
    pub images: std::collections::HashMap<u64, TextureHandle>,
    seen: std::collections::HashMap<u64, theo_core::Tiles>,
    vectors: std::collections::HashMap<u64, Vec<u8>>,
    current: Option<(u64, [usize; 2])>,
    worker: Option<Receiver<(u64, ColorImage)>>,
}
impl LayerImages {
    #[cfg(feature = "replay")]
    pub(super) fn settled(&self, revision: u64) -> bool {
        self.worker.is_none() && self.current.is_some_and(|(r, _)| r == revision)
    }

    pub fn update(&mut self, ctx: &Context, p: &Project, rev: u64) {
        if let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok((id, image)) => {
                    self.images
                        .insert(id, ctx.load_texture("layer", image, TextureOptions::LINEAR));
                }
                Err(TryRecvError::Empty) => return,
                Err(_) => self.seen.clear(),
            }
            self.worker = None;
        }
        let scale = ctx.pixels_per_point();
        let size = [
            (48. * scale).round() as usize,
            (28. * scale).round() as usize,
        ];
        if self.current == Some((rev, size)) {
            return;
        }
        if self.current.is_some_and(|(_, old)| old != size) {
            self.seen.clear();
        }
        self.images
            .retain(|id, _| p.layers().iter().any(|l| l.id == *id));
        self.seen.retain(|id, _| self.images.contains_key(id));
        let stage = p.selected_stage();
        for layer in p.layers().iter().rev().filter(|l| l.stage == stage) {
            let tiles = layer.tiles();
            let placed = matches!(
                layer.content,
                theo_core::Content::Image | theo_core::Content::Text
            );
            let source = layer.stage_source();
            // 動かした絵は、置いた所に描く。
            let pose = (!placed && !layer.is_gradient() && theo_core::drawing::moving(layer))
                .then(|| theo_core::drawing::pose(p, layer, None));
            let unchanged = if layer.is_gradient()
                || placed
                || pose.is_some()
                || self.vectors.contains_key(&layer.id)
                || matches!(&layer.content, theo_core::Content::Vector(_))
                || layer.dot_size(p.size()).is_some()
            {
                let mut stamp = if let Some(source) = source {
                    contents(p, source)
                } else if layer.is_gradient() || placed {
                    format!("{:?}", layer.values).into_bytes()
                } else if let theo_core::Content::Vector(lines) = &layer.content {
                    theo_core::drawing::stamp(lines)
                } else {
                    format!(
                        "{:?}{:?}",
                        layer.dot_size(p.size()),
                        layer.values.get("filter")
                    )
                    .into_bytes()
                };
                if let Some(pose) = pose {
                    let at = [[0., 0.], [1000., 0.], [0., 1000.]].map(|v| pose.screen(v));
                    stamp.extend(format!("{at:?}").bytes());
                }
                let same = self.vectors.get(&layer.id) == Some(&stamp);
                if !same {
                    self.vectors.insert(layer.id, stamp);
                }
                same
            } else {
                true
            };
            if unchanged
                && self.seen.get(&layer.id).is_some_and(|old| {
                    old.len() == tiles.len()
                        && old
                            .iter()
                            .zip(tiles)
                            .all(|((i, a), (j, b))| i == j && Arc::ptr_eq(a, b))
                })
            {
                continue;
            }
            self.seen.insert(layer.id, tiles.clone());
            let layer = layer.clone();
            let dims = p.size();
            let project = placed.then(|| p.clone());
            let ctx = ctx.clone();
            let device = self.device.clone();
            let (tx, rx) = mpsc::channel();
            self.worker = Some(rx);
            std::thread::spawn(move || {
                theo_core::priority::background();
                let image = project
                    .and_then(|p| {
                        // 置いたキャンバスは、中ほどの絵で見分ける。
                        if let Some(source) = source {
                            let mut p = p.for_stage(source).ok()?;
                            p.workspace.time = p.stage_duration(source) / 2.;
                            return Some(small(device, &p, size));
                        }
                        render::lettering::frame_pixels(&layer, &p, p.workspace.time).map(
                            |pixels| {
                                let text = layer.content == theo_core::Content::Text;
                                let near = text.then(|| close_up(&pixels, size)).flatten();
                                shrink(near.as_ref().unwrap_or(&pixels), size)
                            },
                        )
                    })
                    .unwrap_or_else(|| reduce(dims, false, 0, size, [(&layer, 255)]));
                let image = match pose {
                    Some(pose) => place(&image, dims, pose),
                    None => image,
                };
                let _ = tx.send((layer.id, image));
                ctx.request_repaint();
            });
            return;
        }
        self.current = Some((rev, size));
    }
}

#[cfg(test)]
#[test]
fn a_small_title_fills_its_card() {
    let mut frame = image::RgbaImage::new(1920, 1080);
    for (x, y) in (100..190).flat_map(|x| (900..930).map(move |y| (x, y))) {
        frame.put_pixel(x, y, image::Rgba([20, 90, 160, 255]));
    }
    let card = shrink(&close_up(&frame, [48, 28]).unwrap(), [48, 28]);
    assert_eq!(card[(24, 14)], Color32::from_rgb(20, 90, 160));
    assert_eq!(card[(0, 0)], Color32::TRANSPARENT);
    let inked = card.pixels().iter().filter(|c| c.a() > 128).count();
    assert!(inked > 48 * 28 / 3, "{inked}");
    assert!(close_up(&image::RgbaImage::new(8, 8), [48, 28]).is_none());
}

#[cfg(test)]
#[test]
fn a_canvas_card_shows_what_is_drawn_and_notices_a_redraw() {
    use theo_core::{Editor, FIRST, Id, Kind, Op, Tiles};
    let mut e = Editor::new(Project::new("港".into(), 64, 64).unwrap());
    let layer = Id(Kind::Layer, e.project().workspace.selected);
    let paint = |e: &mut Editor, color: [u8; 4]| {
        let tile = Arc::new(vec![color; 4096]);
        e.manual(vec![Op::PatchTiles(layer, Tiles::from([(0, tile)]))])
            .unwrap();
        let look = small(None, &e.project().for_stage(FIRST).unwrap(), [4, 4]);
        (contents(e.project(), FIRST), look.pixels()[5])
    };
    let red = paint(&mut e, [200, 0, 0, 255]);
    let blue = paint(&mut e, [0, 0, 200, 255]);
    assert_eq!(
        [red.1, blue.1],
        [Color32::from_rgb(200, 0, 0), Color32::from_rgb(0, 0, 200)]
    );
    assert_ne!(red.0, blue.0);
}
