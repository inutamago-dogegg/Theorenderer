use super::*;
use read_fonts::{
    TableProvider,
    tables::gsub::{SingleSubst, SubstitutionSubtables},
    types::{GlyphId, Tag},
};
use theo_core::typography::{Latin, Settings, characters};
mod arrangement;
pub(super) use arrangement::arranged;
pub use arrangement::letter_positions;

fn vertical_id(face: &FontRef<'_>, id: GlyphId) -> Option<GlyphId> {
    let table = face.gsub().ok()?;
    let features = table.feature_list().ok()?;
    let lookups = table.lookup_list().ok()?;
    for tag in [Tag::new(b"vrt2"), Tag::new(b"vert")] {
        for record in features
            .feature_records()
            .iter()
            .take(1024)
            .filter(|r| r.feature_tag() == tag)
            .take(8)
        {
            let feature = record.feature(features.offset_data()).ok()?;
            for index in feature.lookup_list_indices().iter().take(32) {
                let lookup = lookups.lookups().get(index.get() as usize).ok()?;
                let SubstitutionSubtables::Single(subtables) = lookup.subtables().ok()? else {
                    continue;
                };
                for sub in subtables.iter().take(64).flatten() {
                    let replacement = match sub {
                        SingleSubst::Format1(t) if t.coverage().ok()?.get(id).is_some() => {
                            GlyphId::new(
                                (id.to_u32() as u16).wrapping_add_signed(t.delta_glyph_id()) as u32,
                            )
                        }
                        SingleSubst::Format2(t) => {
                            let Some(i) = t.coverage().ok()?.get(id) else {
                                continue;
                            };
                            t.substitute_glyph_ids().get(i as usize)?.get().into()
                        }
                        _ => continue,
                    };
                    if replacement != id && replacement.to_u32() != 0 {
                        return Some(replacement);
                    }
                }
            }
        }
    }
    None
}

const OPEN: &str = "「『（［【〈《〔｛([{“‘";
const CLOSE: &str = "」』）］】〉》〕｝)]}”’";
const DOT: &str = "、。，．";
const SMALL: &str = "ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶ";
fn forbidden(a: char, b: char) -> bool {
    OPEN.contains(a)
        || CLOSE.contains(b)
        || DOT.contains(b)
        || SMALL.contains(b)
        || "！？!?：；・ー々ゝゞヽヾ,.:;".contains(b)
        || (a == b && "…‥―".contains(a))
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Pose {
    turn: bool,
    dx: f32,
    dy: f32,
}
fn fallback_pose(c: char, latin: Latin) -> Pose {
    if DOT.contains(c) {
        return Pose {
            turn: false,
            dx: 0.56,
            dy: -0.56,
        };
    }
    if SMALL.contains(c) {
        return Pose {
            turn: false,
            dx: 0.1,
            dy: -0.1,
        };
    }
    Pose {
        turn: OPEN.contains(c)
            || CLOSE.contains(c)
            || "ー…‥―〜～—".contains(c)
            || (c.is_ascii_alphanumeric() && latin == Latin::Sideways),
        ..Pose::default()
    }
}

struct Cell<'a> {
    index: usize,
    ch: char,
    value: &'a str,
    font: &'a str,
    glyph: Glyph,
    advance: f32,
    shift: f32,
    pair: bool,
}
fn cells<'a>(v: &'a Values, s: &'a Settings) -> Vec<Cell<'a>> {
    let mut cells = vec![];
    for (index, value) in characters(s.text()).enumerate() {
        let mut font = text(v, "font");
        let mut glyph = Glyph {
            p: [0.; 2],
            size: num(v, "size", 58.).clamp(2., 2048.) as f32,
            ink: color(v, "color"),
            bold: flag(v, "bold"),
        };
        let mut tracking = num(v, "tracking", 0.) as f32;
        let mut shift = num(v, "shift", 0.) as f32;
        for span in s.spans.iter().filter(|x| x.range.contains(&index)) {
            let st = &span.style;
            font = st.font.as_deref().unwrap_or(font);
            glyph.size = st.size.unwrap_or(glyph.size);
            glyph.bold = st.bold.unwrap_or(glyph.bold);
            glyph.ink = st.color.unwrap_or(glyph.ink);
            tracking = st.tracking.unwrap_or(tracking);
            shift = st.shift.unwrap_or(shift);
        }
        let ch = value.chars().next().unwrap_or_default();
        cells.push(Cell {
            index,
            ch,
            value,
            font,
            glyph,
            advance: (glyph.size + tracking).max(1.),
            shift,
            pair: false,
        });
    }
    if flag(v, "vertical") && s.latin == Latin::Pair {
        let mut i = 0;
        while i < cells.len() {
            if !cells[i].ch.is_ascii_digit() {
                i += 1;
                continue;
            }
            let start = i;
            while i < cells.len() && cells[i].ch.is_ascii_digit() {
                i += 1
            }
            if i - start == 2 {
                cells[start].pair = true;
                cells[start].advance = cells[start].advance.max(cells[start + 1].advance);
                cells[start + 1].advance = 0.;
            }
        }
    }
    for i in 1..cells.len() {
        let (a, b) = (cells[i - 1].ch, cells[i].ch);
        if (CLOSE.contains(a) || DOT.contains(a) || OPEN.contains(a))
            && (OPEN.contains(b) || CLOSE.contains(b) || DOT.contains(b))
            && !forbidden_pair_open_close(a, b)
        {
            let prev = &mut cells[i - 1];
            prev.advance = (prev.advance - prev.glyph.size * 0.5).max(1.);
        }
    }
    cells
}
fn forbidden_pair_open_close(a: char, b: char) -> bool {
    OPEN.contains(a) && !OPEN.contains(b)
}

