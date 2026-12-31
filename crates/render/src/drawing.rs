use super::*;
use theo_core::{Content, drawing::Canvas};
use theo_core::{Kind, Layer, Pixel, Value, drawing as geo};
pub(super) fn attached(p: &Project, l: &Layer) -> bool {
    (matches!(l.content, Content::Vector(_))
        && p.items(Kind::Node).any(
            |i| matches!(i.values.get("element"),Some(Value::Element(owner,_)) if *owner==l.uid()),
        ))
        || (matches!(l.content, Content::Raster | Content::Vector(_))
            && scene::surface::follow::owner(p, l).is_some())
        || l.dot_size(p.size()).is_some()
        || (matches!(l.content, Content::Raster | Content::Vector(_)) && geo::moving(l))
        || p.items(Kind::Paint)
            .any(|i| i.link("layer") == Some(l.uid()) && i.values.contains_key("view"))
}
pub(super) fn source(frame: u64, l: &Layer, w: u32, h: u32) -> Vec<Pixel> {
    if let Content::Vector(lines) = &l.content {
        return geo::raster(&geo::at_frame(lines, frame), w, h);
    }
    if let Some(pixels) = l.expanded_dots((w, h)) {
        return pixels;
    }
    let mut a = vec![[0; 4]; w as usize * h as usize];
    for (&k, tile) in l.tiles() {
        let x0 = k as u32 * SIDE;
        let y0 = (k >> 32) as u32 * SIDE;
        let n = (x0 + SIDE).min(w).saturating_sub(x0) as usize;
        if n == 0 {
            continue;
        }
        for y in y0..(y0 + SIDE).min(h) {
            let from = ((y - y0) * SIDE) as usize;
            let to = (y * w + x0) as usize;
            a[to..to + n].copy_from_slice(&tile[from..from + n]);
        }
    }
    a
}
/// 絵のある四角と、その中の画素。左、上、右、下の順。
struct Patch {
    bounds: [u32; 4],
    pixels: Vec<Pixel>,
}
impl Patch {
    fn width(&self) -> usize {
        (self.bounds[2] - self.bounds[0]) as usize
    }
    /// 透明な周りを落とす。
    fn trimmed(pixels: Vec<Pixel>, w: u32) -> Self {
        let mut bounds = [w, u32::MAX, 0, 0];
        for (y, row) in pixels.chunks_exact(w as usize).enumerate() {
            if let Some(left) = row.iter().position(|p| *p != [0; 4]) {
                let right = row.iter().rposition(|p| *p != [0; 4]).unwrap();
                bounds[0] = bounds[0].min(left as u32);
                bounds[1] = bounds[1].min(y as u32);
                bounds[2] = bounds[2].max(right as u32 + 1);
                bounds[3] = y as u32 + 1;
            }
        }
        if bounds[3] == 0 {
            bounds = [0; 4];
        }
        let [x0, y0, x1, y1] = bounds.map(|v| v as usize);
        let pixels = (y0..y1)
            .flat_map(|y| &pixels[y * w as usize + x0..y * w as usize + x1])
            .copied()
            .collect();
        Self { bounds, pixels }
    }
    /// 描いたタイルを囲む四角だけを写す。
    fn tiles(l: &Layer, w: u32, h: u32) -> Self {
        let mut bounds = [w, h, 0, 0];
        let boxes = || {
            l.tiles().iter().filter_map(move |(&k, tile)| {
                let (x, y) = (k as u32 * SIDE, (k >> 32) as u32 * SIDE);
                (x < w && y < h).then_some((x, y, (x + SIDE).min(w), (y + SIDE).min(h), tile))
            })
        };
        for (x, y, right, bottom, _) in boxes() {
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(right),
                bounds[3].max(bottom),
            ];
        }
        if bounds[3] == 0 {
            return Self::full(vec![], 0, 0);
        }
        let width = (bounds[2] - bounds[0]) as usize;
        let mut pixels = vec![[0; 4]; width * (bounds[3] - bounds[1]) as usize];
        for (x, y, right, bottom, tile) in boxes() {
            let n = (right - x) as usize;
            for row in y..bottom {
                let from = ((row - y) * SIDE) as usize;
                let to = (row - bounds[1]) as usize * width + (x - bounds[0]) as usize;
                pixels[to..to + n].copy_from_slice(&tile[from..from + n]);
            }
        }
        Self { bounds, pixels }
    }
    fn full(pixels: Vec<Pixel>, w: u32, h: u32) -> Self {
        Self {
            bounds: [0, 0, w, h],
            pixels,
        }
    }
    fn expand(self, w: u32, h: u32) -> Vec<Pixel> {
        if self.bounds == [0, 0, w, h] {
            return self.pixels;
        }
        let mut out = vec![[0; 4]; w as usize * h as usize];
        if self.width() > 0 {
            for (i, row) in self.pixels.chunks_exact(self.width()).enumerate() {
                let at = (self.bounds[1] as usize + i) * w as usize + self.bounds[0] as usize;
                out[at..at + row.len()].copy_from_slice(row);
            }
        }
        out
    }
}
/// 描いた線を画素に直した物。動かすだけの間は直し直さない。
#[derive(Default)]
struct Strokes(HashMap<Id, (Vec<u8>, std::sync::Arc<Patch>)>);

