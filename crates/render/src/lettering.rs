use crate::{Gpu, Input, Pass, Step};
use skrifa::{FontRef, MetadataProvider, instance::Size, outline::OutlinePen};
use std::{collections::BTreeMap, io::BufReader, path::PathBuf, sync::OnceLock};
use theo_core::{Content, Value, storage::AssetFile};
mod panels;
pub use theo_core::layout::panel_number;
type Values = BTreeMap<String, Value>;
fn num(v: &Values, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|x| x.number().ok()).unwrap_or(d)
}
fn text<'a>(v: &'a Values, k: &str) -> &'a str {
    match v.get(k) {
        Some(Value::Text(s)) => s,
        _ => "",
    }
}
fn color(v: &Values, k: &str) -> [u8; 4] {
    match v.get(k) {
        Some(Value::Color(c)) => c.map(|f| (f * 255.).round() as u8),
        _ => [0, 0, 0, 255],
    }
}
fn flag(v: &Values, k: &str) -> bool {
    matches!(v.get(k), Some(Value::Bool(true)))
}
pub fn origin(v: &Values, (w, h): (u32, u32)) -> [f64; 2] {
    let mut p = [num(v, "position.x", 0.), num(v, "position.y", 0.)];
    if let (Some(Value::Vec2(base)), Some(Value::Vec2(pin))) = (v.get("pin_base"), v.get("pin")) {
        for (i, n) in [w, h].into_iter().enumerate() {
            p[i] += (n as f64 - base[i]) * pin[i];
        }
    }
    p
}
pub(crate) fn resolved(input: &Input) -> Values {
    let l = input.layer.unwrap();
    let mut v = l.values.clone();
    for (addr, x) in &input.frame.values {
        if addr.0 == l.uid() {
            v.insert(addr.1.clone(), x.value.clone());
        }
    }
    if text(&v, "panel_kind") == "number" {
        let word = panel_number(&v);
        v.insert("text".into(), Value::Text(word));
    }
    if v.contains_key("frame_size") {
        select_frame(&mut v, input.frame.time.seconds());
    }
    v
}
fn select_frame(v: &mut Values, time: f64) {
    let Some(Value::Frames(frames)) = v.remove("frames") else {
        return;
    };
    let start = match v.get("start") {
        Some(Value::Time(t)) => t.seconds(),
        _ => 0.,
    };
    let total = frames.iter().map(|(_, t)| t.seconds()).sum::<f64>();
    let at = (time - start) * num(v, "frame_rate", 1.) + num(v, "frame_offset", 0.);
    v.remove("image");
    if total <= 0.
        || time + 1e-9 < start
        || matches!(v.get("end"), Some(Value::Time(t)) if time + 1e-9 >= t.seconds())
        || matches!(v.get("frame_cuts"), Some(Value::Points(cuts)) if cuts.iter().any(|[a,b]| time + 1e-9 >= *a && time + 1e-9 < *b))
    {
        return;
    }
    let mut local = (at + 1e-9).rem_euclid(total);
    for (id, duration) in frames {
        if local < duration.seconds() {
            v.insert("image".into(), Value::Ref(Some(id)));
            break;
        }
        local -= duration.seconds();
    }
}

pub fn ink_bounds(image: &image::RgbaImage) -> Option<[u32; 4]> {
    let (mut left, mut top) = image.dimensions();
    let (mut right, mut bottom) = (0, 0);
    for (x, y, c) in image.enumerate_pixels() {
        if c[3] != 0 {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        }
    }
    (left < right).then_some([left, top, right, bottom])
}

// 文字とコマは、描き終えた形の中心で映す。
fn reflect(out: &mut image::RgbaImage, v: &Values) {
    let horizontal = flag(v, "mirror_x");
    let vertical = flag(v, "mirror_y");
    if (horizontal || vertical)
        && let Some([x, y, u, b]) = ink_bounds(out)
    {
        let mut area = image::imageops::crop(out, x, y, u - x, b - y);
        if horizontal {
            image::imageops::flip_horizontal_in_place(&mut *area)
        }
        if vertical {
            image::imageops::flip_vertical_in_place(&mut *area)
        }
    }
}

fn scale(v: &Values) -> [f64; 2] {
    ["scale.x", "scale.y"].map(|k| num(v, k, 1.).abs().min(64.))
}
// 組み終えた文字を、形の中心で回し、伸び縮みさせる。
fn pose(out: &mut image::RgbaImage, v: &Values) {
    if num(v, "rotation", 0.) == 0. && scale(v) == [1.; 2] {
        return;
    }
    let Some([x, y, u, b]) = ink_bounds(out) else {
        return;
    };
    let area = image::imageops::crop_imm(out, x, y, u - x, b - y).to_image();
    out.fill(0);
    let mut values = Values::from([
        ("position.x".into(), Value::Number(x.into())),
        ("position.y".into(), Value::Number(y.into())),
    ]);
    for key in ["rotation", "scale.x", "scale.y"] {
        if let Some(value) = v.get(key) {
            values.insert(key.into(), value.clone());
        }
    }
    photo(out, &area, &values);
}

