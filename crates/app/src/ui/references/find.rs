use super::*;
use theocore::references::own::Query;

#[derive(Default)]
pub(super) struct Search {
    pub(super) focus: bool,
    pub(super) filter_requested: bool,
    words: String,
    /// 言葉を決めた。ネットへ送るのはこの時だけ。
    pub(super) submit: bool,
    /// 日本語を変換している途中。
    composing: bool,
    decided: Option<u64>,
    /// 欄に入った。
    pub(super) began: bool,
    tool: Option<String>,
    hue: &'static str,
    light: &'static str,
    preference: &'static str,
    anchor: Option<(KeyId, bool, Option<Look>)>,
}

/// 絵を入れただけで似た物を探せるように、縮小した絵から読む色と明るさ。
#[derive(Clone, Default)]
pub(super) struct Look {
    /// 色相12と無彩色を、それぞれ明るさ3段に分けた広さ。色のある所を重く数える。
    bins: [[f32; 3]; 13],
    /// 絞り込みの色名ごとの広さ。
    names: std::collections::BTreeMap<&'static str, f32>,
    light: f32,
}

impl Look {
    pub(super) fn read(pixels: impl IntoIterator<Item = [u8; 4]>) -> Option<Self> {
        let mut look = Self::default();
        let mut count = 0f32;
        for [r, g, b, a] in pixels {
            if a < 8 {
                continue;
            }
            count += 1.;
            let c = [r, g, b].map(|v| f64::from(v) / 255.);
            *look.names.entry(Sample::hue(c)).or_default() += 1.;
            look.light += Sample {
                rgb: Some(c),
                ..Default::default()
            }
            .light()
            .unwrap_or_default() as f32;
            let [r, g, b] = c.map(|v| v as f32);
            let max = r.max(g).max(b);
            let chroma = max - r.min(g).min(b);
            // 段の境目をまたぐ近い色が別の色にならないよう、隣の段にも分ける。
            let level = (max * 3. - 0.5).clamp(0., 2.);
            let (low, up) = (level as usize, level.fract());
            let mut add = |bin: usize, amount: f32| {
                look.bins[bin][low] += amount * (1. - up);
                look.bins[bin][(low + 1).min(2)] += amount * up;
            };
            if chroma < 0.08 {
                add(12, 0.25);
                continue;
            }
            let hue = if max == r {
                (g - b) / chroma
            } else if max == g {
                2. + (b - r) / chroma
            } else {
                4. + (r - g) / chroma
            };
            let hue = (hue * 2.).rem_euclid(12.);
            let weight = 0.25 + chroma;
            add(hue as usize % 12, weight * (1. - hue.fract()));
            add((hue as usize + 1) % 12, weight * hue.fract());
        }
        let total = look.bins.iter().flatten().sum::<f32>();
        if count == 0. {
            return None;
        }
        look.light /= count;
        look.names.values_mut().for_each(|v| *v /= count);
        look.bins.iter_mut().flatten().for_each(|v| *v /= total);
        Some(look)
    }

    /// 動画の別の時刻を足す。暗い始まりだけで決めない。
    pub(super) fn join(&mut self, other: &Self) {
        for (a, b) in self
            .bins
            .iter_mut()
            .flatten()
            .zip(other.bins.iter().flatten())
        {
            *a = (*a + b) / 2.;
        }
        self.names.values_mut().for_each(|v| *v /= 2.);
        for (name, v) in &other.names {
            *self.names.entry(name).or_default() += v / 2.;
        }
        self.light = (self.light + other.light) / 2.;
    }

    fn near(&self, other: &Self) -> f32 {
        self.bins
            .iter()
            .flatten()
            .zip(other.bins.iter().flatten())
            .map(|(a, b)| a.min(*b))
            .sum()
    }