pub(super) fn compose(input: &Input, l: &Layer) -> Result<Vec<Pixel>> {
    let (w, h) = input.project.size();
    Ok(patch(input, l, None)?.expand(w, h))
}
fn patch(input: &Input, l: &Layer, strokes: Option<&mut Strokes>) -> Result<Patch> {
    let p = input.project;
    let (w, h) = p.size();
    let frame = geo::frame_number(p, input.frame.time.seconds());
    let pixels = |layer: &Layer| {
        if matches!(layer.content, Content::Vector(_))
            && !theo_core::placement::fixes(input.frame, layer.uid()).is_empty()
        {
            geo::raster_layer(layer, input.frame, frame, w, h)
        } else {
            source(frame, layer, w, h)
        }
    };
    if l.dot_size((w, h)).is_some() && !geo::moving(l) {
        return Ok(Patch::full(pixels(l), w, h));
    }
    if let Some(item) = p
        .items(Kind::Paint)
        .find(|i| i.link("layer") == Some(l.uid()) && i.values.contains_key("view"))
    {
        return Ok(Patch::full(
            scene::surface::project(input, item, &pixels(l))?,
            w,
            h,
        ));
    }
    let base = geo::base(p, l);
    let clip = base.id != l.id && l.values.get("spill") != Some(&Value::Bool(true));
    if base.id != l.id && p.layer_opacity(input.frame, base).map_err(Error::other)? == 0 {
        return Ok(Patch::full(vec![], 0, 0));
    }
    let src = match (&l.content, strokes) {
        (Content::Vector(lines), Some(cache))
            if theo_core::placement::fixes(input.frame, l.uid()).is_empty() =>
        {
            let mut key = geo::stamp(&geo::at_frame(lines, frame));
            key.extend(w.to_le_bytes());
            key.extend(h.to_le_bytes());
            match cache.0.get(&l.uid()) {
                Some((old, src)) if *old == key => src.clone(),
                _ => {
                    let src = std::sync::Arc::new(Patch::trimmed(pixels(l), w));
                    cache.0.insert(l.uid(), (key, src.clone()));
                    src
                }
            }
        }
        (Content::Raster, _) if l.dot_size((w, h)).is_none() => Patch::tiles(l, w, h).into(),
        _ => Patch::trimmed(pixels(l), w).into(),
    };
    let mask = clip.then(|| pixels(base));
    let pose = geo::pose(p, l, Some(input.frame));
    let [x0, y0, x1, y1] = src.bounds.map(f64::from);
    let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|c| pose.screen(c));
    let range = |i: usize, limit: u32| {
        let (lo, hi) = corners.iter().fold((f64::MAX, f64::MIN), |(lo, hi), c| {
            (lo.min(c[i]), hi.max(c[i]))
        });
        // 丸めの分だけ外側も調べる。
        let from = ((lo - 1.).floor().max(0.) as u32).min(limit);
        from..((hi + 1.).ceil().max(0.) as u32).clamp(from, limit)
    };
    let (columns, lines) = (range(0, w), range(1, h));
    if src.pixels.is_empty() || columns.is_empty() || lines.is_empty() {
        return Ok(Patch::full(vec![], 0, 0));
    }
    let bounds = [columns.start, lines.start, columns.end, lines.end];
    let mut out = vec![[0; 4]; columns.len() * lines.len()];
    let rows = out.chunks_mut(columns.len() * 16).enumerate().collect();
    theo_core::priority::spread(rows, 2, |(n, band): (usize, &mut [Pixel])| {
        for (i, row) in band.chunks_exact_mut(columns.len()).enumerate() {
            let line = f64::from(lines.start + (n * 16 + i) as u32) + 0.5;
            for (col, dst) in columns.clone().zip(row) {
                let [x, y] = pose.local([f64::from(col) + 0.5, line]);
                if x >= x0 && y >= y0 && x < x1 && y < y1 {
                    let (x, y) = (x as usize, y as usize);
                    let [left, top] = [src.bounds[0] as usize, src.bounds[1] as usize];
                    *dst = src.pixels[(y - top) * src.width() + x - left];
                    if let Some(m) = &mask {
                        let cover = m[y * w as usize + x][3];
                        dst[3] = (u16::from(dst[3]) * u16::from(cover) / 255) as u8
                    }
                }
            }
        }
    });
    Ok(Patch {
        bounds,
        pixels: out,
    })
}
/// 新しい面に、絵のある四角だけを書く。残りは透明のまま。
pub(super) fn write(queue: &Queue, target: &Texture, bounds: [u32; 4], pixels: &[Pixel]) {
    let [x, y, right, bottom] = bounds;
    if right <= x || bottom <= y {
        return;
    }
    let mut to = target.as_image_copy();
    to.origin = Origin3d { x, y, z: 0 };
    queue.write_texture(
        to,
        pixels.as_flattened(),
        TexelCopyBufferLayout {
            bytes_per_row: Some((right - x) * 4),
            ..Default::default()
        },
        Extent3d {
            width: right - x,
            height: bottom - y,
            depth_or_array_layers: 1,
        },
    );
}
pub(super) fn drawing(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
    if let Some(l) = input.layer
        && scene::surface::material::target(input, l).is_some()
    {
        return Ok(());
    }
    crate::lettering::register(input, steps);
    if let Some(l) = input.layer
        && attached(input.project, l)
    {
        let mut key = if let Some(size) = l.dot_size(input.project.size())
            && scene::surface::follow::owner(input.project, l).is_none()
            && !geo::moving(l)
        {
            format!("{size:?}{:?}", l.values.get("filter")).into_bytes()
        } else {
            let mut key = input.frame.render_stamp().to_le_bytes().to_vec();
            key.extend(input.frame.time.seconds().to_le_bytes());
            key
        };
        for (k, t) in l.tiles() {
            key.extend(k.to_le_bytes());
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hash = DefaultHasher::new();
            t.as_slice().hash(&mut hash);
            key.extend(hash.finish().to_le_bytes());
        }
        steps.push(Step {
            name: "attached",
            key,
            pass: Pass::Draw(paint),
        });
        return Ok(());
    }
    if let Some(l) = input.layer
        && let Content::Vector(lines) = &l.content
        && !lines.is_empty()
    {
        steps.push(Step {
            name: "drawing",
            key: geo::stamp(&geo::at_frame(
                lines,
                geo::frame_number(input.project, input.frame.time.seconds()),
            )),
            pass: Pass::Draw(paint),
        });
    }
    Ok(())
}
fn paint(input: &Input, g: &mut Gpu, texture: &Texture) -> Result<()> {
    let (w, h) = input.project.size();
    if let Some(l) = input.layer
        && attached(input.project, l)
    {
        let queue = g.queue;
        let patch = patch(input, l, Some(g.store(|_| Strokes::default())))?;
        if scene::surface::follow::owner(input.project, l).is_none() {
            write(queue, texture, patch.bounds, &patch.pixels);
            return Ok(());
        }
        let pixels = patch.expand(w, h);
        let pixels = scene::surface::follow::warp(input, &pixels)?.unwrap_or(pixels);
        write(queue, texture, [0, 0, w, h], &pixels);
    } else if let Some(l) = input.layer
        && let Content::Vector(lines) = &l.content
    {
        let queue = g.queue.clone();
        let lines = geo::at_frame(
            lines,
            geo::frame_number(input.project, input.frame.time.seconds()),
        );
        let pixels = g.store(|_| Canvas::default()).update(&lines, w, h);
        queue.write_texture(
            texture.as_image_copy(),
            pixels.as_flattened(),
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            texture.size(),
        );
    }
    Ok(())
}