pub fn frame_pixels(
    layer: &theo_core::Layer,
    project: &theo_core::Project,
    time: f64,
) -> Option<image::RgbaImage> {
    let mut cache = Default::default();
    let frame = theo_core::eval::evaluate(project, layer.stage, time.into(), &mut cache).ok()?;
    let v = resolved(&Input {
        draft: false,
        project,
        frame,
        layer: Some(layer),
    });
    if layer.content == Content::Text {
        let (w, h) = project.size();
        let mut out = image::RgbaImage::new(w, h);
        letters(&mut out, &v);
        reflect(&mut out, &v);
        pose(&mut out, &v);
        return Some(out);
    }
    if panels::enabled(&v) {
        let (w, h) = project.size();
        let mut out = image::RgbaImage::new(w, h);
        panels::paint(&mut out, project, &v);
        reflect(&mut out, &v);
        return Some(out);
    }
    let file = project.asset_file(v.get("image")?.id()?).ok()?;
    let src = decode(file, &v)?;
    let (w, h) = project.size();
    let mut out = image::RgbaImage::new(w, h);
    photo(&mut out, &src, &v);
    Some(out)
}
pub(crate) fn register(input: &Input, steps: &mut Vec<Step>) {
    if let Some(l) = input.layer
        && matches!(l.content, Content::Image | Content::Text)
    {
        // 並べる文字は先頭も含めて placement が描く。
        if l.content == Content::Text
            && theo_core::placement::generator(input.frame, l.uid()).is_some()
        {
            return;
        }
        let v = resolved(input);
        let hash = asset(input, &v).map_or("", AssetFile::sha256);
        if l.content == Content::Image
            && hash.is_empty()
            && l.stage_pixels.is_none()
            && !panels::enabled(&v)
        {
            return;
        }
        let mut key = format!("{:?}{v:?}{hash}", l.content).into_bytes();
        if l.stage_pixels.is_some()
            || panels::enabled(&v)
            || crate::scene::surface::follow::owner(input.project, l).is_some()
        {
            key.extend(input.frame.render_stamp().to_le_bytes());
            key.extend(input.frame.time.seconds().to_le_bytes());
        }
        steps.push(Step {
            name: "lettering",
            key,
            pass: Pass::Draw(paint),
        });
    }
}
fn asset<'a>(input: &'a Input, v: &Values) -> Option<&'a AssetFile> {
    input.project.asset_file(v.get("image")?.id()?).ok()
}
fn reader(f: &AssetFile) -> Option<image::ImageReader<BufReader<std::fs::File>>> {
    image::ImageReader::new(BufReader::new(f.open_verified().ok()?))
        .with_guessed_format()
        .ok()
}
type VectorImage = fn(&AssetFile, Option<(u32, u32)>) -> Option<image::RgbaImage>;
pub static VECTOR_IMAGE: OnceLock<VectorImage> = OnceLock::new();

fn target(v: &Values) -> Option<(u32, u32)> {
    let [a, b] = picked(v);
    let dim = |k: &str, i: usize| {
        (num(v, k, 1.) / (b[i] - a[i]).max(0.001))
            .ceil()
            .clamp(1., 65536.) as u32
    };
    v.contains_key("width")
        .then(|| (dim("width", 0), dim("height", 1)))
}
fn decode(f: &AssetFile, v: &Values) -> Option<image::RgbaImage> {
    let source = reader(f)?;
    if source.format().is_none() {
        return VECTOR_IMAGE.get()?(f, target(v));
    }
    Some(source.decode().ok()?.into_rgba8())
}
pub fn dimensions(f: &AssetFile) -> Option<(u32, u32)> {
    let image = decode(f, &Values::new())?;
    Some((image.width(), image.height()))
}
pub fn encode(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    use image::ImageEncoder;
    let f = std::fs::File::create_new(path)?;
    let result = image::codecs::png::PngEncoder::new(f)
        .write_image(rgba, w, h, image::ExtendedColorType::Rgba8)
        .map_err(std::io::Error::other);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}
