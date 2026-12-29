use super::*;
use theo_core::{
    Id,
    drawing::{Cap, Contour, Join},
};
use theo_media::svg::{self as media, sk};

fn font() -> &'static media::Typeface {
    static FONT: std::sync::OnceLock<media::Typeface> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let fonts = render::fonts::system();
        let face = fonts
            .families
            .get(&FontFamily::Proportional)
            .and_then(|names| names.first())
            .and_then(|key| fonts.font_data.get(key));
        media::Typeface(face.map(|f| (Arc::from(f.bytes()), f.index)))
    })
}
pub(super) fn register() {
    let _ = geo::CONTOUR_PAINTER.set(paint);
    let _ = render::lettering::VECTOR_IMAGE.set(|file, target| {
        let pic = read(file).ok()?;
        let (w, h) = target.unwrap_or(pic.size);
        let scale = (8192. / w.max(h) as f64)
            .min((16_000_000. / (w as f64 * h as f64)).sqrt())
            .min(1.);
        let [w, h] = [w, h].map(|v| ((v as f64 * scale).floor() as u32).max(1));
        image::RgbaImage::from_raw(w, h, pic.draw(w, h)?)
    });
}
fn read(file: &storage::AssetFile) -> Result<media::Picture, String> {
    if file.bytes() > media::MAX_BYTES {
        return Err(media::TOO_LARGE.into());
    }
    media::read(
        file.open_verified().map_err(|_| "SVGを開けません。")?,
        font(),
    )
    .map_err(str::to_owned)
}
pub(super) fn import(d: &mut Doc, path: PathBuf, anchor: Id) {
    if path.metadata().is_ok_and(|m| m.len() > media::MAX_BYTES) {
        d.error = media::TOO_LARGE.into();
        return;
    }
    let (tx, ready) = std::sync::mpsc::channel();
    let root = d.path.clone();
    d.enqueue(
        &format!("「{}」の取り込み", incoming::file_name(&path)),
        Some(jobs::Import::Svg(anchor, ready)),
        move |progress| {
            use std::io::Read;
            let mut bytes = Vec::new();
            let file = std::fs::File::open(&path)
                .map_err(|_| "ファイルを読めません。場所を確認してください。")?;
            file.take(media::MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "ファイルを読めません。場所を確認してください。")?;
            let pic = media::read(bytes.as_slice(), font())?;
            let outlines = pic.outlined_text()?;
            if pic.shapes.is_err() && pic.draw(pic.size.0, pic.size.1).is_none() {
                return Err("SVGを描けません。".into());
            }
            if progress.cancelled() {
                return Err("中止".into());
            }
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let mut ops = vec![store(&root, &bytes, name)?];
            if let Some(xml) = outlines {
                ops.push(store(&root, xml.as_bytes(), "文字の輪郭.svg".into())?)
            }
            tx.send(pic).map_err(|_| "中止")?;
            Ok(ops)
        },
    );
}