pub fn brush_tip(path: &std::path::Path) -> Option<Vec<u8>> {
    let image = image::open(path)
        .ok()?
        .resize_exact(32, 32, image::imageops::FilterType::Triangle)
        .to_luma_alpha8();
    let transparent = image.pixels().any(|p| p[1] < 255);
    let tip: Vec<_> = image
        .pixels()
        .map(|p| if transparent { p[1] } else { 255 - p[0] })
        .collect();
    tip.iter().any(|&v| v > 0).then_some(tip)
}
#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Editor, FIRST, Ink, Layer, Line, Op, drawing::point};
    fn underlay(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
        if let Some(l) = input.layer
            && matches!(l.content, Content::Scene3D | Content::Image)
        {
            steps.push(Step {
                name: "underlay",
                key: vec![],
                pass: Pass::Draw(|input, g, target| {
                    let pixels = if input.layer.unwrap().content == Content::Image {
                        [0, 0, 0, 0, 0, 60, 0, 255, 0, 0, 0, 0]
                    } else {
                        [30, 0, 0, 255, 30, 0, 0, 255, 30, 0, 0, 255]
                    };
                    g.queue.write_texture(
                        target.as_image_copy(),
                        &pixels,
                        TexelCopyBufferLayout {
                            bytes_per_row: Some(12),
                            ..Default::default()
                        },
                        target.size(),
                    );
                    Ok(())
                }),
            });
        }
        Ok(())
    }
    #[test]
    fn drawing_over_scene_and_photo() {
        let mut e = Editor::new(Project::new("重ねる".into(), 3, 1).unwrap());
        let camera = Id(theo_core::Kind::Camera, 1);
        e.manual(vec![
            Op::Create(theo_core::Item::new(camera, Some(FIRST))),
            Op::Set(FIRST.at("camera"), theo_core::Value::Ref(Some(camera))),
        ])
        .unwrap();
        let line = Line {
            id: 1,
            points: vec![point([2.5, 0.5], 1.)],
            closed: false,
            style: Default::default(),
            fill: None,
            ink: Ink {
                version: 1,
                tip: "round".into(),
                color: [0, 0, 90, 255],
                image: None,
                spacing: 1.,
                pressure: vec![],
                mix: 0.,
                scatter: 0.,
                seed: 0,
            },
        };
        for (i, content) in [
            Content::Scene3D,
            Content::Image,
            Content::Vector(vec![line]),
        ]
        .into_iter()
        .enumerate()
        {
            e.manual(vec![Op::Layer(
                Box::new(Layer::screen(
                    i as u64 + 2,
                    FIRST,
                    format!("層{i}"),
                    content,
                )),
                i + 1,
            )])
            .unwrap();
        }
        let mut r = Renderer::new().unwrap();
        r.register(underlay);
        assert_eq!(
            r.frame(e.project(), 0.).unwrap(),
            [30, 0, 0, 255, 0, 60, 0, 255, 0, 0, 90, 255]
        );
    }

    #[test]
    fn drawing_dot_frame_boundaries() {
        let mut e = Editor::new(Project::new("光".into(), 12, 6).unwrap());
        let id = e.project().layers()[0].uid();
        e.manual(vec![
            Op::Set(id.at("resolution"), Value::Vec2([2., 1.])),
            Op::Set(id.at("start"), Value::Time(1.0.into())),
            Op::Set(id.at("end"), Value::Time(2.0.into())),
        ])
        .unwrap();
        e.workspace().time = 1.;
        e.workspace().brush.color = [200, 50, 20];
        e.workspace().brush.opacity = 255;
        e.begin_grid([10., 3.]).unwrap();
        e.finish(false);
        let r = Renderer::new().unwrap();
        for time in [0., 1., 2., 1.] {
            let image = r.frame(e.project(), time).unwrap();
            for (i, &c) in image.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(
                    c,
                    if time == 1. && i % 12 >= 6 {
                        [200, 50, 20, 255]
                    } else {
                        [0; 4]
                    }
                );
            }
        }
        e.manual(vec![Op::Set(id.at("filter"), Value::Text("linear".into()))])
            .unwrap();
        let image = r.frame(e.project(), 1.).unwrap();
        assert!((1..255).contains(&image[5 * 4 + 3]));
    }

    #[test]
    fn the_scene_before_shows_until_the_next_one_has_appeared() {
        let mut p = Project::new("朝の港".into(), 4, 2).unwrap();
        p.white = true;
        let mut e = Editor::new(p);
        let paint = |e: &mut Editor, color, opacity| {
            let layer = e.project().layers().last().unwrap();
            let size = layer.uid().at("resolution");
            e.manual(vec![Op::Set(size, Value::Vec2([1., 1.]))])
                .unwrap();
            e.workspace().brush.color = color;
            e.workspace().brush.opacity = opacity;
            e.begin_grid([1., 1.]).unwrap();
            e.finish(false);
        };
        paint(&mut e, [200, 50, 20], 255);
        e.configure_stage("赤い空", (4, 2), 2.).unwrap();
        e.add_stage(false, vec![]).unwrap();
        paint(&mut e, [20, 50, 200], 128);
        e.configure_stage("薄い海", (4, 2), 2.).unwrap();
        let film = e.join_stages(vec![]).unwrap();
        let sea = e.project().cuts(film)[1].uid();
        // 2.5秒で一度着き、3秒に現れ終わる。
        let keys = [(2., -4.), (2.5, 0.), (2.75, -4.), (3., 0.)];
        for (n, (at, x)) in keys.into_iter().enumerate() {
            let key = theo_core::Key::new(
                n as u64 + 1,
                sea.at("position.x"),
                f64::into(at),
                Value::Number(x),
            );
            e.manual(vec![Op::PutKey(key)]).unwrap();
        }
        let r = Renderer::new().unwrap();
        let at = |t| r.frame(e.project(), t).unwrap()[..4].to_vec();
        let red = [200, 50, 20, 255];
        assert_eq!(at(1.9), red);
        assert_eq!(at(2.), red);
        // 着いた後も現れ終わった後も、同じ色に見える。
        let near = |a: Vec<u8>, b: Vec<u8>| a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1);
        assert!(near(at(2.5), at(3.)), "{:?} {:?}", at(2.5), at(3.));
        assert!(at(3.)[2] > 200, "{:?}", at(3.));
    }
    #[test]
    fn drawing_part_clip_keeps_original_pixels() {
        use theo_core::{Cache, Editor, FIRST, Op, evaluate};
        let mut e = Editor::new(Project::new("扉".into(), 12, 12).unwrap());
        let base = Id(Kind::Layer, 1);
        e.workspace().brush.diameter = 4.;
        e.begin([6., 7.]).unwrap();
        e.finish(false);
        let mut ink = Layer::screen(2, FIRST, "錆".into(), Content::Raster);
        ink.values
            .insert("part_layer".into(), Value::Ref(Some(base)));
        e.manual(vec![
            Op::Set(base.at("mechanism"), Value::Text("gate".into())),
            Op::Layer(Box::new(ink), 1),
        ])
        .unwrap();
        e.begin([1., 7.]).unwrap();
        e.line([10., 7.]).unwrap();
        e.finish(false);
        let sample = |p: &Project, x: usize, y: usize| {
            let mut cache = Cache::default();
            let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
            let l = &p.layers()[1];
            compose(
                &Input {
                    draft: false,
                    project: p,
                    frame,
                    layer: Some(l),
                },
                l,
            )
            .unwrap()[y * 12 + x][3]
        };
        assert_eq!(sample(e.project(), 1, 7), 0);
        assert!(sample(e.project(), 6, 7) > 0);
        e.manual(vec![
            Op::Set(Id(Kind::Layer, 2).at("spill"), Value::Bool(true)),
            Op::Set(base.at("opening"), Value::Number(10. / 3.)),
        ])
        .unwrap();
        assert!(sample(e.project(), 1, 1) > 0);
        assert_eq!(sample(e.project(), 1, 7), 0);
        assert!(e.project().layers()[1].pixel(1, 7)[3] > 0);
    }
}