pub(crate) fn paint(input: &Input, g: &mut Gpu, texture: &wgpu::Texture) -> crate::Result<()> {
    let (w, h) = input.project.size();
    let v = resolved(input);
    let mut out = image::RgbaImage::new(w, h);
    if input.layer.unwrap().content == Content::Text {
        let id = input.layer.unwrap().uid();
        if let Some(node) = theo_core::placement::generator(input.frame, id)
            && let Some(unit) = theo_core::placement::text_unit(input.frame, node)
        {
            let settings = theo_core::typography::Settings::read(&v).map_err(|_| {
                std::io::Error::other("文字を並べられません。本文を短くしてください")
            })?;
            let shapes = typeset::arranged(input.project, input.frame, node, unit, &v, &settings);
            finish(&mut out, &v, shapes, num(&v, "size", 58.) as f32);
            reflect(&mut out, &v);
        } else {
            letters(&mut out, &v);
            reflect(&mut out, &v);
            pose(&mut out, &v);
        }
    } else if let Some(layer) = input.layer
        && let Some(pixels) = &layer.stage_pixels
        && let Some(s) = layer.stage_source()
    {
        let (sw, sh) = input.project.stage_size(s);
        let src = image::RgbaImage::from_raw(sw, sh, pixels.as_ref().clone())
            .ok_or_else(|| std::io::Error::other("キャンバスの大きさを確認してください。"))?;
        photo(&mut out, &src, &v);
    } else if panels::enabled(&v) {
        panels::paint(&mut out, input.project, &v);
        reflect(&mut out, &v);
    } else if let Some(file) = asset(input, &v) {
        let cache = g.store(|_| {
            (
                String::new(),
                image::RgbaImage::default(),
                Cut::default(),
                Reduced::default(),
            )
        });
        let key = if v.get("svg_source").and_then(Value::id).is_some() {
            format!("{}:{:?}", file.sha256(), target(&v))
        } else {
            file.sha256().to_owned()
        };
        if cache.0 != key {
            let img = decode(file, &v).ok_or_else(|| {
                std::io::Error::other(
                    "写真を読み込めません。作品の配置は残っています。元の画像を確認してください。",
                )
            })?;
            *cache = (key, img, Cut::default(), Reduced::default());
        }
        // 動かしている間は大きさが変わらないので、縮めた絵を使い回す。
        let size = cache.1.dimensions().into();
        let cut = cut(&v, size);
        if cache.2 != cut {
            cache.3 = reduce(&cache.1, cut);
            cache.2 = cut;
        }
        place(&mut out, &cache.3, size, &v);
    }
    let warped = crate::scene::surface::follow::warp(input, out.as_raw().as_chunks::<4>().0)?;
    g.queue.write_texture(
        texture.as_image_copy(),
        warped
            .as_deref()
            .map_or(out.as_raw().as_slice(), |p| p.as_flattened()),
        wgpu::TexelCopyBufferLayout {
            bytes_per_row: Some(w * 4),
            ..Default::default()
        },
        texture.size(),
    );
    Ok(())
}
/// 透明な画素の色を混ぜずに平均する。
fn average(pixels: impl Iterator<Item = (image::Rgba<u8>, f32)>) -> image::Rgba<u8> {
    let mut sum = [0f32; 4];
    let mut total = 0.;
    for (p, weight) in pixels {
        let alpha = f32::from(p[3]) * weight;
        for k in 0..3 {
            sum[k] += f32::from(p[k]) * alpha;
        }
        sum[3] += alpha;
        total += weight;
    }
    if sum[3] <= 0. {
        return image::Rgba([0; 4]);
    }
    let [r, g, b] = [0, 1, 2].map(|k| (sum[k] / sum[3]).round() as u8);
    image::Rgba([r, g, b, (sum[3] / total).round() as u8])
}
fn sample(src: &image::RgbaImage, x: f64, y: f64) -> image::Rgba<u8> {
    let (w, h) = src.dimensions();
    // 等倍で置いた絵は、計算の端数を落として元の画素をそのまま返す。
    let x = (x * 256.).round().clamp(0., f64::from(w - 1) * 256.) / 256.;
    let y = (y * 256.).round().clamp(0., f64::from(h - 1) * 256.) / 256.;
    let (i, j) = (x as u32, y as u32);
    let (fx, fy) = (x.fract() as f32, y.fract() as f32);
    if fx == 0. && fy == 0. {
        return *src.get_pixel(i, j);
    }
    average(
        [
            (0, 0, (1. - fx) * (1. - fy)),
            (1, 0, fx * (1. - fy)),
            (0, 1, (1. - fx) * fy),
            (1, 1, fx * fy),
        ]
        .into_iter()
        .filter(|&(_, _, weight)| weight > 0.)
        .map(|(a, b, weight)| {
            let at = ((i + a).min(w - 1), (j + b).min(h - 1));
            (*src.get_pixel(at.0, at.1), weight)
        }),
    )
}
/// 置く大きさに合わせて縮めた、使う範囲だけの絵。
#[derive(Default)]
struct Reduced {
    image: image::RgbaImage,
    start: [f64; 2],
    step: [f64; 2],
}
/// 切り出す範囲と、一画素にまとめる縦横の数。
type Cut = ([u32; 2], [u32; 2], [u32; 2]);
fn picked(v: &Values) -> [[f64; 2]; 2] {
    match v.get("crop") {
        Some(Value::Points(p)) if p.len() == 2 => [p[0], p[1]],
        _ => [[0., 0.], [1., 1.]],
    }
}
/// 動く絵のコマは、一覧の中で占める分だけを一枚として置く。
fn placed(v: &Values, size: [u32; 2]) -> [f64; 2] {
    let w = num(v, "width", size[0] as f64).clamp(1., 65536.);
    let h = num(v, "height", size[1] as f64).clamp(1., 65536.);
    match v.get("frame_size") {
        Some(Value::Vec2([mw, mh])) => [
            w * size[0] as f64 / mw.max(1.),
            h * size[1] as f64 / mh.max(1.),
        ],
        _ => [w, h],
    }
}
fn cut(v: &Values, size: [u32; 2]) -> Cut {
    let rect = picked(v);
    let to = placed(v, size);
    let start = [0, 1].map(|k| ((rect[0][k] * size[k] as f64).floor() as u32).min(size[k] - 1));
    let end =
        [0, 1].map(|k| ((rect[1][k] * size[k] as f64).ceil() as u32).clamp(start[k] + 1, size[k]));
    // 大きな写真を小さく置く時は、間の画素を捨てずに平均する。
    let step = [0, 1].map(|k| {
        let ratio = (rect[1][k] - rect[0][k]) * size[k] as f64 / to[k];
        1 << (ratio.max(1.).log2() as u32).min(15)
    });
    (start, end, step)
}
fn reduce(src: &image::RgbaImage, (start, end, step): Cut) -> Reduced {
    let [w, h] = [0, 1].map(|k| (end[k] - start[k]).div_ceil(step[k]));
    let mut image = image::RgbaImage::new(w, h);
    rows(&mut image, 0, |x, y, out| {
        let [x, y] = [start[0] + x * step[0], start[1] + y * step[1]];
        *out = if step == [1, 1] {
            *src.get_pixel(x, y)
        } else {
            average((y..(y + step[1]).min(end[1])).flat_map(|j| {
                (x..(x + step[0]).min(end[0])).map(move |i| (*src.get_pixel(i, j), 1.))
            }))
        };
    });
    Reduced {
        image,
        start: start.map(f64::from),
        step: step.map(f64::from),
    }
}
/// 行を分けて、使える全部の芯で塗る。
fn rows(
    out: &mut image::RgbaImage,
    top: usize,
    paint: impl Fn(u32, u32, &mut image::Rgba<u8>) + Sync,
) {
    let width = out.width() as usize * 4;
    let count = (out.height() as usize).saturating_sub(top);
    if count == 0 || width == 0 {
        return;
    }
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let band = count.div_ceil(workers);
    let paint = &paint;
    let pixels: &mut [u8] = out;
    std::thread::scope(|s| {
        for (i, part) in pixels[top * width..].chunks_mut(band * width).enumerate() {
            s.spawn(move || {
                for (j, line) in part.chunks_exact_mut(width).enumerate() {
                    let y = (top + i * band + j) as u32;
                    for (x, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let mut pixel = image::Rgba(*p);
                        paint(x as u32, y, &mut pixel);
                        *p = pixel.0;
                    }
                }
            });
        }
    });
}
fn photo(out: &mut image::RgbaImage, src: &image::RgbaImage, v: &Values) {
    let size = src.dimensions().into();
    place(out, &reduce(src, cut(v, size)), size, v);
}
fn place(out: &mut image::RgbaImage, src: &Reduced, size: [u32; 2], v: &Values) {
    let [x, y] = origin(v, out.dimensions());
    let (cx, cy) = (
        x + num(v, "width", size[0] as f64).clamp(1., 65536.) / 2.,
        y + num(v, "height", size[1] as f64).clamp(1., 65536.) / 2.,
    );
    let [w, h] = placed(v, size);
    let [sx, sy] = scale(v);
    let (w, h) = (w * sx, h * sy);
    if w <= 0. || h <= 0. {
        return;
    }
    let (s, c) = num(v, "rotation", 0.).to_radians().sin_cos();
    let (rx, ry) = (
        (w * c.abs() + h * s.abs()) / 2.,
        (w * s.abs() + h * c.abs()) / 2.,
    );
    let rect = picked(v);
    let mirror = ["mirror_x", "mirror_y"].map(|k| flag(v, k));
    let light = num(v, "lightness", 0.);
    let sat = num(v, "saturation", 1.);
    let [across, down] = [(cx, rx), (cy, ry)]
        .map(|(mid, half)| (mid - half).floor() as u32..(mid + half).ceil() as u32);
    rows(out, down.start as usize, |i, j, dst| {
        if !across.contains(&i) || !down.contains(&j) {
            return;
        }
        let (dx, dy) = (i as f64 + 0.5 - cx, j as f64 + 0.5 - cy);
        let f = [(dx * c + dy * s) / w + 0.5, (dy * c - dx * s) / h + 0.5];
        if !f.iter().all(|f| (0.0..1.).contains(f)) {
            return;
        }
        let [x, y] = [0, 1].map(|k| {
            let f = if mirror[k] { 1. - f[k] } else { f[k] };
            let at = (rect[0][k] + f * (rect[1][k] - rect[0][k])) * size[k] as f64;
            (at - src.start[k]) / src.step[k] - 0.5
        });
        let mut p = sample(&src.image, x, y);
        if light != 0. || sat != 1. {
            let gray = 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
            for a in &mut p.0[..3] {
                *a = (gray + (*a as f64 - gray) * sat + light).round() as u8;
            }
        }
        *dst = p;
    });
}
struct Face {
    path: PathBuf,
    data: OnceLock<Option<Vec<u8>>>,
    title: OnceLock<Option<String>>,
}
// 一覧を開くたびに全書体を読み込まないよう、名前の表だけを拾う。
fn title(path: &std::path::Path) -> Option<String> {
    use read_fonts::{FontData, FontRead, tables::name::Name, types::NameId};
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let mut at = |start: u32, len: usize| {
        let mut bytes = vec![0; len];
        file.seek(SeekFrom::Start(start.into())).ok()?;
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    };
    let long = |b: &[u8]| u32::from_be_bytes(b[..4].try_into().unwrap());
    let head = at(0, 16)?;
    let base = if &head[..4] == b"ttcf" {
        long(&head[12..])
    } else {
        0
    };
    let count = at(base.checked_add(4)?, 2)?;
    let count = usize::from(u16::from_be_bytes([count[0], count[1]]));
    let tables = at(base.checked_add(12)?, count * 16)?;
    let entry = tables
        .as_chunks::<16>()
        .0
        .iter()
        .find(|t| &t[..4] == b"name")?;
    let len = long(&entry[12..]) as usize;
    if len > 1 << 20 {
        return None;
    }
    let bytes = at(long(&entry[8..]), len)?;
    let names = Name::read(FontData::new(&bytes)).ok()?;
    names
        .name_record()
        .iter()
        .filter(|n| n.name_id() == NameId::FULL_NAME)
        .filter_map(|n| {
            let text = n.string(names.string_data()).ok()?.to_string();
            // Windowsの日本語名、英語名、そのほかの順。
            let rank = match (n.platform_id(), n.language_id()) {
                (3, 0x411) => 0,
                (3, 0x409) => 1,
                _ => 2,
            };
            (!text.trim().is_empty()).then_some((rank, text))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, text)| text)
}
impl Face {
    fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(
            self.data
                .get_or_init(|| std::fs::read(&self.path).ok())
                .as_ref()?,
            0,
        )
        .ok()
    }
}
fn faces() -> &'static BTreeMap<String, Face> {
    static F: OnceLock<BTreeMap<String, Face>> = OnceLock::new();
    F.get_or_init(|| {
        let mut map = BTreeMap::new();
        let mut dirs: Vec<PathBuf> = if cfg!(windows) {
            vec![
                PathBuf::from(
                    std::env::var_os("SystemRoot").unwrap_or_else(|| "C:/Windows".into()),
                )
                .join("Fonts"),
            ]
        } else {
            vec![
                "/System/Library/Fonts".into(),
                "/Library/Fonts".into(),
                "/usr/share/fonts".into(),
                "/usr/local/share/fonts".into(),
            ]
        };
        // 自分で入れた書体は、OSとは別の場所に置かれる。
        let own = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .map(|d| PathBuf::from(d).join("Microsoft/Windows/Fonts"))
        } else {
            std::env::var_os("HOME").map(|d| {
                PathBuf::from(d).join(if cfg!(target_os = "macos") {
                    "Library/Fonts"
                } else {
                    ".local/share/fonts"
                })
            })
        };
        dirs.splice(..0, own);
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let path = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    dirs.push(path);
                    continue;
                }
                if let Some(n) = path.file_name().and_then(|s| s.to_str())
                    && n.rsplit('.').next().is_some_and(|s| {
                        matches!(s.to_lowercase().as_str(), "otf" | "ttf" | "ttc" | "otc")
                    })
                {
                    // 同じファイル名があれば、先に読むOSの書体を使う。
                    map.entry(n.to_owned()).or_insert_with(|| Face {
                        path,
                        data: OnceLock::new(),
                        title: OnceLock::new(),
                    });
                }
            }
        }
        map
    })
}
pub fn fonts() -> impl Iterator<Item = &'static str> {
    faces().keys().map(String::as_str)
}
pub fn font_title(file: &str) -> &str {
    faces()
        .get(file)
        .and_then(|f| f.title.get_or_init(|| title(&f.path)).as_deref())
        .unwrap_or(file)
}
pub fn fonts_by_title() -> &'static [&'static str] {
    static SORTED: OnceLock<Vec<&str>> = OnceLock::new();
    SORTED.get_or_init(|| {
        let mut all: Vec<_> = fonts().collect();
        all.sort_by_cached_key(|n| font_title(n).to_lowercase());
        all
    })
}
pub fn fallback() -> &'static str {
    static DEFAULT: OnceLock<&str> = OnceLock::new();
    DEFAULT.get_or_init(|| {
        [
            "YuGothM.ttc",
            "meiryo.ttc",
            "msgothic.ttc",
            "NotoSansCJK-Regular.ttc",
            "ヒラギノ角ゴシック W3.ttc",
        ]
        .into_iter()
        .chain(fonts().filter(|n| {
            n.contains("Japan") || n.contains("JP") || n.contains("CJK") || n.contains("Hiragino")
        }))
        .find(|n| {
            faces()
                .get(*n)
                .and_then(Face::font)
                .is_some_and(|f| f.charmap().map('空').is_some())
        })
        .unwrap_or_else(|| fonts().next().unwrap_or(""))
    })
}
#[derive(Default)]
struct Path {
    keep_horizontal: bool,
    opacity: Option<f32>,
    start: [f32; 2],
    last: [f32; 2],
    edges: Vec<([f32; 2], [f32; 2])>,
}
impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = [x, y];
        self.last = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = [x, y];
        if self.keep_horizontal || self.last[1] != y {
            self.edges.push((self.last, p));
        }
        self.last = p;
    }
    fn quad_to(&mut self, x: f32, y: f32, u: f32, v: f32) {
        let [a, b] = self.last;
        self.curve_to(
            (a + 2. * x) / 3.,
            (b + 2. * y) / 3.,
            (u + 2. * x) / 3.,
            (v + 2. * y) / 3.,
            u,
            v,
        );
    }
    fn curve_to(&mut self, x: f32, y: f32, u: f32, v: f32, end_x: f32, end_y: f32) {
        let [a, b] = self.last;
        for i in 1..=12 {
            let t = i as f32 / 12.;
            let q = 1. - t;
            let f = |a, x, u, z| {
                q * q * q * a + 3. * q * q * t * x + 3. * q * t * t * u + t * t * t * z
            };
            self.line_to(f(a, x, u, end_x), f(b, y, v, end_y));
        }
    }
    fn close(&mut self) {
        self.line_to(self.start[0], self.start[1]);
    }
}

