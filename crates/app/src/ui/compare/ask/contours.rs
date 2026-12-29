use super::*;
use theo_core::drawing::XY;

const INVALID: &str = "輪郭を読み取れません。もう一度頼んでください。";
type Contour = Vec<Vec<XY>>;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct FrameKey {
    stage: Object,
    size: (u32, u32),
    time: f64,
}

impl FrameKey {
    pub(super) fn new(p: &Project) -> Self {
        Self {
            stage: p.selected_stage(),
            size: p.size(),
            time: p.workspace.time,
        }
    }
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) active: bool,
    pub(super) words: String,
    pub(super) key: Option<FrameKey>,
    candidates: Vec<Contour>,
    selected: usize,
    /// 欄を閉じている間に届き、まだ見ていない。
    pub(super) arrived: bool,
}

fn decode(text: &str, (w, h): (u32, u32)) -> Option<Vec<Contour>> {
    let mut candidates: Vec<Contour> = Vec::new();
    let mut count = 0;
    for row in ai::parse_contours(text).ok()?.into_edits() {
        if row.as_object()?.len() != 5
            || row["op"] != "set"
            || row["field"] != "contour"
            || !row.get("seconds")?.is_null()
        {
            return None;
        }
        let index = ["1", "2", "3", "4"]
            .iter()
            .position(|&n| row["target"] == n)?;
        if index == candidates.len() {
            candidates.push(Vec::new());
        }
        count += row["value"].as_array()?.len();
        if count > 2048 {
            return None;
        }
        let mut path: Vec<XY> = serde_json::from_value(row["value"].clone()).ok()?;
        for [x, y] in &mut path {
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            *x = x.clamp(0., f64::from(w));
            *y = y.clamp(0., f64::from(h));
        }
        path.dedup();
        if path.len() > 1 && path.first() == path.last() {
            path.pop();
        }
        let area: f64 = edges(&path).map(|([x, y], [u, v])| x * v - y * u).sum();
        if path.len() < 3 || area.abs() < f64::EPSILON {
            return None;
        }
        candidates.get_mut(index)?.push(path);
    }
    Some(candidates)
}

fn edges(path: &[XY]) -> impl Iterator<Item = (XY, XY)> + '_ {
    path.iter()
        .copied()
        .zip(path.iter().copied().cycle().skip(1))
}

fn contains(paths: &Contour, [x, y]: XY) -> bool {
    paths
        .iter()
        .flat_map(|path| edges(path))
        .filter(|&([a, b], [c, d])| (b > y) != (d > y) && x < (c - a) * (y - b) / (d - b) + a)
        .count()
        % 2
        == 1
}

pub(super) fn failure(e: &ai::Failure) -> String {
    match e {
        ai::Failure::Malformed => INVALID.into(),
        ai::Failure::Missing => e.message().into(),
        _ => trouble(e),
    }
}

impl Selection {
    pub(super) fn reset_reply(&mut self) {
        self.key = None;
        self.arrived = false;
        self.candidates.clear();
        self.selected = 0;
    }

    pub(super) fn available(&self) -> bool {
        !self.candidates.is_empty()
    }

    pub(super) fn receive(&mut self, text: &str, path: &Path) -> String {
        let Some(key) = self.key else {
            return INVALID.into();
        };
        let Some(candidates) = decode(text, key.size) else {
            return INVALID.into();
        };
        self.candidates = candidates;
        self.selected = 0;
        self.arrived = true;
        // 中止した返事は、途中までの輪郭が控えにあっても候補には戻さない。
        if Ask::write_new(&path.with_extension("contour"), b"1").is_err() {
            return ai::Failure::Storage.message().into();
        }
        String::new()
    }

    pub(super) fn restore(&mut self, key: FrameKey, text: &str, path: &Path) {
        if path.with_extension("contour").is_file()
            && let Some(candidates) = decode(text, key.size)
        {
            self.key = Some(key);
            self.candidates = candidates;
        }
    }

    pub(super) fn show(&mut self, d: &mut Doc, ui: &mut Ui) -> bool {
        if !self.available() {
            return false;
        }
        self.arrived = false;
        let now = FrameKey::new(d.editor.project());
        if let Some(key) = self.key.filter(|&key| key != now)
            && (key.stage, key.size) == (now.stage, now.size)
        {
            if primary(ui, &format!("頼んだ時の {:.2} 秒へ戻る", key.time)).clicked() {
                motion::seek(d, key.time);
            }
        } else if self.key != Some(now) || d.screen_id() != "canvas" {
            ui.label("頼んだ時のキャンバスと寸法に戻してください。");
        } else {
            if self.candidates.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for i in 0..self.candidates.len() {
                        ui.choose(&mut self.selected, i, format!("候補{}", i + 1));
                    }
                });
            }
            if primary(ui, "この囲みを使う").clicked() {
                if d.accept_contours(&self.candidates[self.selected]) {
                    self.active = false;
                    self.reset_reply();
                    self.words.clear();
                    return true;
                }
                d.status = INVALID.into();
            }
        }
        if ui.button("頼み直す").clicked() {
            self.reset_reply();
        }
        true
    }
}

