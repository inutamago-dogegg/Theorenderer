use super::*;

#[derive(Default)]
pub(super) struct Search {
    pub(super) focus: bool,
    pub(super) filter_requested: bool,
    words: String,
    tool: Option<String>,
    hue: &'static str,
    light: &'static str,
    preference: &'static str,
    anchor: Option<(KeyId, bool)>,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Sample {
    rgb: Option<[f64; 3]>,
    palette: Option<[f64; 3]>,
    mean: Option<f64>,
}

impl Sample {
    fn new(n: &Item) -> Self {
        let rgb = match n.values.get("color") {
            Some(V::Color([r, g, b, a])) if *a > 0. => Some([*r, *g, *b]),
            _ => None,
        };
        Self {
            rgb,
            ..Self::default()
        }
    }

    fn measure(&mut self, m: &Item) {
        let method = text(m, "method");
        if method == "平均の明るさ"
            && let Some(V::Number(v)) = m.values.get("result")
        {
            self.mean = Some(v / 100.);
        } else if self.palette.is_none()
            && let Some(hex) = method
                .strip_prefix('#')
                .and_then(|s| s.strip_suffix(" の面積"))
            && hex.len() == 6
            && let Ok(v) = u32::from_str_radix(hex, 16)
        {
            self.palette = Some([16, 8, 0].map(|shift| ((v >> shift) & 255) as f64 / 255.));
        }
    }

    fn light(self) -> Option<f64> {
        self.mean.or_else(|| {
            let [r, g, b] = self.rgb.or(self.palette)?.map(|x| {
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            });
            Some(0.2126 * r + 0.7152 * g + 0.0722 * b)
        })
    }

    fn colors(self) -> impl Iterator<Item = [f64; 3]> {
        self.rgb.into_iter().chain(self.palette)
    }

    pub(super) fn hue([r, g, b]: [f64; 3]) -> &'static str {
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        if delta < 0.08 {
            return "無彩色";
        }
        let h = if max == r {
            (g - b) / delta
        } else if max == g {
            2. + (b - r) / delta
        } else {
            4. + (r - g) / delta
        };
        [
            "赤", "橙", "黄", "黄", "緑", "緑", "水色", "水色", "青", "紫", "紫", "赤",
        ][((h * 2.).round() as i32).rem_euclid(12) as usize]
    }
}

fn preference(i: &Item) -> &'static str {
    match text(i, "preference").trim() {
        "好き" | "大好き" => "好き",
        "苦手" | "嫌い" | "大嫌い" => "苦手",
        "" => "未入力",
        _ => "その他",
    }
}

fn reason(a: &Item, b: &Item, x: Sample, y: Sample) -> Vec<&'static str> {
    let mut why = Vec::new();
    if x.colors().any(|c| {
        y.colors().any(|d| {
            c.into_iter()
                .zip(d)
                .map(|(u, v)| (u - v).powi(2))
                .sum::<f64>()
                <= 0.04
        })
    }) {
        why.push("色が近い");
    }
    let memo = text(a, "memo").trim();
    if !memo.is_empty() && memo == text(b, "memo").trim() {
        why.push("言葉が同じ")
    }
    if let (Some(l), Some(r)) = (x.light(), y.light())
        && (l - r).abs() <= 0.05
    {
        why.push("明るさが近い");
    }
    let linked =
        |n: &Item, id| matches!(n.values.get("related"),Some(V::List(ids)) if ids.contains(&id));
    if linked(a, b.id) || linked(b, a.id) {
        why.push("つないだ記録");
    }
    why
}

fn choices(ui: &mut Ui, name: &str, current: &mut &'static str, values: &[&'static str]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(name);
        for &v in values {
            let response = if name == "好み" {
                ui.selectable_label(
                    *current == v,
                    match v {
                        "好き" => "★",
                        "苦手" => "×",
                        _ => "○",
                    },
                )
            } else {
                let rgb = match v {
                    "赤" => [218, 66, 53],
                    "橙" => [241, 140, 38],
                    "黄" => [243, 219, 66],
                    "緑" => [62, 166, 98],
                    "水色" => [88, 201, 230],
                    "青" => [62, 98, 209],
                    "紫" => [156, 87, 195],
                    "暗い" => [0; 3],
                    "明るい" => [255; 3],
                    _ => [128; 3],
                };
                let [r, g, b] = rgb;
                let (rect, res) = ui.allocate_exact_size(vec2(21., 22.), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0., Color32::from_rgb(r, g, b));
                if *current == v {
                    ui.painter()
                        .rect_stroke(rect, 0., (2., RED), StrokeKind::Inside);
                }
                res
            };
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, v));
            if response.on_hover_text(v).clicked() {
                *current = if *current == v { "" } else { v };
            }
        }
    });
}

