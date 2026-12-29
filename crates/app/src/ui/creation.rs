use super::*;
use crate::ui::widgets::Choices as _;
use std::{path::Path, sync::mpsc};
const DUP: &str = "同じ名前のフォルダがあります。作品名を変えてください。";
const MISSING: &str = "保存先が見つかりません。";
const BAD: &str = "ここには保存できません。";
const LARGE: &str = "作品が大きすぎます。幅か高さを小さくしてください。";
pub(super) fn folder_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .scan(0, |bytes, c| {
            *bytes += c.len_utf8();
            (*bytes <= 250).then_some(c)
        })
        .collect();
    if s.ends_with(['.', ' ']) {
        s.push('_')
    }
    let first = s.split('.').next().unwrap().trim_end().to_ascii_uppercase();
    if matches!(
        first.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        first
            .strip_prefix(prefix)
            .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n))
    }) {
        s.insert(0, '_')
    }
    s
}
#[derive(Default)]
pub(super) struct Form {
    pub manual: bool,
    worker: Option<mpsc::Sender<Check>>,
    pub pending: Option<mpsc::Receiver<Answer>>,
    pub submit: bool,
    pub checked: String,
    pub duplicate: bool,
    suggestion: Option<String>,
    pub size: bool,
}
type Answer = (Result<String, &'static str>, Option<String>);
struct Check {
    name: String,
    auto: bool,
    reply: mpsc::Sender<Answer>,
}
fn inspect(
    dir: &Path,
    default: bool,
    name: &str,
    auto: bool,
    probe_write: bool,
) -> Result<String, &'static str> {
    if default && !dir.exists() {
        fs::create_dir_all(dir).map_err(|_| BAD)?;
    }
    let mut value = name.to_owned();
    if auto {
        for n in 1u64.. {
            value = format!("作品{n}");
            match works::unique(dir, &value) {
                Ok(candidate) if candidate == value => break,
                Ok(_) => continue,
                Err(works::UniqueIssue::Read(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(MISSING);
                }
                Err(_) => return Err(BAD),
            }
        }
    }
    let folder = folder_name(&value);
    if !probe_write {
        // 書き込みは最初に試してある。打つたびに保存先へ書かない。
        return match works::unique(dir, &folder) {
            Ok(free) if free != folder => Err(DUP),
            Ok(_) => Ok(value),
            Err(works::UniqueIssue::Name(_)) if value.trim().is_empty() => Ok(value),
            Err(works::UniqueIssue::Read(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(MISSING)
            }
            Err(_) => Err(BAD),
        };
    }
    let check = works::inspect(dir, &folder, false, ".theorenderer");
    if check.parent == Some(works::PlaceIssue::Missing) {
        return Err(MISSING);
    }
    if check.parent.is_some() || (!value.trim().is_empty() && check.name.is_some()) {
        return Err(BAD);
    }
    if check.duplicate {
        return Err(DUP);
    }
    Ok(value)
}
#[test]
fn inspect_after_replacement() {
    let dir = super::tests::root();
    fs::create_dir(dir.join("Spring_")).unwrap();
    for probe in [true, false] {
        assert_eq!(inspect(&dir, false, "spring?", false, probe), Err(DUP));
        assert_eq!(inspect(&dir, false, "", false, probe).unwrap(), "");
        assert_eq!(inspect(&dir, false, "春", false, probe).unwrap(), "春");
        assert_eq!(
            inspect(&dir.join("無い"), false, "春", false, probe),
            Err(MISSING)
        );
    }
    assert_eq!(inspect(&dir, false, "", true, true).unwrap(), "作品1");
    fs::create_dir(dir.join("作品1")).unwrap();
    assert_eq!(inspect(&dir, false, "", true, true).unwrap(), "作品2");
}
fn path_line(ui: &mut Ui, path: &Path, small: bool) {
    let full = path.display().to_string();
    let font = FontId::proportional(if small { 12. } else { 14. });
    let mut text = full.clone();
    let chars: Vec<_> = full.chars().collect();
    let mut n = chars.len().min(100);
    while n > 4
        && ui
            .painter()
            .layout_no_wrap(text.clone(), font.clone(), DARK)
            .size()
            .x
            > ui.available_width() - 4.
    {
        n -= 1;
        text = chars[..n / 3]
            .iter()
            .chain([&'…'])
            .chain(&chars[chars.len() - n + n / 3..])
            .collect();
    }
    ui.add(
        Label::new(RichText::new(text).font(font))
            .truncate()
            .selectable(false),
    )
    .on_hover_text(full);
}
pub(super) fn select(r: &Response, len: usize) {
    r.request_focus();
    if let Some(mut state) = TextEdit::load_state(&r.ctx, r.id) {
        state.cursor.set_char_range(Some(text::CCursorRange::two(
            text::CCursor::new(0),
            text::CCursor::new(len),
        )));
        state.store(&r.ctx, r.id);
    }
}
/// 次の新しい作品で初めに出す、前の作品の大きさと筆。読めなければ最初の値に戻す。
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Last {
    pub(super) size: (u32, u32),
    pub(super) white: bool,
    pub(super) brush: theo_core::Brush,
}
impl Default for Last {
    fn default() -> Self {
        Self {
            size: (1920, 1080),
            white: true,
            brush: Default::default(),
        }
    }
}
impl Last {
    pub(super) fn load(config: &Path) -> Self {
        fs::read(config.join("last.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    // 残せなくても作品には響かないので、知らせない。
    pub(super) fn save(&self, config: &Path) {
        let tmp = config.join("last.tmp");
        let _ = fs::create_dir_all(config)
            .and_then(|_| fs::write(&tmp, serde_json::to_vec(self)?))
            .and_then(|_| fs::rename(tmp, config.join("last.json")));
    }
    pub(super) fn keep_brush(config: &Path, brush: &theo_core::Brush) {
        let brush = theo_core::Brush {
            erase: false,
            ..brush.clone()
        };
        Self {
            brush,
            ..Self::load(config)
        }
        .save(config);
    }
}

impl Studio {
    pub(super) fn inspect(&mut self, place: bool) {
        let name = self.name.clone();
        let auto = place && !self.form.manual;
        self.form.checked = name.clone();
        self.form.duplicate = false;
        self.error.clear();
        let (tx, rx) = mpsc::channel();
        self.form.pending = Some(rx);
        if place {
            let dir = self.location.clone();
            let default = dir == self.projects && !self.remembered;
            let (send, requests) = mpsc::channel::<Check>();
            self.form.worker = Some(send);
            std::thread::spawn(move || {
                let mut tested = false;
                while let Ok(mut check) = requests.recv() {
                    for newer in requests.try_iter() {
                        check = newer;
                    }
                    let result = inspect(&dir, default, &check.name, check.auto, !tested);
                    tested |= result.is_ok();
                    let suggestion = if result == Err(DUP) {
                        inspect(&dir, false, "", true, false).ok()
                    } else {
                        None
                    };
                    let _ = check.reply.send((result, suggestion));
                }
            });
        }
        if let Some(worker) = &self.form.worker {
            let _ = worker.send(Check {
                name,
                auto,
                reply: tx,
            });
        }
    }
    fn too_large(&self) -> bool {
        let (w, h) = (self.width, self.height);
        let (dim, bytes) = self
            .gpu
            .as_ref()
            .map(|g| {
                let l = g.state.device.limits();
                (
                    l.max_texture_dimension_2d,
                    l.max_storage_buffer_binding_size,
                )
            })
            .unwrap_or((8192, 128 << 20));
        w.max(h) > dim || u64::from(w.next_multiple_of(64)) * u64::from(h) * 4 > bytes
    }
    pub(super) fn creation(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(rx) = &self.form.pending {
            match rx.try_recv() {
                Ok((Ok(name), _)) => {
                    if !self.form.manual && self.name == self.form.checked && self.name != name {
                        self.name = name;
                        self.form.checked = self.name.clone();
                        self.focus = true;
                    }
                    self.form.pending = None;
                }
                Ok((Err(e), suggestion)) => {
                    self.form.suggestion = suggestion;
                    self.form.duplicate = e == DUP;
                    self.error = e.into();
                    self.form.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(10))
                }
                Err(_) => {
                    self.error = BAD.into();
                    self.form.pending = None;
                }
            }
        }
        if self.creating.is_some() {
            ui.disable()
        }
        ui.spacing_mut().interact_size.y = 28.;
        ui.spacing_mut().item_spacing = vec2(8., 6.);

        ui.heading("新しい作品");
        ui.separator();
        let submit = ctx.input(|i| i.key_pressed(Key::Enter))
            && !self.ime
            && !self.picker.busy()
            && self.creating.is_none();
        let label = ui.label("作品名");
        let r = ui
            .add_sized(
                [410., 30.],
                TextEdit::singleline(&mut self.name).align(Align2::LEFT_CENTER),
            )
            .labelled_by(label.id);
        if r.has_focus() {
            ui.painter().rect_stroke(
                r.rect,
                2,
                ui.visuals().widgets.active.bg_stroke,
                StrokeKind::Inside,
            );
        }
        let mut submit = submit
            && (r.has_focus()
                || r.lost_focus()
                || self.focus
                || ctx.memory(|m| m.focused().is_none()));
        if self.focus {
            select(&r, self.name.chars().count());
            self.focus = false
        }
        if r.changed() || self.name != self.form.checked {
            self.form.manual = true;
            self.form.submit = false;
            self.inspect(false);
        }
        if self.form.duplicate {
            ui.horizontal(|ui| {
                ui.colored_label(
                    RED,
                    format!("「{}」は使用済みです。", fitted(ui, &self.name, 170., 13.)),
                );
                if let Some(next) = &self.form.suggestion
                    && ui.button(format!("「{next}」を使う")).clicked()
                {
                    self.name = next.clone();
                    self.form.manual = false;
                    self.focus = true;
                    self.inspect(false);
                }
            });
        }
        // 撮影時も作成、重複の確認、フォルダ選択には実際の場所を使う。
        let location = self.location.as_path();
        #[cfg(any(test, feature = "replay"))]
        let location = if self.capture_location {
            Path::new("作品")
        } else {
            location
        };
        ui.label("保存先");
        ui.horizontal(|ui| {
            Frame::new()
                .fill(PAPER)
                .stroke(Stroke::new(1., Color32::GRAY))
                .inner_margin(5)
                .show(ui, |ui| {
                    ui.set_width(348.);
                    ui.set_height(18.);
                    path_line(ui, location, false);
                });
            if folder_button(ui, "保存先を変更").clicked() {
                self.picker.start(Purpose::Create, self.location.clone())
            }
        });
        path_line(ui, &location.join(folder_name(&self.name)), true);
        if !self.error.is_empty() && !self.form.duplicate {
            ui.colored_label(
                RED,
                format!(
                    "「{}」{}",
                    fitted(ui, &location.display().to_string(), 162., 13.),
                    self.error
                ),
            );
        }
        ui.label("大きさ");
        let sizes = [
            (1920, 1080),
            (1280, 720),
            (3840, 2160),
            (1080, 1920),
            (1080, 1080),
        ];
        let current = (self.width, self.height);
        ui.horizontal(|ui| {
            for (name, w, h) in [
                ("横", 1920, 1080),
                ("縦", 1080, 1920),
                ("正方形", 1080, 1080),
                ("ドット絵", 320, 240),
                ("動画", 1280, 720),
            ] {
                let (rect, hit) = ui.allocate_exact_size(vec2(74., 64.), Sense::click());
                #[cfg(feature = "replay")]
                crate::ui::replay::mark(name, &hit);
                hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                let selected = current == (w, h);
                if hit.hovered() || hit.has_focus() {
                    ui.painter().rect_filled(rect, 3, PANEL);
                }
                let shape = vec2(w as f32, h as f32) * (32. / w.max(h) as f32);
                ui.painter().rect_stroke(
                    Rect::from_center_size(rect.center() - vec2(0., 10.), shape),
                    1,
                    Stroke::new(1.5, if selected { RED } else { DARK }),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center_bottom() - vec2(0., 3.),
                    Align2::CENTER_BOTTOM,
                    name,
                    FontId::proportional(13.),
                    DARK,
                );
                if hit.clicked() {
                    (self.width, self.height) = (w, h);
                    if hit.double_clicked() && !self.picker.busy() && !self.ime {
                        self.form.submit = true;
                    }
                }
                hit.on_hover_text(format!("{w} × {h} px"));
            }
        });
        let size = |(w, h)| format!("{w} × {h} px");
        ui.horizontal(|ui| {
            let combo = ComboBox::from_id_salt("preset")
                .width(138.)
                .selected_text(if sizes.contains(&current) {
                    size(current)
                } else {
                    "指定した大きさ".into()
                })
                .show_ui(ui, |ui| {
                    for pair in sizes {
                        if ui.choice(pair == current, size(pair)).clicked() {
                            (self.width, self.height) = pair;
                        }
                    }
                });
            ui.ctx()
                .accesskit_node_builder(combo.response.id, |n| n.set_label("大きさ"));
            for (label, v) in [
                ("幅（px）", &mut self.width),
                ("高さ（px）", &mut self.height),
            ] {
                let l = ui.label(label);
                let number = ui
                    .add_sized(
                        [61., 28.],
                        widgets::number(label, DragValue::new(v).range(1..=99999)),
                    )
                    .labelled_by(l.id);
                if number.has_focus() || number.lost_focus() {
                    submit = false;
                }
                if number.has_focus() {
                    ui.painter().rect_stroke(
                        number.rect,
                        2,
                        Stroke::new(2., RED),
                        StrokeKind::Inside,
                    );
                }
            }
        });
        self.form.size = self.too_large();
        if self.form.size {
            ui.colored_label(RED, LARGE);
        }
        ui.horizontal(|ui| {
            ui.label("背景");
            ui.radio_value(&mut self.white, true, "白");
            ui.radio_value(&mut self.white, false, "透明");
        });
        ui.separator();
        let action = if self.name.trim().is_empty() {
            "作成".to_string()
        } else {
            format!(
                "「{}」を作成",
                fitted(ui, &self.name, ui.available_width() - 210., 14.)
            )
        };
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let button = (ui
                .painter()
                .layout_no_wrap(action.clone(), FontId::proportional(14.), WHITE)
                .size()
                .x
                + 30.)
                .max(110.);
            ui.add_space((w - button - 96.).max(0.));
            let b = ui.add_sized([button, 30.], crate::ui::widgets::primary_button(&action));
            #[cfg(feature = "replay")]
            replay::mark(&action, &b);
            if b.clicked() || submit {
                self.form.submit = true;
            }
            if ui
                .add_sized([88., 30.], Button::new("キャンセル"))
                .clicked()
            {
                self.dialog = None;
                self.error.clear();
                self.form.submit = false;
            }
        });
        if self.creating.is_some() {
            ui.label(format!(
                "「{}」を作成中…",
                fitted(ui, &self.name, 280., 13.)
            ));
        }
        if self.form.submit && self.name.trim().is_empty() {
            self.name = "作品1".into();
            self.form.manual = false;
            self.inspect(true);
        }
        if self.form.submit && self.form.pending.is_none() {
            self.form.submit = false;
            if !self.form.size
                && !self.name.trim().is_empty()
                && self.error.is_empty()
                && self.creating.is_none()
            {
                if let Err(e) = self.create() {
                    self.error = e;
                }
                ctx.request_repaint();
            }
        }
    }
}

pub(super) fn folder_button(ui: &mut Ui, name: &str) -> Response {
    let b = ui.add_sized([38., 30.], Button::new(""));
    ui.ctx().accesskit_node_builder(b.id, |n| n.set_label(name));
    let p = ui.painter();
    let a = b.rect.center() - vec2(9., 6.);
    p.rect_stroke(
        Rect::from_min_size(a, vec2(18., 13.)),
        2,
        Stroke::new(1.5, DARK),
        StrokeKind::Inside,
    );
    p.rect_filled(Rect::from_min_size(a - vec2(0., 2.), vec2(8., 3.)), 1, DARK);
    p.line_segment(
        [a + vec2(0., 4.), a + vec2(18., 4.)],
        Stroke::new(1.5, DARK),
    );
    b.on_hover_text(name)
}