impl Ask {
    /// 閉じている間に届いた囲みを、下の欄からすぐ開けるようにする。
    pub(in crate::ui) fn arrival(&mut self, ui: &mut Ui) {
        if !self.open && self.contour.arrived && ui.button("囲みの候補を見る").clicked() {
            self.open = true;
        }
    }
    #[cfg(any(test, feature = "replay"))]
    pub(in crate::ui) fn contours_ready(&self) -> bool {
        self.contour.available()
    }

    pub(in crate::ui) fn can_enclose(&self) -> bool {
        self.job.is_none() && self.pending.is_none() && !self.research.busy()
    }

    pub(in crate::ui) fn enclose(&mut self) {
        if !self.can_enclose() {
            return;
        }
        self.open = true;
        self.research.open = false;
        self.contour.active = true;
        self.picture = Default::default();
        self.input_focused = false;
        self.notes.clear();
        self.message.clear();
    }

    pub(in crate::ui) fn draw_contours(
        &mut self,
        p: &Project,
        painter: &Painter,
        image: Rect,
        pointer: Option<Pos2>,
        pressed: bool,
        flip: bool,
    ) -> bool {
        let list = &mut self.contour;
        if !self.open || !list.active || !list.available() || list.key != Some(FrameKey::new(p)) {
            return false;
        }
        let zoom = image.width() / p.size().0 as f32;
        let project = |[x, y]: XY| {
            pos2(
                if flip {
                    image.right() - x as f32 * zoom
                } else {
                    image.left() + x as f32 * zoom
                },
                image.top() + y as f32 * zoom,
            )
        };
        let hover = pointer.filter(|pos| image.contains(*pos)).and_then(|pos| {
            let x = if flip {
                image.right() - pos.x
            } else {
                pos.x - image.left()
            };
            let pt = [f64::from(x / zoom), f64::from((pos.y - image.top()) / zoom)];
            let n = list.candidates.len();
            (1..=n)
                .map(|i| (list.selected + i) % n)
                .find(|&i| contains(&list.candidates[i], pt))
        });
        if pressed && let Some(i) = hover {
            list.selected = i;
        }
        for (i, paths) in list.candidates.iter().enumerate() {
            if i == list.selected {
                continue;
            }
            let ink = if Some(i) == hover {
                RED.gamma_multiply(0.55)
            } else {
                WHITE
            };
            for path in paths {
                for (a, b) in edges(path) {
                    let line = [project(a), project(b)];
                    painter.line_segment(line, Stroke::new(2.5, Color32::BLACK));
                    painter.line_segment(line, Stroke::new(1.25, ink));
                }
            }
        }
        for path in &list.candidates[list.selected] {
            for (a, b) in edges(path) {
                let line = [project(a), project(b)];
                painter.line_segment(line, Stroke::new(4., WHITE));
                painter.line_segment(line, Stroke::new(2., RED));
            }
        }
        true
    }
}

#[test]
fn broken_or_oversized_contours_offer_no_selection() {
    use serde_json::json;
    let row = |n: usize, points: Vec<[i32; 2]>| json!({"op":"set","target":n.to_string(),"field":"contour","seconds":null,"value":points});
    let triangle = |n| row(n, vec![[-3, 0], [10, 0], [0, 8]]);
    let valid = json!({"edits":[triangle(1)]}).to_string();
    let shapes = decode(&valid, (8, 8)).unwrap();
    assert!(contains(&shapes[0], [1., 1.]));
    assert!(!contains(&shapes[0], [-1., 0.1]));
    for edits in [
        json!([]),
        json!([triangle(1), row(1, vec![[1, 2], [2, 2]])]),
        json!([row(1, vec![[1, 1], [2, 2], [3, 3]])]),
        json!([row(1, [[0, 0], [7, 0], [0, 7]].repeat(683))]),
        json!((1..=5).map(triangle).collect::<Vec<_>>()),
        json!([{"op":"set","target":"m1","field":"visible","seconds":null,"value":false}]),
    ] {
        assert!(decode(&json!({"edits":edits}).to_string(), (8, 8)).is_none());
    }
    assert!(decode(&valid[..valid.len() - 1], (8, 8)).is_none());
}