#[derive(Clone, Copy)]
struct Glyph {
    p: [f32; 2],
    size: f32,
    ink: [u8; 4],
    bold: bool,
}
fn glyph(out: &mut image::RgbaImage, path: &Path, g: Glyph, radius: f32) {
    use image::Pixel;
    let [x, y] = g.p;
    let top = y + g.size * 0.86;
    let mut hits = vec![];
    let r = radius + if g.bold { g.size * 0.022 } else { 0. };
    for j in (y - g.size * 0.35 - r).floor() as u32
        ..out.height().min((y + g.size * 1.35 + r).ceil() as u32)
    {
        let mut spans = Vec::new();
        let steps = if r > 0. { 4 } else { 0 };
        for step in 0..=steps {
            let dy = if steps == 0 {
                0.
            } else {
                r * (step as f32 / 2. - 1.)
            };
            let expand = (r * r - dy * dy).max(0.).sqrt();
            let scan = top - j as f32 - 0.5 + dy;
            hits.clear();
            for &([a, b], [u, v]) in &path.edges {
                if (b <= scan) != (v <= scan) {
                    hits.push((
                        x + a + (scan - b) * (u - a) / (v - b),
                        if v > b { 1 } else { -1 },
                    ));
                }
            }
            hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut depth = 0;
            let mut start = 0.;
            for &(pos, dir) in &hits {
                if depth == 0 {
                    start = pos;
                }
                depth += dir;
                if depth == 0 {
                    spans.push((start - expand, pos + expand));
                }
            }
        }
        spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = 0.0_f32;
        for (a, b) in spans {
            let a = a.max(end);
            end = end.max(b);
            for i in a.floor() as u32..out.width().min(b.ceil() as u32) {
                let mut ink = g.ink;
                ink[3] = (ink[3] as f32 * (b.min(i as f32 + 1.) - a.max(i as f32)).max(0.)) as u8;
                if ink[3] > 0 {
                    out.get_pixel_mut(i, j).blend(&image::Rgba(ink));
                }
            }
        }
    }
}
mod typeset;
pub use typeset::{letter_boxes, letter_positions};
fn letters(out: &mut image::RgbaImage, v: &Values) {
    if !text(v, "typesetting").is_empty()
        && let Ok(settings) = theo_core::typography::Settings::read(v)
    {
        let shapes = typeset::compose(v, out.dimensions(), &settings);
        finish(out, v, shapes, num(v, "size", 58.).clamp(2., 2048.) as f32);
        return;
    }
    legacy_letters(out, v);
}
fn legacy_letters(out: &mut image::RgbaImage, v: &Values) {
    let default = faces().get(fallback()).and_then(Face::font);
    let chosen = faces().get(text(v, "font")).and_then(Face::font);
    let size = num(v, "size", 58.).clamp(2., 2048.) as f32;
    let vertical = flag(v, "vertical");
    let advance = (size + num(v, "tracking", 0.) as f32).max(1.);
    let leading = (size + num(v, "leading", 6.) as f32).max(1.);
    let [x, y] = origin(v, out.dimensions()).map(|n| n as f32);
    let range = match v.get("accent_range") {
        Some(Value::Vec2([a, b])) => *a as usize..*b as usize,
        _ => 0..0,
    };
    let mut index = 0;
    let mut shapes = vec![];
    let mut add = |ch: char, g: Glyph| {
        if g.p[0] < -2. * g.size - 64.
            || g.p[1] < -2. * g.size - 64.
            || g.p[0] > out.width() as f32 + 64.
            || g.p[1] > out.height() as f32 + 64.
        {
            return;
        }
        for face in [chosen.as_ref(), default.as_ref()].into_iter().flatten() {
            if let Some(id) = face.charmap().map(ch)
                && let Some(shape) = face.outline_glyphs().get(id)
            {
                let mut path = Path::default();
                if shape.draw(Size::new(g.size), &mut path).is_ok() {
                    shapes.push((path, g));
                    break;
                }
            }
        }
    };
    for (row, line) in text(v, "text").split('\n').enumerate() {
        let len = line.chars().count();
        let offset = match text(v, "align") {
            "中央" => 0.5,
            "末尾" => 1.,
            _ => 0.,
        } * len as f32
            * advance;
        let point = |u: f32, t: f32| {
            let a = u - offset;
            let b = row as f32 * leading + t;
            if vertical {
                [x - b, y + a]
            } else {
                [x + a, y + b]
            }
        };
        for (i, ch) in line.chars().enumerate() {
            let mark = range.contains(&(index + i));
            add(
                ch,
                Glyph {
                    p: point(i as f32 * advance, 0.),
                    size,
                    ink: color(v, if mark { "accent_color" } else { "color" }),
                    bold: flag(v, if mark { "accent_bold" } else { "bold" }),
                },
            );
        }
        let ruby = text(v, "ruby");
        let n = ruby.chars().count();
        let (begin, end) = if range.is_empty() {
            (0, len)
        } else {
            (
                range.start.saturating_sub(index).min(len),
                range.end.saturating_sub(index).min(len),
            )
        };
        if n > 0
            && end > begin
            && (range.is_empty() && row == 0
                || range.contains(&index.saturating_add(begin)) && index + begin == range.start)
        {
            let small = (size * 0.45).min(advance * (end - begin) as f32 / n as f32);
            for (i, ch) in ruby.chars().enumerate() {
                let u = (begin + end) as f32 * advance * 0.5 + (i as f32 - n as f32 * 0.5) * small;
                add(
                    ch,
                    Glyph {
                        p: point(u, if vertical { -size } else { -small }),
                        size: small,
                        ink: color(v, "color"),
                        bold: false,
                    },
                );
            }
        }
        index += len + 1;
    }
    finish(out, v, shapes, size);
}
fn finish(out: &mut image::RgbaImage, v: &Values, shapes: Vec<(Path, Glyph)>, size: f32) {
    if flag(v, "shadow") {
        for (path, g) in &shapes {
            let mut shadow = *g;
            shadow.p = shadow.p.map(|a| a + size * 0.07);
            shadow.ink = [0, 0, 0, (140. * path.opacity.unwrap_or(1.)).round() as u8];
            glyph(out, path, shadow, 0.);
        }
    }
    let stroke = num(v, "stroke", 0.).clamp(0., 32.) as f32;
    if stroke > 0. {
        for (path, g) in &shapes {
            glyph(
                out,
                path,
                Glyph {
                    ink: {
                        let mut ink = color(v, "outline");
                        ink[3] = (f32::from(ink[3]) * path.opacity.unwrap_or(1.)).round() as u8;
                        ink
                    },
                    ..*g
                },
                stroke,
            );
        }
    }
    for (path, g) in shapes {
        glyph(out, &path, g, 0.);
    }
}
#[cfg(test)]
#[test]
fn a_typeface_is_listed_by_its_own_name() {
    let name = font_title(fallback());
    assert!(!name.is_empty() && !name.ends_with(".ttc"), "{name}");
    assert_eq!(fonts_by_title().len(), fonts().count());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawing_missing_font_preserves_original() {
        let v = Values::from([
            ("font".into(), Value::Text("ない書体.ttf".into())),
            ("text".into(), Value::Text("潮風".into())),
            ("size".into(), Value::Number(32.)),
        ]);
        let mut image = image::RgbaImage::new(96, 64);
        letters(&mut image, &v);
        assert_eq!(text(&v, "text"), "潮風");
        assert_eq!(text(&v, "font"), "ない書体.ttf");
        if !fallback().is_empty()
            && faces()
                .get(fallback())
                .and_then(Face::font)
                .is_some_and(|f| f.charmap().map('潮').is_some())
        {
            assert!(image.pixels().any(|p| p[3] > 0));
        }
    }
    #[test]
    fn photos_and_letters_turn_and_stretch_about_their_center() {
        let src = image::RgbaImage::from_pixel(8, 4, image::Rgba([200, 20, 10, 255]));
        let shape = |v: &[(&str, f64)]| {
            let mut values = Values::from([
                ("position.x".into(), Value::Number(12.)),
                ("position.y".into(), Value::Number(14.)),
            ]);
            values.extend(v.iter().map(|&(k, x)| (k.into(), Value::Number(x))));
            let mut photo_out = image::RgbaImage::new(32, 32);
            photo(&mut photo_out, &src, &values);
            // 文字は、組み終えた絵から同じ形になる。
            let mut text_out = image::RgbaImage::new(32, 32);
            image::imageops::overlay(&mut text_out, &src, 12, 14);
            pose(&mut text_out, &values);
            assert_eq!(ink_bounds(&photo_out), ink_bounds(&text_out));
            ink_bounds(&photo_out)
        };
        assert_eq!(shape(&[]), Some([12, 14, 20, 18]));
        assert_eq!(shape(&[("scale.x", 2.)]), Some([8, 14, 24, 18]));
        assert_eq!(shape(&[("scale.y", 0.5)]), Some([12, 15, 20, 17]));
        assert_eq!(shape(&[("rotation", 90.)]), Some([14, 12, 18, 20]));
        assert_eq!(shape(&[("scale.x", 0.)]), None);
    }
    #[test]
    fn drawing_portrait() {
        let v = Values::from([
            ("pin_base".into(), Value::Vec2([800., 400.])),
            ("pin".into(), Value::Vec2([1., 0.5])),
            ("position.x".into(), Value::Number(730.)),
            ("position.y".into(), Value::Number(210.)),
        ]);
        assert_eq!(origin(&v, (400, 800)), [330., 410.]);
    }
    #[test]
    fn drawing_crop() {
        let mut src = image::RgbaImage::new(2, 1);
        src.put_pixel(1, 0, image::Rgba([200, 20, 10, 255]));
        let mut out = image::RgbaImage::new(1, 1);
        let v = Values::from([
            ("crop".into(), Value::Points(vec![[0.5, 0.], [1., 1.]])),
            ("width".into(), Value::Number(1.)),
            ("lightness".into(), Value::Number(10.)),
        ]);
        photo(&mut out, &src, &v);
        assert_eq!(out.get_pixel(0, 0).0, [210, 30, 20, 255]);
        assert_eq!(src.get_pixel(1, 0)[0], 200);
    }
}

