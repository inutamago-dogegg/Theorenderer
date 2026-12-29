//! SVG は作品に取り込んだバイト列と、アプリから渡された書体だけで開く。
pub use resvg::tiny_skia as sk;
use resvg::usvg::{self, Node, Paint, roxmltree};
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub const TOO_LARGE: &str = "SVGを4 MiB以下にしてください。";
const INVALID: &str = "SVGを開けません。形と寸法を確認してください。";
const COMPLEX: &str = "SVGの形や点が多すぎます。";
const EXTERNAL: &str = "SVGに外部の読み込み先があります。画像を埋め込んでください。";
const SIZE: &str = "SVGは一辺8192 px、全体で1600万画素までです。";

pub struct Typeface(pub Option<(std::sync::Arc<[u8]>, u32)>);
/// 書体に無い字を覚え、欠けたまま黙って置かない。
struct Letters<'a> {
    font: &'a Typeface,
    missing: AtomicBool,
}
impl usvg::FontResolver for Letters<'_> {
    fn select_font(&self, _: &usvg::Font) -> Option<usvg::FontKey> {
        self.font.0.as_ref().map(|_| usvg::FontKey(0))
    }
    fn select_fallback(
        &self,
        _: char,
        _: &usvg::Font,
        _: &[usvg::FontKey],
    ) -> Option<usvg::FontKey> {
        self.missing.store(true, Ordering::Relaxed);
        None
    }
    fn load(&self, _: usvg::FontKey) -> Option<usvg::FontData> {
        let (data, index) = self.font.0.as_ref()?;
        Some(usvg::FontData::new(data.clone(), *index))
    }
}
pub struct Picture {
    tree: usvg::Tree,
    pub size: (u32, u32),
    pub shapes: Result<Vec<Shape>, &'static str>,
    /// 書体に無い字が欠けている。
    pub missing: bool,
}
pub struct Shape {
    pub path: sk::Path,
    pub fill: Option<[u8; 4]>,
    pub even_odd: bool,
    pub ink: [u8; 4],
    pub stroke: sk::Stroke,
}
fn fits(w: u32, h: u32) -> bool {
    (1..=8192).contains(&w) && (1..=8192).contains(&h) && u64::from(w) * u64::from(h) <= 16_000_000
}
impl Picture {
    /// 配置時の文字の輪郭を作品に持たせ、別の環境でも同じ字で描き直す。
    pub fn outlined_text(&self) -> Result<Option<String>, &'static str> {
        if !matches!(self.shapes, Err("文字")) {
            return Ok(None);
        }
        let xml = self.tree.to_string(&usvg::WriteOptions::default());
        let outlined = read(xml.as_bytes(), &Typeface(None))?;
        if outlined.size != self.size || outlined.tree.has_text_nodes() {
            return Err("SVGの文字を輪郭にできません。");
        }
        Ok(Some(xml))
    }
    pub fn draw(&self, w: u32, h: u32) -> Option<Vec<u8>> {
        if !fits(w, h) {
            return None;
        }
        let mut pix = sk::Pixmap::new(w, h)?;
        let size = self.tree.size();
        resvg::render(
            &self.tree,
            sk::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()),
            &mut pix.as_mut(),
        );
        Some(pix.take_demultiplied())
    }
}
fn check_css(value: &str) -> Result<(), &'static str> {
    let css = value.to_ascii_lowercase();
    if css.contains("@import")
        || css.split("url(").skip(1).any(|v| {
            !v.trim_start()
                .trim_start_matches(['\'', '"'])
                .starts_with('#')
        })
    {
        return Err(EXTERNAL);
    }
    Ok(())
}
pub fn read(source: impl Read, font: &Typeface) -> Result<Picture, &'static str> {
    let mut bytes = Vec::new();
    source
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(TOO_LARGE);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| INVALID)?;
    let doc = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 24000,
            ..Default::default()
        },
    )
    .map_err(|_| INVALID)?;
    if !doc.root_element().has_tag_name("svg") {
        return Err(INVALID);
    }
    let mut has_text = false;
    let mut numbers = 0;
    let mut letters = 0;
    let mut uses = Vec::new();
    let mut ids = std::collections::HashMap::new();
    for (i, node) in doc.descendants().filter(|n| n.is_element()).enumerate() {
        if i >= 8192 || node.ancestors().count() > 64 {
            return Err(COMPLEX);
        }
        let tag = node.tag_name().name();
        if tag == "path"
            && let Some(data) = node.attribute("d")
        {
            let d = data.trim();
            if !d.is_empty()
                && (!d.starts_with(['M', 'm'])
                    || d.bytes().any(|c| {
                        !c.is_ascii_whitespace()
                            && !c.is_ascii_digit()
                            && !b"MLHVCSQTAZmlhvcsqtazEe.+-,".contains(&c)
                    }))
            {
                return Err(INVALID);
            }
        }
        if let Some(id) = node.attribute("id") {
            ids.insert(id, node);
        }
        if matches!(tag, "text" | "tspan" | "textPath") {
            letters += node
                .children()
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .map(str::len)
                .sum::<usize>();
            if letters > 16384 {
                return Err(COMPLEX);
            }
        }
        match tag {
            "text" => has_text = true,
            "style" => {
                for n in node.children().filter(|n| n.is_text()) {
                    check_css(n.text().unwrap_or_default())?
                }
            }
            "script" | "foreignObject" => return Err("SVGに読み込めない内容があります。"),
            _ => {}
        }
        for a in node.attributes() {
            let v = a.value().trim();
            if a.name() == "href" {
                if tag == "use" {
                    uses.push(v.strip_prefix('#').ok_or(EXTERNAL)?);
                }
                if !(v.starts_with('#')
                    || matches!(tag, "image" | "feImage") && v.starts_with("data:"))
                {
                    return Err(EXTERNAL);
                }
            } else {
                check_css(v)?;
                if matches!(a.name(), "d" | "points") {
                    numbers += v
                        .split(|c: char| !c.is_ascii_digit())
                        .filter(|s| !s.is_empty())
                        .count();
                    if numbers > 200_000 {
                        return Err(COMPLEX);
                    }
                }
            }
        }
    }
    // 展開してからでは、短い定義の繰り返しで先にメモリを使い切ってしまう。
    let mut remaining = 8192usize;
    let mut expanded_bytes = 0;
    while let Some(id) = uses.pop() {
        let linked = ids.get(id).ok_or(INVALID)?;
        expanded_bytes += linked.range().len();
        if expanded_bytes > MAX_BYTES as usize {
            return Err(COMPLEX);
        }
        for child in linked.descendants().filter(|n| n.is_element()) {
            remaining = remaining.checked_sub(1).ok_or(COMPLEX)?;
            if child.has_tag_name("use") {
                for attr in child.attributes().filter(|a| a.name() == "href") {
                    uses.push(attr.value().trim().strip_prefix('#').ok_or(EXTERNAL)?);
                }
            }
        }
    }
    if has_text && font.0.is_none() {
        return Err("SVGの文字に使う書体が見つかりません。");
    }
    let bad = AtomicBool::new(false);
    let pixels = AtomicU64::new(0);
    let letters = Letters {
        font,
        missing: Default::default(),
    };
    let resolvers = usvg::Resolvers {
        font: &letters,
        image_href: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _, _| {
                bad.store(true, Ordering::Relaxed);
                None
            }),
            resolve_data: Box::new(|_, data, _, _| {
                // 入れ子のSVGには別の読み込み先や圧縮データを持ち込ませない。
                let decode = || {
                    let kind = image::guess_format(&data).ok()?;
                    let (w, h) = image::ImageReader::with_format(
                        std::io::Cursor::new(data.as_slice()),
                        kind,
                    )
                    .into_dimensions()
                    .ok()?;
                    let count = u64::from(w) * u64::from(h);
                    if !fits(w, h)
                        || pixels.fetch_add(count, Ordering::Relaxed) + count > 16_000_000
                    {
                        return None;
                    }
                    let image = match kind {
                        image::ImageFormat::Png => usvg::ImageKind::PNG,
                        image::ImageFormat::Jpeg => usvg::ImageKind::JPEG,
                        image::ImageFormat::Gif => usvg::ImageKind::GIF,
                        image::ImageFormat::WebP => usvg::ImageKind::WEBP,
                        _ => return None,
                    };
                    image::load_from_memory_with_format(&data, kind).ok()?;
                    Some(image(data))
                };
                let result = decode();
                if result.is_none() {
                    bad.store(true, Ordering::Relaxed)
                }
                result
            }),
        },
    };
    let tree = usvg::Tree::from_xmltree(
        &doc,
        &usvg::Options {
            max_depth: 64,
            ..Default::default()
        },
        &resolvers,
    )
    .map_err(|_| INVALID)?;
    if bad.load(Ordering::Relaxed) {
        return Err("SVGの埋め込み画像を開けません。");
    }
    let size = (
        tree.size().width().ceil() as u32,
        tree.size().height().ceil() as u32,
    );
    if !fits(size.0, size.1) {
        return Err(SIZE);
    }
    if tree.root().children().is_empty() {
        return Err(INVALID);
    }
    let mut budget = Budget {
        nodes: 8192,
        points: 32768,
    };
    budget.check(tree.root(), 0)?;
    let mut paths = Vec::new();
    let shapes = if has_text {
        Err("文字")
    } else {
        collect(tree.root(), 1., tree.size(), &mut paths).map(|_| paths)
    };
    if matches!(&shapes,Ok(v) if v.is_empty()) {
        return Err(INVALID);
    }
    let missing = letters.missing.load(Ordering::Relaxed);
    Ok(Picture {
        tree,
        size,
        shapes,
        missing,
    })
}
struct Budget {
    nodes: usize,
    points: usize,
}
impl Budget {
    fn check(&mut self, g: &usvg::Group, depth: u32) -> Result<(), &'static str> {
        if depth > 64 {
            return Err(COMPLEX);
        }
        for n in g.children() {
            self.nodes = self.nodes.checked_sub(1).ok_or(COMPLEX)?;
            match n {
                Node::Group(child) => self.check(child, depth + 1)?,
                Node::Path(p) => {
                    self.points = self
                        .points
                        .checked_sub(p.data().points().len())
                        .ok_or(COMPLEX)?
                }
                _ => {}
            }
            let mut result = Ok(());
            n.subroots(|root| {
                if result.is_ok() {
                    result = self.check(root, depth + 1)
                }
            });
            result?;
        }
        Ok(())
    }
}
fn color(p: &Paint, alpha: f32) -> Result<[u8; 4], &'static str> {
    let Paint::Color(c) = p else {
        return Err("グラデーションや模様");
    };
    Ok([c.red, c.green, c.blue, (alpha * 255.).round() as u8])
}
fn collect(
    g: &usvg::Group,
    opacity: f32,
    size: usvg::Size,
    out: &mut Vec<Shape>,
) -> Result<(), &'static str> {
    if g.clip_path().is_some() || g.mask().is_some() {
        return Err("切り抜き");
    }
    if !g.filters().is_empty() || g.blend_mode() != usvg::BlendMode::Normal || g.isolate() {
        return Err("重ね方や効果");
    }
    let alpha = opacity * g.opacity().get();
    if alpha != 1. && g.children().len() > 1 {
        return Err("重なった形の不透明度");
    }
    for n in g.children() {
        let p = match n {
            Node::Group(child) => {
                collect(child, alpha, size, out)?;
                continue;
            }
            Node::Text(_) => return Err("文字"),
            Node::Image(_) => return Err("埋め込み画像"),
            Node::Path(p) => p,
        };
        if !p.rendering_mode().use_shape_antialiasing() {
            return Err("輪郭の描き方");
        }
        if !p.is_visible() {
            continue;
        }
        if let Some(b) = p.abs_stroke_bounding_box()
            && (b.left() < 0.
                || b.top() < 0.
                || b.right() > size.width()
                || b.bottom() > size.height())
        {
            return Err("枠での切り抜き");
        }
        if p.stroke().is_some()
            && p.fill().is_some()
            && (alpha != 1. || p.paint_order() != usvg::PaintOrder::FillAndStroke)
        {
            return Err("塗りと線の重なり");
        }
        let t = p.abs_transform();
        let path = p.data().clone().transform(t).ok_or("形の変換")?;
        let fill = p
            .fill()
            .map(|f| color(f.paint(), alpha * f.opacity().get()))
            .transpose()?;
        let even_odd = p
            .fill()
            .is_some_and(|f| f.rule() == usvg::FillRule::EvenOdd);
        let mut stroke = sk::Stroke::default();
        let mut ink = [0; 4];
        if let Some(s) = p.stroke() {
            let scale = t.sx.hypot(t.ky);
            if (scale - t.sy.hypot(t.kx)).abs() > scale * 1e-5
                || (t.sx * t.kx + t.ky * t.sy).abs() > scale * scale * 1e-5
            {
                return Err("線幅の変形");
            }
            if s.dasharray().is_some() {
                return Err("破線");
            }
            stroke = s.to_tiny_skia();
            stroke.width *= scale;
            ink = color(s.paint(), alpha * s.opacity().get())?;
        }
        out.push(Shape {
            path,
            fill,
            even_odd,
            ink,
            stroke,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_pixel_is_visible_when_enlarged_without_the_source_file() {
        use image::ImageEncoder;
        use std::fmt::Write;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[34, 140, 212, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let mut data = String::new();
        for b in png {
            write!(data, "%{b:02X}").unwrap()
        }
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><image width="8" height="8" href="data:image/png,{data}"/></svg>"#
        );
        let pic = read(xml.as_bytes(), &Typeface(None)).unwrap();
        assert!(pic.shapes.is_err());
        let rgba = pic.draw(32, 32).unwrap();
        assert_eq!(rgba.as_chunks::<4>().0[16 * 32 + 16], [34, 140, 212, 255]);
    }
    #[test]
    fn reject_linked_art_before_rendering_any_of_the_logo() {
        for body in [
            r#"<style>@import 'theme.css';</style>"#,
            r#"<use href="https://example.invalid/other.svg#shape"/>"#,
            r#"<image href="file:other.png"/>"#,
            r#"<rect style="fill:url(other.svg#paint)"/>"#,
        ] {
            let xml = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle r="5"/>{body}</svg>"#
            );
            assert!(matches!(
                read(xml.as_bytes(), &Typeface(None)),
                Err(EXTERNAL)
            ));
        }
    }
    #[test]
    fn oversized_or_broken_art_cannot_replace_the_drawing() {
        for body in [
            "<path",
            "<path d='broken'/>",
            &format!("{}{}", "<g>".repeat(70), "</g>".repeat(70)),
            &"<rect width='1' height='1'/>".repeat(8200),
            &format!("<path d='M0 0 {}'/>", "L1 2 L2 1 ".repeat(16500)),
        ] {
            let xml = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle r="5"/>{body}</svg>"#
            );
            assert!(read(xml.as_bytes(), &Typeface(None)).is_err());
        }
        assert!(read(br#"<svg xmlns="http://www.w3.org/2000/svg" width="9000" height="2"><rect width="2" height="2"/></svg>"#.as_slice(),&Typeface(None)).is_err());
    }
}
