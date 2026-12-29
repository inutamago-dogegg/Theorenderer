//! 文字番号は拡張書記素の先頭を 0 とし、終端を含めない。
use crate::{Checked, INVALID, Id, Op, Value};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

type Values = BTreeMap<String, Value>;
const LIMIT: usize = 65536;
pub fn characters(s: &str) -> impl DoubleEndedIterator<Item = &str> {
    s.graphemes(true)
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Latin {
    #[default]
    Upright,
    Sideways,
    Pair,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub font: Option<String>,
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub color: Option<[u8; 4]>,
    pub tracking: Option<f32>,
    pub shift: Option<f32>,
    pub ruby: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LetterFix {
    pub offset: [f64; 2],
    pub scale: f64,
    pub color: Option<[f64; 4]>,
}
impl Default for LetterFix {
    fn default() -> Self {
        Self {
            offset: [0.; 2],
            scale: 1.,
            color: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fixes: BTreeMap<usize, LetterFix>,
    source: String,
    pub latin: Latin,
    pub wrap: u32,
    pub spans: Vec<Span>,
}

fn string<'a>(v: &'a Values, key: &str) -> &'a str {
    if let Some(Value::Text(s)) = v.get(key) {
        s
    } else {
        ""
    }
}
impl Settings {
    fn check(&self) -> Checked<()> {
        if self.source.len() > 16384 || self.spans.len() > 256 || self.wrap > 65536 {
            return Err(INVALID);
        }
        let len = characters(&self.source).count();
        if len > 4096
            || self.fixes.iter().any(|(&i, fix)| {
                i >= len
                    || !(0.01..=10.).contains(&fix.scale)
                    || fix
                        .offset
                        .iter()
                        .any(|x| !(-100000.0..=100000.).contains(x))
                    || fix
                        .color
                        .is_some_and(|c| c.iter().any(|x| !(0.0..=1.).contains(x)))
            })
        {
            return Err(INVALID);
        }
        for Span { range, style: s } in &self.spans {
            if range.is_empty()
                || range.end > len
                || s.font
                    .as_ref()
                    .is_some_and(|n| n.len() > 256 || n.contains(['/', '\\']))
                || s.ruby
                    .as_ref()
                    .is_some_and(|r| r.len() > 384 || r.contains(['\r', '\n']))
                || s.size.is_some_and(|x| !(2.0..=2048.).contains(&x))
                || [s.tracking, s.shift]
                    .into_iter()
                    .flatten()
                    .any(|x| !(-2048.0..=2048.).contains(&x))
            {
                return Err(INVALID);
            }
        }
        Ok(())
    }
    pub fn read(v: &Values) -> Checked<Self> {
        let raw = string(v, "typesetting");
        let text = string(v, "text");
        if raw.len() > LIMIT || text.len() > 16384 {
            return Err(INVALID);
        }
        if raw.is_empty() {
            let mut result = Self {
                source: text.into(),
                ..Self::default()
            };
            // 従来の強調とふりがなを、新しい組み方に切り替える時だけ引き継ぐ。
            let mut style = Style::default();
            let ruby = string(v, "ruby");
            if !ruby.is_empty() {
                style.ruby = Some(ruby.into())
            }
            let mut range = 0..characters(text.split('\n').next().unwrap_or_default()).count();
            if let Some(Value::Vec2([a, b])) = v.get("accent_range")
                && b > a
            {
                let mut pos = 0;
                let mut start = 0;
                let mut end = 0;
                for g in characters(text) {
                    if pos < *b as usize {
                        end += 1
                    }
                    pos += g.chars().count();
                    if pos <= *a as usize {
                        start += 1
                    }
                }
                range = start..end;
                style.bold = Some(matches!(v.get("accent_bold"), Some(Value::Bool(true))));
                style.color = Some(match v.get("accent_color") {
                    Some(Value::Color(c)) => c.map(|n| (n * 255.).round() as u8),
                    _ => [0, 0, 0, 255],
                });
            }
            if !range.is_empty() && style != Style::default() {
                result.spans.push(Span { range, style })
            }
            result.check()?;
            return Ok(result);
        }
        let mut result: Self = serde_json::from_str(raw).map_err(|_| INVALID)?;
        result.check()?;
        result.rebase(text)?;
        Ok(result)
    }
    pub fn value(&self) -> Checked<Value> {
        self.check()?;
        let raw = serde_json::to_string(self).map_err(|_| INVALID)?;
        if raw.len() > LIMIT {
            return Err(INVALID);
        }
        Ok(Value::Text(raw))
    }
    pub fn op(&self, id: Id) -> Checked<Op> {
        Ok(Op::Set(id.at("typesetting"), self.value()?))
    }
    // 選択位置が分かる編集では、同じ字が続く時にも位置を失わない。
    pub fn replace(&mut self, range: Range<usize>, insert: &str) -> Checked<()> {
        if insert.len() > 16384 || range.start > range.end {
            return Err(INVALID);
        }
        let letters: Vec<_> = characters(&self.source).collect();
        if range.end > letters.len() {
            return Err(INVALID);
        }
        let mut next = letters[..range.start].concat();
        next.push_str(insert);
        next.push_str(&letters[range.end..].concat());
        self.adjust(&next, range.start, letters.len() - range.end)
    }
    pub fn edit_ops(&self, id: Id) -> Checked<Vec<Op>> {
        Ok(vec![
            Op::Set(id.at("text"), Value::Text(self.source.clone())),
            self.op(id)?,
        ])
    }
    pub fn text(&self) -> &str {
        &self.source
    }
    fn rebase(&mut self, next: &str) -> Checked<()> {
        if self.source == next {
            return Ok(());
        }
        let prefix = characters(&self.source)
            .zip(characters(next))
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = characters(&self.source)
            .skip(prefix)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .zip(
                characters(next)
                    .skip(prefix)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev(),
            )
            .take_while(|(a, b)| a == b)
            .count();
        self.adjust(next, prefix, suffix)
    }
    fn adjust(&mut self, next: &str, prefix: usize, suffix: usize) -> Checked<()> {
        let old = characters(&self.source).count();
        let new = characters(next).count();
        if new > 4096 || next.len() > 16384 {
            return Err(INVALID);
        }
        if prefix + suffix > new {
            return self.rebase(next);
        }
        let (a, b) = (old - suffix, new - suffix);
        if !self.fixes.is_empty() {
            let before: Vec<_> = characters(&self.source).collect();
            let after: Vec<_> = characters(next).collect();
            let mut available = BTreeMap::<&str, std::collections::VecDeque<usize>>::new();
            for (i, &ch) in after.iter().enumerate().take(b).skip(prefix) {
                available.entry(ch).or_default().push_back(i);
            }
            let mut fixes = std::mem::take(&mut self.fixes);
            for (i, ch) in before.iter().enumerate() {
                let dest = if i < prefix {
                    Some(i)
                } else if i >= a {
                    Some(i - a + b)
                } else {
                    available.get_mut(*ch).and_then(|q| q.pop_front())
                };
                if let (Some(j), Some(fix)) = (dest, fixes.remove(&i)) {
                    self.fixes.insert(j, fix);
                }
            }
        }
        self.spans.retain_mut(|span| {
            let r = &mut span.range;
            if r.end <= prefix {
                return true;
            }
            if r.start >= a {
                *r = (r.start - a + b)..(r.end - a + b);
            } else {
                r.start = r.start.min(prefix);
                r.end = if r.end >= a { r.end - a + b } else { b };
            }
            r.start < r.end
        });
        self.source = next.into();
        Ok(())
    }
}
pub(crate) fn update(v: &mut Values, next: &str) -> Checked<()> {
    if !string(v, "typesetting").is_empty() {
        if next.len() > 16384 {
            return Err(INVALID);
        }
        let mut s = Settings::read(v)?;
        s.rebase(next)?;
        v.insert("typesetting".into(), s.value()?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rewriting_both_ends_keeps_the_surviving_letters_adjustment() {
        let mut s = super::Settings {
            source: "朝の空へ".into(),
            ..Default::default()
        };
        let fix = super::LetterFix {
            offset: [12., -5.],
            scale: 1.4,
            color: Some([1., 0., 0., 1.]),
        };
        s.fixes.insert(2, fix.clone());
        s.rebase("夕空から").unwrap();
        assert_eq!(s.fixes.get(&1), Some(&fix));
        s.replace(1..2, "海").unwrap();
        assert!(s.fixes.is_empty());
    }
    use super::*;
    #[test]
    fn emphasis_follows_kana_and_family_through_edits() {
        let mut s = Settings {
            source: "空か\u{3099}👩‍👧海".into(),
            ..Settings::default()
        };
        s.spans.push(Span {
            range: 1..3,
            style: Style {
                bold: Some(true),
                ..Style::default()
            },
        });
        s.replace(0..0, "青").unwrap();
        s.replace(3..3, "と").unwrap();
        assert_eq!(s.spans[0].range, 2..5);
        s.replace(1..3, "").unwrap();
        assert_eq!(s.spans[0].range, 1..3);
        assert_eq!(s.text(), "青と👩‍👧海");
        s.replace(1..3, "").unwrap();
        assert!(s.spans.is_empty());
    }
    #[test]
    fn adopt_only_the_reading_then_edit_and_undo() {
        use crate::{Content, Editor, FIRST, Grant, Item, Kind, Origin, Project};
        let mut p = Project::new("空".into(), 64, 64).unwrap();
        p.layers[0].content = Content::Text;
        let id = p.layers()[0].uid();
        let mut e = Editor::new(p);
        let body = |s: &str| Op::Set(id.at("text"), Value::Text(s.into()));
        e.manual(vec![body("雨雲")]).unwrap();
        let read = |e: &Editor| Settings::read(&e.project().layers()[0].values).unwrap();
        let mut s = read(&e);
        s.spans.push(Span {
            range: 1..2,
            style: Style {
                ruby: Some("ぐも".into()),
                ..Style::default()
            },
        });
        let variant = e.project().next_id(Kind::Variant);
        let batch = e.project().batch(
            Origin::Screen,
            vec![
                s.op(id).unwrap(),
                Op::Set(id.at("vertical"), Value::Bool(true)),
            ],
        );
        e.propose(Item::new(variant, Some(FIRST)), batch, &Grant::manual())
            .unwrap();
        e.accept(variant, [1].into(), "読み".into(), &Grant::manual())
            .unwrap();
        assert_ne!(
            e.project().layers()[0].values.get("vertical"),
            Some(&Value::Bool(true))
        );
        e.manual(vec![body("白い雨雲")]).unwrap();
        assert_eq!(read(&e).spans[0].range, 3..4);
        e.undo();
        let original = read(&e);
        assert_eq!(original.text(), "雨雲");
        assert_eq!(original.spans[0].range, 1..2);
        assert_eq!(original.spans[0].style.ruby.as_deref(), Some("ぐも"));
    }
    #[test]
    fn invalid_selection_does_not_erase_text() {
        let mut s = Settings {
            source: "雲".into(),
            ..Settings::default()
        };
        assert!(s.replace(0..usize::MAX, "").is_err());
        assert!(s.replace(0..1, &"あ".repeat(4097)).is_err());
        assert_eq!(s.text(), "雲");
    }
}