#[test]
fn placed_picture_keeps_edge_colour_and_every_pixel_when_scaled() {
    let place = |src: &image::RgbaImage, w: f64, h: f64| {
        let mut out = image::RgbaImage::new(64, 64);
        let v = Values::from([
            ("width".to_string(), Value::Number(w)),
            ("height".to_string(), Value::Number(h)),
            ("position.x".to_string(), Value::Number(0.)),
            ("position.y".to_string(), Value::Number(0.)),
        ]);
        photo(&mut out, src, &v);
        out
    };
    // 透明な地に置いた赤い点を広げても、縁が黒くならない。
    let mut dot = image::RgbaImage::new(8, 8);
    dot.put_pixel(4, 4, image::Rgba([200, 40, 20, 255]));
    let big = place(&dot, 64., 64.);
    assert!(big.pixels().any(|p| (1..255).contains(&p[3])));
    assert!(big.pixels().all(|p| p[3] == 0 || p.0[..3] == [200, 40, 20]));
    // 縦縞を小さく置いても、縞の片方だけにならない。
    let stripes = image::RgbaImage::from_fn(512, 512, |x, _| {
        image::Rgba([if x % 8 == 0 { 240 } else { 0 }, 0, 0, 255])
    });
    let small = place(&stripes, 64., 64.);
    assert!(
        small
            .pixels()
            .all(|p| p[0].abs_diff(30) <= 2 && p[3] == 255)
    );
}