fn line_end(line: &[Cell<'_>], wrap: u32) -> usize {
    if wrap == 0 {
        return line.len();
    }
    let mut last = 0;
    let mut width = 0.;
    for (i, c) in line.iter().enumerate() {
        if i > 0 && !line[i - 1].pair && !forbidden(line[i - 1].ch, c.ch) {
            last = i
        }
        width += c.advance;
        if width > wrap as f32 && last != 0 {
            return last;
        }
    }
    line.len()
}

struct Painter {
    rotated: bool,
    dims: (u32, u32),
    vertical: bool,
    latin: Latin,
    shapes: Vec<(Path, Glyph)>,
    edges: usize,
}
impl Painter {
    fn add(&mut self, c: char, font: &str, mut g: Glyph, pair: bool) {
        if self.edges >= 2_000_000
            || self.shapes.len() >= 8192
            || g.p[0] < -2. * g.size - 64.
            || g.p[1] < -2. * g.size - 64.
            || g.p[0] > self.dims.0 as f32 + 64.
            || g.p[1] > self.dims.1 as f32 + 64.
        {
            return;
        }
        for name in [font, fallback()] {
            let Some(face) = faces().get(name).and_then(Face::font) else {
                continue;
            };
            let Some(id) = face.charmap().map(c) else {
                continue;
            };
            let vertical = self.vertical && !pair;
            let alt = if vertical && !c.is_ascii_alphanumeric() {
                vertical_id(&face, id)
            } else {
                None
            };
            let pose = if vertical && alt.is_none() {
                fallback_pose(c, self.latin)
            } else {
                Pose::default()
            };
            let Some(shape) = face.outline_glyphs().get(alt.unwrap_or(id)) else {
                continue;
            };
            let mut path = Path {
                keep_horizontal: pose.turn || self.rotated,
                ..Path::default()
            };
            if shape.draw(Size::new(g.size), &mut path).is_err() {
                continue;
            }
            let size = g.size;
            g.p[0] += pose.dx * size;
            g.p[1] += pose.dy * size;
            if pose.turn || pair || (vertical && c.is_ascii_alphanumeric()) {
                let width = face
                    .glyph_metrics(Size::new(size), skrifa::instance::LocationRef::default())
                    .advance_width(id)
                    .unwrap_or(size * 0.5);
                let slot = if pair { size * 0.5 } else { size };
                let scale = (slot / width.max(1.)).min(1.);
                for (a, b) in &mut path.edges {
                    for point in [a, b] {
                        let [x, y] = *point;
                        let u = (x - width * 0.5) * scale + slot * 0.5;
                        *point = if pose.turn {
                            [size * 0.14 + y, size * 0.86 - u]
                        } else {
                            [u, y]
                        };
                    }
                }
            }
            self.edges += path.edges.len();
            self.shapes.push((path, g));
            break;
        }
    }
}
pub(super) fn compose(v: &Values, dims: (u32, u32), s: &Settings) -> Vec<(Path, Glyph)> {
    layout(v, dims, s, None)
}

pub fn letter_boxes(v: &Values, dims: (u32, u32)) -> Vec<[f32; 4]> {
    let mut boxes = vec![];
    if let Ok(s) = Settings::read(v) {
        layout(v, dims, &s, Some(&mut boxes));
    }
    boxes
}

fn layout(
    v: &Values,
    dims: (u32, u32),
    s: &Settings,
    mut boxes: Option<&mut Vec<[f32; 4]>>,
) -> Vec<(Path, Glyph)> {
    let vertical = flag(v, "vertical");
    let mut painter = Painter {
        rotated: false,
        dims,
        vertical,
        latin: s.latin,
        shapes: vec![],
        edges: 0,
    };
    let [x, y] = origin(v, dims).map(|n| n as f32);
    let base = num(v, "size", 58.).clamp(2., 2048.) as f32;
    let align = match text(v, "align") {
        "中央" => 0.5,
        "末尾" => 1.,
        _ => 0.,
    };
    let all = cells(v, s);
    // 改行には読みを割り当てない。折り返した行でも同じ基準で読みを分ける。
    let mut printed = vec![0usize];
    for cell in &all {
        printed.push(printed.last().unwrap() + usize::from(!cell.value.contains('\n')));
    }
    let mut cross = 0.;
    for mut line in all.split(|c| c.value.contains('\n')) {
        loop {
            let (row, rest) = line.split_at(line_end(line, s.wrap));
            let height = row.iter().map(|c| c.glyph.size).fold(base, f32::max);
            let mut positions = vec![0.];
            for c in row {
                positions.push(positions.last().copied().unwrap_or_default() + c.advance)
            }
            let offset = positions[row.len()] * align;
            let point = |u: f32, shift: f32| {
                if vertical {
                    [x - cross + shift, y + u - offset]
                } else {
                    [x + u - offset, y + cross - shift]
                }
            };
            if let Some(out) = boxes.as_deref_mut() {
                for (i, c) in row.iter().enumerate() {
                    let second = i > 0 && row[i - 1].pair;
                    let [mut a, b] = point(positions[i - usize::from(second)], c.shift);
                    let size = c.glyph.size;
                    if second {
                        a += row[i - 1].glyph.size * 0.5;
                    }
                    let [w, h] = if vertical {
                        [if second || c.pair { size * 0.5 } else { size }, size]
                    } else {
                        [c.advance.max(1.), size]
                    };
                    out.push([a, b, w, h]);
                }
                if rest.is_empty() && out.len() < all.len() {
                    let [a, b] = point(positions[row.len()], 0.);
                    out.push([a, b, base, base]);
                }
            } else {
                for (i, c) in row.iter().enumerate() {
                    let second = i > 0 && row[i - 1].pair;
                    let mut g = c.glyph;
                    g.p = point(positions[i - usize::from(second)], c.shift);
                    if second {
                        g.p[0] += row[i - 1].glyph.size * 0.5
                    }
                    for ch in c
                        .value
                        .chars()
                        .filter(|ch| !matches!(*ch, '\u{200d}' | '\u{fe0f}' | '\r'))
                    {
                        painter.add(ch, c.font, g, c.pair || second);
                    }
                }
                if let Some(first) = row.first() {
                    for span in &s.spans {
                        let Some(ruby) = span.style.ruby.as_deref() else {
                            continue;
                        };
                        let a = span.range.start.saturating_sub(first.index).min(row.len());
                        let b = span.range.end.saturating_sub(first.index).min(row.len());
                        if a >= b {
                            continue;
                        }
                        let n = characters(ruby).count();
                        let start = printed[span.range.start];
                        let total = printed[span.range.end] - start;
                        let part = |i: usize| (printed[first.index + i] - start) * n / total;
                        let count = part(b) - part(a);
                        if count == 0 {
                            continue;
                        }
                        let width = positions[b] - positions[a];
                        let c = &row[a];
                        let size = (height * 0.45).min(width / count as f32);
                        let start = positions[a] + (width - count as f32 * size) * 0.5;
                        for (i, value) in characters(ruby).skip(part(a)).take(count).enumerate() {
                            let p = point(
                                start + i as f32 * size,
                                c.shift + if vertical { height } else { size },
                            );
                            for ch in value.chars() {
                                painter.add(
                                    ch,
                                    c.font,
                                    Glyph {
                                        p,
                                        size,
                                        bold: false,
                                        ..c.glyph
                                    },
                                    false,
                                )
                            }
                        }
                    }
                }
            }
            cross += (height + num(v, "leading", 6.) as f32).max(1.);
            if rest.is_empty() {
                break;
            }
            line = rest;
        }
    }
    painter.shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertical_ruby_across_a_break_prints_every_syllable() {
        use theo_core::typography::{Span, Style};
        let mut v = sample("雨\n雲");
        v.insert("vertical".into(), Value::Bool(true));
        v.insert("position.x".into(), Value::Number(120.));
        v.insert("position.y".into(), Value::Number(20.));
        let mut s = Settings::read(&v).unwrap();
        let ruby = |range, reading: &str| Span {
            range,
            style: Style {
                ruby: Some(reading.into()),
                ..Default::default()
            },
        };
        let mut print = |spans| {
            s.spans = spans;
            v.insert("typesetting".into(), s.value().unwrap());
            let mut out = image::RgbaImage::new(256, 160);
            super::super::letters(&mut out, &v);
            out
        };
        let separate = print(vec![ruby(0..1, "あま"), ruby(2..3, "ぐも")]);
        assert_ne!(separate, print(vec![]));
        assert_eq!(print(vec![ruby(0..3, "あまぐも")]), separate);
    }

    fn sample(body: &str) -> Values {
        Values::from([
            ("text".into(), Value::Text(body.into())),
            ("size".into(), Value::Number(20.)),
        ])
    }
    #[test]
    fn vertical_fallback_places_marks_in_upper_right() {
        for ch in "「」ー…".chars() {
            assert!(fallback_pose(ch, Latin::Upright).turn)
        }
        for (ch, d) in [('。', 0.56), ('、', 0.56), ('ゃ', 0.1)] {
            assert_eq!(
                fallback_pose(ch, Latin::Upright),
                Pose {
                    turn: false,
                    dx: d,
                    dy: -d
                }
            );
        }
        assert!(fallback_pose('A', Latin::Sideways).turn);
        assert!(!fallback_pose('A', Latin::Upright).turn);
    }
    #[test]
    fn punctuation_stays_with_its_word_in_both_directions() {
        for vertical in [true, false] {
            for (body, end) in [("空海。空", 1), ("空「海」", 1), ("空海ゃ", 1)] {
                let mut v = sample(body);
                v.insert("vertical".into(), Value::Bool(vertical));
                let s = Settings::read(&v).unwrap();
                assert_eq!(line_end(&cells(&v, &s), 40), end);
            }
            let mut v = sample("海。「空");
            v.insert("vertical".into(), Value::Bool(vertical));
            let s = Settings::read(&v).unwrap();
            assert_eq!(cells(&v, &s).iter().map(|c| c.advance).sum::<f32>(), 70.);
        }
    }
    #[test]
    fn changing_direction_releases_the_two_digit_cell() {
        let mut v = sample("12月");
        let mut s = Settings::read(&v).unwrap();
        s.latin = Latin::Pair;
        for (vertical, end) in [(true, 2), (false, 1), (true, 2)] {
            v.insert("vertical".into(), Value::Bool(vertical));
            assert_eq!(line_end(&cells(&v, &s), 20), end);
        }
    }
    #[test]
    fn changing_base_size_preserves_only_the_selected_color() {
        use theo_core::typography::{Span, Style};
        let mut v = sample("風花");
        let mut s = Settings::read(&v).unwrap();
        s.spans.push(Span {
            range: 1..2,
            style: Style {
                color: Some([255, 0, 0, 255]),
                ..Style::default()
            },
        });
        v.insert("typesetting".into(), s.value().unwrap());
        v.insert("size".into(), Value::Number(32.));
        let restored = Settings::read(&v).unwrap();
        let row = cells(&v, &restored);
        assert_eq!(row[0].glyph.ink, [0, 0, 0, 255]);
        assert_eq!(row[1].glyph.ink, [255, 0, 0, 255]);
        assert_eq!(row[1].glyph.size, 32.);
    }
    #[test]
    fn old_vertical_title_keeps_the_same_pixels() {
        let mut v = sample("空。");
        v.insert("vertical".into(), Value::Bool(true));
        v.insert("accent_range".into(), Value::Vec2([0., 1.]));
        let mut expected = image::RgbaImage::new(48, 64);
        let mut actual = expected.clone();
        legacy_letters(&mut expected, &v);
        letters(&mut actual, &v);
        assert_eq!(actual, expected);
    }
}