impl Search {
    pub(super) fn accepts(&self, raw: &str) -> bool {
        self.tool
            .as_ref()
            .is_none_or(|v| *v == external::display(raw))
    }
    pub(super) fn tools(&mut self, ui: &mut Ui, list: Option<&storage::clips::Listing>) {
        let Some(list) = list else {
            self.tool = None;
            return;
        };
        let hidden = self.words.split_whitespace().any(|w| w == "非表示");
        let tools: std::collections::BTreeSet<_> = list
            .items
            .iter()
            .filter(|r| r.removed == hidden)
            .filter_map(|r| r.tool.as_deref())
            .filter(|s| !s.trim().is_empty())
            .map(external::display)
            .collect();
        if self.tool.as_ref().is_some_and(|t| !tools.contains(t)) {
            self.tool = None;
        }
        if tools
            .iter()
            .all(|t| t.eq_ignore_ascii_case(storage::clips::TOOL))
        {
            self.tool = None;
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("ツール");
            for name in tools {
                if ui
                    .add(
                        Button::new(name.as_str())
                            .selected(self.tool.as_ref() == Some(&name))
                            .frame(true)
                            .wrap(),
                    )
                    .clicked()
                {
                    self.tool = Some(name);
                }
            }
        });
    }
    pub(super) fn shelf_match(&self, row: &str, removed: bool) -> bool {
        self.anchor.is_none()
            && self.hue.is_empty()
            && self.light.is_empty()
            && self.preference.is_empty()
            && removed == self.words.split_whitespace().any(|w| w == "非表示")
            && self
                .words
                .split_whitespace()
                .all(|w| w == "非表示" || row.to_lowercase().contains(&w.to_lowercase()))
    }
    pub(super) fn comparing(&self) -> bool {
        self.anchor.is_some()
    }

    pub(super) fn start(&mut self, id: KeyId, opposite: bool) {
        *self = Self {
            anchor: Some((id, opposite)),
            ..Self::default()
        };
    }

    pub(super) fn words(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.words)
                    .hint_text("資料を探す")
                    .desired_width((ui.available_width() - 60.).max(50.)),
            );
            ui.ctx()
                .accesskit_node_builder(field.id, |n| n.set_label("資料を探す"));
            if std::mem::take(&mut self.focus) {
                field.request_focus();
            }
            let filter = ui.menu_button("絞る", |ui| {
                choices(ui, "色", &mut self.hue, HUES);
                choices(ui, "明るさ", &mut self.light, LIGHTS);
                choices(ui, "好み", &mut self.preference, LIKES);
            });
            if std::mem::take(&mut self.filter_requested) {
                Popup::open_id(ui.ctx(), Popup::default_response_id(&filter.response));
                ui.ctx().request_repaint();
            }
            ui.ctx().accesskit_node_builder(filter.response.id, |n| {
                n.set_label("色・明るさ・好みで絞る")
            });
        });
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, p: &Project) -> Option<KeyId> {
        if let Some((id, opposite)) = self.anchor {
            if let Ok(n) = p.item(id) {
                let name = n
                    .link("reference")
                    .and_then(|k| p.item(k).ok())
                    .map_or("", |i| text(i, "name"));
                let kind = if opposite {
                    "好みが反対の例"
                } else {
                    "似た例"
                };
                ui.strong(format!(
                    "{kind}　{name}・{}　{}",
                    text(n, "category"),
                    text(n, "memo")
                ));
                if ui.small_button("元の記録を見る").clicked() {
                    return Some(id);
                }
                if opposite
                    && let Some(source) = n.link("reference").and_then(|k| p.item(k).ok())
                    && !matches!(preference(source), "好き" | "苦手")
                {
                    ui.weak("元の資料の「好み」に「好き」か「苦手」を記入すると比べられます。");
                }
            } else {
                self.anchor = None;
            }
        }
        let filters = [self.hue, self.light, self.preference]
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join("・");
        if !filters.is_empty() {
            ui.label(filters.as_str());
        }
        if (self.tool.is_some()
            || !filters.is_empty()
            || self.anchor.is_some()
            || !self.words.is_empty())
            && ui.button("すべての資料に戻る").clicked()
        {
            *self = Self::default();
        }
        None
    }

    pub(super) fn matches(&self, i: &Item, note: Option<(&Item, Sample)>) -> bool {
        if note.is_none() && self.anchor.is_some() {
            return false;
        }
        if !self.preference.is_empty() && self.preference != preference(i) {
            return false;
        }
        let sample = note.map(|(_, s)| s).unwrap_or_default();
        if !self.hue.is_empty() && !sample.colors().any(|c| self.hue == Sample::hue(c)) {
            return false;
        }
        if !self.light.is_empty() {
            let Some(l) = sample.light() else {
                return false;
            };
            if self.light
                != if l < 0.18 {
                    "暗い"
                } else if l < 0.55 {
                    "中間"
                } else {
                    "明るい"
                }
            {
                return false;
            }
        }
        self.words.split_whitespace().all(|word| {
            let w = word.to_lowercase();
            let contains = |t: &str| t.to_lowercase().contains(&w);
            [
                "name",
                "author",
                "source",
                "version",
                "preference",
                "fit",
                "readability",
            ]
            .iter()
            .any(|k| contains(text(i, k)))
                || note.is_some_and(|(n, _)| {
                    contains(text(n, "memo")) || contains(text(n, "category"))
                })
        })
    }

    pub(super) fn results<'a>(&self, p: &Project, notes: &'a [Item]) -> Vec<(&'a Item, String)> {
        let mut samples = std::collections::BTreeMap::new();
        if self.anchor.is_some() || !self.light.is_empty() || !self.hue.is_empty() {
            for n in notes {
                samples.insert(n.id, Sample::new(n));
            }
            for m in p.items(K::Measurement) {
                if let Some(s) = m.link("note").and_then(|k| samples.get_mut(&k)) {
                    s.measure(m)
                }
            }
        }
        let sample = |id| samples.get(&id).copied().unwrap_or_default();
        notes
            .iter()
            .filter_map(|n| {
                let i = p.item(n.link("reference")?).ok()?;
                if !self.matches(i, Some((n, sample(n.id)))) {
                    return None;
                }
                let Some((id, opposite)) = self.anchor else {
                    return Some((n, String::new()));
                };
                if id == n.id {
                    return None;
                }
                let a = p.item(id).ok()?;
                let mut why = reason(a, n, sample(id), sample(n.id));
                if !opposite
                    && !text(a, "category").is_empty()
                    && text(a, "category") == text(n, "category")
                {
                    why.push("分類が同じ")
                }
                if why.is_empty() {
                    return None;
                }
                if opposite {
                    let source = p.item(a.link("reference")?).ok()?;
                    match (preference(source), preference(i)) {
                        ("好き", "苦手") => why.push("好き ↔ 苦手"),
                        ("苦手", "好き") => why.push("苦手 ↔ 好き"),
                        _ => return None,
                    }
                }
                Some((n, why.join("・")))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_search_fields_and_measurements() {
        let i = Item::new(KeyId(K::Reference, 1), None)
            .with("name", V::Text("海辺".into()))
            .with("author", V::Text("Nagi".into()))
            .with("fit", V::Text("好き".into()));
        let n = Item::new(KeyId(K::Note, 1), None)
            .with("category", V::Text("光".into()))
            .with("memo", V::Text("波の反射".into()));
        let search = Search {
            tool: None,
            words: "nagi 海 光 反射".into(),
            hue: "青",
            light: "暗い",
            preference: "未入力",
            anchor: None,
            ..Search::default()
        };
        let mut sample = Sample::new(&n);
        assert!(Search::default().matches(&i, None));
        assert!(!search.matches(&i, Some((&n, sample))));
        let m = Item::new(KeyId(K::Measurement, 1), None);
        sample.measure(&m.clone().with("method", V::Text("#0000FF の面積".into())));
        assert!(search.matches(&i, Some((&n, sample))));
        sample.measure(
            &m.with("method", V::Text("平均の明るさ".into()))
                .with("result", V::Number(85.)),
        );
        assert!(!search.matches(&i, Some((&n, sample))));
        assert_eq!(sample.light(), Some(0.85));
        sample.rgb = Some([1., 0., 0.]);
        for hue in ["青", "赤"] {
            let by_color = Search {
                hue,
                ..Search::default()
            };
            assert!(by_color.matches(&i, Some((&n, sample))));
        }
        let blue = Sample {
            rgb: Some([0., 0., 1.]),
            ..Sample::default()
        };
        assert!(reason(&n, &n, sample, blue).contains(&"色が近い"));
        assert_eq!(
            preference(&i.with("preference", V::Text("好きか分からない".into()))),
            "その他"
        );
    }
}

const HUES: &[&str] = &["赤", "橙", "黄", "緑", "水色", "青", "紫", "無彩色"];
const LIGHTS: &[&str] = &["暗い", "中間", "明るい"];
const LIKES: &[&str] = &["好き", "苦手", "未入力"];

pub(super) fn search_choices(out: &mut commands::Choices) {
    for (group, values) in [("色", HUES), ("明るさ", LIGHTS), ("好み", LIKES)] {
        for &value in values {
            out.run(
                &format!("資料を絞る　{group}　{value}"),
                "filter",
                move |d| {
                    let search = &mut d.state.references.search;
                    let field = match group {
                        "色" => &mut search.hue,
                        "明るさ" => &mut search.light,
                        _ => &mut search.preference,
                    };
                    *field = if *field == value { "" } else { value };
                },
            );
        }
    }
}