// 調べた内容そのものを保存する。元のファイルの差し替えには影響されない。
fn store(root: &std::path::Path, bytes: &[u8], name: String) -> Result<Op, String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = root.join(format!(
        ".svg-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let item = theo_core::Item::new(Id(Kind::Asset, 1), None)
        .with("type", Value::Choice("image".into()))
        .with("name", Value::Text(name));
    let mut file = std::fs::File::create_new(&path).map_err(|_| "SVGを保存できません。")?;
    let written = file.write_all(bytes);
    drop(file);
    let result = written.and_then(|()| storage::import_asset(root, &path, item)?.finish());
    let _ = std::fs::remove_file(path);
    result.map_err(|_| "SVGを保存できません。".into())
}
pub(in crate::ui) fn place_svg(d: &mut Doc, anchor: Id, mut ops: Vec<Op>, pic: media::Picture) {
    let id = d.editor.project().next_id(Kind::Asset);
    let mut image = id;
    for (i, op) in ops.iter_mut().enumerate() {
        let Op::Imported(item, _) = op else { return };
        image = Id(Kind::Asset, id.1 + i as u64);
        item.id = image;
    }
    let shapes = match pic.shapes {
        Ok(v) => v,
        Err(reason) => {
            let revision = d.editor.project().revision;
            super::place_photo_asset(d, anchor, ops, image, pic.size, Some(id));
            if revision != d.editor.project().revision {
                d.state.drawing.svg_notice = Some((
                    std::time::Instant::now(),
                    if pic.missing {
                        "書体にない字が欠けています。元のソフトで文字を輪郭に変えてください。"
                            .into()
                    } else {
                        format!("{reason}を含むため、一枚の絵にしました。")
                    },
                ));
            }
            return;
        }
    };
    let p = d.editor.project();
    let Some(index) = p.layers().iter().position(|l| l.uid() == anchor) else {
        d.error = "置き先のレイヤーを選び直してください。".into();
        return;
    };
    let stage = p.layers()[index].stage;
    let background = stage != p.selected_stage();
    let selected = p.workspace.selected;
    let (w, h) = p.stage_size(stage);
    let (sw, sh) = pic.size;
    let scale = (w as f64 / sw as f64).min(h as f64 / sh as f64).min(1.);
    let offset = [
        (w as f64 - sw as f64 * scale) / 2.,
        (h as f64 - sh as f64 * scale) / 2.,
    ];
    let mut lines = vec![];
    for (i, s) in shapes.into_iter().enumerate() {
        append(&mut lines, s, i as u64 + 1, scale, offset);
    }
    if lines.is_empty() {
        d.error = "SVGに置ける形がありません。".into();
        return;
    }
    let mut layer = Layer::screen(
        p.next_id(Kind::Layer).1,
        stage,
        super::lettering::file_title(&ops).unwrap_or_else(|| "線と形".into()),
        Content::Vector(lines),
    );
    layer
        .values
        .insert("svg_source".into(), Value::Ref(Some(id)));
    let placed = layer.uid();
    ops.extend(p.drawing_ops(layer, index + 1));
    d.apply_ops(ops);
    if d.editor.project().layer(placed).is_ok() {
        if d.editor.project().layer(anchor).is_err() {
            d.replace_photo_anchor(anchor, placed)
        }
        if background {
            d.editor.workspace().selected = selected
        } else {
            d.draw_tool("選択")
        }
    }
}

fn append(lines: &mut Vec<Line>, shape: media::Shape, group: u64, scale: f64, offset: geo::XY) {
    use sk::PathSegment::*;
    let xy = |p: sk::Point| geo::add(offset, [p.x as f64 * scale, p.y as f64 * scale]);
    let stroke = shape.stroke;
    let width = stroke.width as f64 * scale;
    let contour = Contour {
        group,
        even_odd: shape.even_odd,
        miter_limit: stroke.miter_limit,
        cap: match stroke.line_cap {
            sk::LineCap::Butt => Cap::Butt,
            sk::LineCap::Round => Cap::Round,
            sk::LineCap::Square => Cap::Square,
        },
        join: match stroke.line_join {
            sk::LineJoin::Miter => Join::Miter,
            sk::LineJoin::MiterClip => Join::MiterClip,
            sk::LineJoin::Round => Join::Round,
            sk::LineJoin::Bevel => Join::Bevel,
        },
    };
    for seg in shape.path.segments() {
        match seg {
            MoveTo(p) => lines.push(Line {
                id: lines.len() as u64 + 1,
                points: vec![geo::point(xy(p), width)],
                closed: false,
                style: geo::Style {
                    contour: Some(contour.clone()),
                    ..Default::default()
                },
                fill: shape.fill,
                ink: Ink {
                    version: 1,
                    tip: "round".into(),
                    image: None,
                    color: shape.ink,
                    spacing: 1.,
                    pressure: vec![],
                    scatter: 0.,
                    mix: 0.,
                    seed: 0,
                },
            }),
            Close => {
                let l = lines.last_mut().unwrap();
                l.closed = true;
                if l.points.len() > 1 && l.points[0].xy == l.points.last().unwrap().xy {
                    let end = l.points.pop().unwrap();
                    l.points[0].handles[0] = end.handles[0];
                }
            }
            _ => {
                let line = lines.last_mut().unwrap();
                let prev = line.points.last_mut().unwrap();
                let (end, a, b) = match seg {
                    LineTo(p) => (xy(p), prev.xy, xy(p)),
                    CubicTo(a, b, p) => (xy(p), xy(a), xy(b)),
                    QuadTo(c, p) => {
                        let handle =
                            |v: geo::XY| geo::add(v, geo::sub(xy(c), v).map(|x| x * 2. / 3.));
                        (xy(p), handle(prev.xy), handle(xy(p)))
                    }
                    _ => unreachable!(),
                };
                prev.handles[1] = geo::sub(a, prev.xy);
                let mut next = geo::point(end, width);
                next.handles[0] = geo::sub(b, end);
                line.points.push(next);
            }
        }
    }
}

// 再描画には編集後の点を使う。同じ塗りの内周と外周だけを合わせる。
fn paint(lines: &[Line], w: u32, h: u32, offset: geo::XY) -> Option<Vec<u8>> {
    let mut pix = sk::Pixmap::new(w, h)?;
    let t = sk::Transform::from_translate(offset[0] as f32, offset[1] as f32);
    let mut brush = sk::Paint::default();
    for group in lines.chunk_by(|a, b| {
        // 片方の線の色や幅だけを変えても、穴は同じ塗りの中に残す。
        a.style.contour == b.style.contour && a.fill == b.fill
    }) {
        let l = &group[0];
        let style = l.style.contour.as_ref()?;
        if let (Some(path), Some([r, g, b, a])) = (outline(group), l.fill) {
            brush.set_color_rgba8(r, g, b, a);
            let rule = if style.even_odd {
                sk::FillRule::EvenOdd
            } else {
                sk::FillRule::Winding
            };
            pix.fill_path(&path, &brush, rule, t, None);
        }
        for same in group
            .chunk_by(|a, b| a.ink.color == b.ink.color && a.points[0].width == b.points[0].width)
        {
            let l = &same[0];
            let [r, g, b, a] = l.ink.color;
            if a == 0 || l.points[0].width <= 0. {
                continue;
            }
            let Some(path) = outline(same) else { continue };
            brush.set_color_rgba8(r, g, b, a);
            let stroke = sk::Stroke {
                width: l.points[0].width as f32,
                miter_limit: style.miter_limit,
                line_cap: match style.cap {
                    Cap::Butt => sk::LineCap::Butt,
                    Cap::Round => sk::LineCap::Round,
                    Cap::Square => sk::LineCap::Square,
                },
                line_join: match style.join {
                    Join::Miter => sk::LineJoin::Miter,
                    Join::MiterClip => sk::LineJoin::MiterClip,
                    Join::Round => sk::LineJoin::Round,
                    Join::Bevel => sk::LineJoin::Bevel,
                },
                dash: None,
            };
            pix.stroke_path(&path, &brush, &stroke, t, None);
        }
    }
    Some(pix.take_demultiplied())
}
fn outline(lines: &[Line]) -> Option<sk::Path> {
    let mut path = sk::PathBuilder::new();
    for line in lines {
        let first = &line.points[0];
        path.move_to(first.xy[0] as f32, first.xy[1] as f32);
        for (a, b) in line.points.iter().zip(
            line.points
                .iter()
                .skip(1)
                .chain(line.closed.then_some(first)),
        ) {
            let [x, y] = b.xy.map(|n| n as f32);
            if a.handles[1] == [0.; 2] && b.handles[0] == [0.; 2] {
                path.line_to(x, y)
            } else {
                let [ax, ay] = geo::add(a.xy, a.handles[1]).map(|n| n as f32);
                let [bx, by] = geo::add(b.xy, b.handles[0]).map(|n| n as f32);
                path.cubic_to(ax, ay, bx, by, x, y)
            }
        }
        if line.closed {
            path.close()
        }
    }
    path.finish()
}