    fn compare(&self, other: &Self, opposite: bool) -> (f32, String) {
        let near = self.near(other);
        // 目で感じる明るさの差に合わせる。
        let light = (self.light.cbrt() - other.light.cbrt()).abs();
        let mut why = vec![];
        if opposite {
            if near < 0.12 {
                why.push("色が遠い");
            }
            if light > 0.35 {
                why.push(if self.light < other.light {
                    "ずっと明るい"
                } else {
                    "ずっと暗い"
                });
            }
        } else if near > 0.25 {
            why.push("色が近い");
            if light < 0.1 {
                why.push("明るさが近い");
            }
        }
        let score = if opposite { 1. - near + light } else { near };
        (score, why.join("・"))
    }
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
                ui.choice(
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
                    .choice(self.tool.as_ref() == Some(&name), name.as_str())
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
    /// ネットも探せる時の言葉。絞り込みや見比べの間、隠した物を見ている間はNone。
    pub(super) fn net_words(&self) -> Option<&str> {
        (self.anchor.is_none()
            && self.tool.is_none()
            && self.hue.is_empty()
            && self.light.is_empty()
            && self.preference.is_empty()
            && !self.words.split_whitespace().any(|w| w == "非表示"))
        .then_some(&self.words)
    }
    /// 作者やメモからも探す時の読み方。入れた言葉と、AIが直した言葉。
    pub(super) fn queries(&self, net: &net::Net) -> Vec<Query> {
        let Some(words) = self.net_words().filter(|w| !w.trim().is_empty()) else {
            return vec![];
        };
        let spoken = net.spoken(words).iter().map(String::as_str);
        [words].into_iter().chain(spoken).map(Query::new).collect()
    }
    /// 言葉のほかに、色や好みで絞っている。
    fn narrowed(&self) -> bool {
        self.tool.is_some()
            || self.anchor.is_some()
            || [self.hue, self.light, self.preference]
                .iter()
                .any(|v| !v.is_empty())
    }
    pub(super) fn fill(&mut self, words: &str) {
        self.words = words.into();
    }
    pub(super) fn comparing(&self) -> bool {
        self.anchor.is_some()
    }
    /// 見えていない行の絵も読んで探す。
    pub(super) fn needs_looks(&self) -> bool {
        self.comparing() || !self.hue.is_empty() || !self.light.is_empty()
    }
    pub(super) fn look(&self, p: &Project, i: &Item, look: &Look) -> Option<(f32, String)> {
        let (id, opposite, anchor) = self.anchor.as_ref()?;
        let source = p.item(*id).ok()?.link("reference").unwrap_or(*id);
        if source == i.id {
            return None;
        }
        Some(anchor.as_ref()?.compare(look, *opposite))
    }

    pub(super) fn start(&mut self, id: KeyId, opposite: bool, look: Option<Look>) {
        *self = Self {
            anchor: Some((id, opposite, look)),
            ..Self::default()
        };
    }

    pub(super) fn words(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let clear = !self.words.is_empty();
            let pad = ui.spacing().button_padding;
            let field = ui.add(
                TextEdit::singleline(&mut self.words)
                    .hint_text("資料を探す")
                    .margin(Margin {
                        right: pad.x as i8 + if clear { 18 } else { 0 },
                        ..Margin::symmetric(pad.x as i8, pad.y as i8)
                    })
                    .desired_width((ui.available_width() - 60.).max(50.)),
            );
            if !self.words.is_empty() {
                let spot = Rect::from_min_max(
                    pos2(field.rect.right() - 22., field.rect.top()),
                    field.rect.max,
                );
                let name = if self.narrowed() {
                    "言葉を消す"
                } else {
                    "すべての資料に戻る"
                };
                let hit = ui
                    .interact(spot, field.id.with("clear"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                let ink = ui.style().interact(&hit).text_color();
                let (c, r) = (spot.center(), 4.);
                for x in [r, -r] {
                    ui.painter()
                        .line_segment([c - vec2(x, r), c + vec2(x, r)], (1.5, ink));
                }
                if hit.on_hover_text(name).clicked() {
                    self.words.clear();
                    field.request_focus();
                }
            }
            ui.ctx()
                .accesskit_node_builder(field.id, |n| n.set_label("資料を探す"));
            self.began |= field.gained_focus();
            // 日本語の変換を決める Enter では探さない。
            let now = ui.ctx().cumulative_frame_nr();
            let mut deciding = self.composing;
            ui.input(|i| {
                for e in &i.events {
                    match e {
                        Event::Ime(ImeEvent::Preedit { text, .. }) => {
                            self.composing = !text.is_empty();
                            deciding |= self.composing;
                        }
                        Event::Ime(ImeEvent::Commit(_)) => {
                            self.composing = false;
                            self.decided = Some(now);
                        }
                        _ => (),
                    }
                }
            });
            if !field.has_focus() && !field.lost_focus() {
                self.composing = false;
            }
            // 決めた文字と Enter が、続く二つの描画に分かれて届くこともある。
            deciding |= self.decided.is_some_and(|at| now <= at + 1);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            self.submit = enter && !deciding;
            if enter && deciding {
                field.request_focus();
            }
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
        if let Some((id, opposite)) = self.anchor.as_ref().map(|a| (a.0, a.1)) {
            if let Ok(n) = p.item(id) {
                let source = n.link("reference").unwrap_or(id);
                let name = Some(source)
                    .into_iter()
                    .find_map(|k| p.item(k).ok())
                    .map_or("", |i| text(i, "name"));
                let kind = if opposite {
                    "対照的な資料"
                } else {
                    "似た資料"
                };
                let words = [text(n, "category"), text(n, "memo")].join("　");
                ui.strong(match words.trim() {
                    "" => format!("{kind}　{name}"),
                    words => format!("{kind}　{name}・{words}"),
                });
                let back = if id.0 == K::Note {
                    "元の記録を見る"
                } else {
                    "元の資料を見る"
                };
                if ui.button(back).clicked() {
                    return Some(id);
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
        if self.narrowed() && ui.button("すべての資料に戻る").clicked() {
            *self = Self::default();
        }
        None
    }

    pub(super) fn matches(
        &self,
        i: &Item,
        note: Option<(&Item, Sample)>,
        look: Option<&Look>,
    ) -> bool {
        if note.is_none() && self.anchor.is_some() {
            return false;
        }
        if !self.preference.is_empty() && self.preference != preference(i) {
            return false;
        }
        let sample = note.map(|(_, s)| s).unwrap_or_default();
        let named = |look: &Look| {
            let share = look.names.get(self.hue).copied().unwrap_or_default();
            share >= if self.hue == "無彩色" { 0.6 } else { 0.12 }
        };
        if !self.hue.is_empty()
            && !sample.colors().any(|c| self.hue == Sample::hue(c))
            && !look.is_some_and(named)
        {
            return false;
        }
        if !self.light.is_empty() {
            let Some(l) = sample.light().or(look.map(|v| f64::from(v.light))) else {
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
                "insight",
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
                if !self.matches(i, Some((n, sample(n.id))), None) {
                    return None;
                }
                let Some((id, opposite)) = self.anchor.as_ref().map(|a| (a.0, a.1)) else {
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
                        ("好き", "苦手") => why.push("好みは逆（好きと苦手）"),
                        ("苦手", "好き") => why.push("好みは逆（苦手と好き）"),
                        _ => return None,
                    }
                }
                Some((n, why.join("・")))
            })
            .collect()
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
        assert!(Search::default().matches(&i, None, None));
        assert!(!search.matches(&i, Some((&n, sample)), None));
        let m = Item::new(KeyId(K::Measurement, 1), None);
        sample.measure(&m.clone().with("method", V::Text("#0000FF の面積".into())));
        assert!(search.matches(&i, Some((&n, sample)), None));
        sample.measure(
            &m.with("method", V::Text("平均の明るさ".into()))
                .with("result", V::Number(85.)),
        );
        assert!(!search.matches(&i, Some((&n, sample)), None));
        assert_eq!(sample.light(), Some(0.85));
        sample.rgb = Some([1., 0., 0.]);
        for hue in ["青", "赤"] {
            let by_color = Search {
                hue,
                ..Search::default()
            };
            assert!(by_color.matches(&i, Some((&n, sample)), None));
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
