use super::*;
use crate::ui::widgets::Choices as _;
use std::collections::BTreeMap;
use theo_core::{Brush, Media};

#[derive(Default)]
pub(super) struct Shelf {
    file: PathBuf,
    saved: BTreeMap<String, Brush>,
    name: String,
    base: Option<(String, Brush)>,
    samples: BTreeMap<String, (Brush, TextureHandle)>,
    warning: String,
    blocked: bool,
    tip: Option<std::sync::mpsc::Receiver<Option<Vec<u8>>>>,
}

fn presets(color: [u8; 3]) -> [(&'static str, Brush); 6] {
    let make = |diameter, opacity, media| Brush {
        diameter,
        opacity,
        color,
        media,
        erase: false,
    };
    let pen = Media {
        density: true,
        tilt: 0.55,
        ..Default::default()
    };
    [
        (
            "鉛筆",
            make(
                7.,
                215,
                Media {
                    grain: 0.84,
                    softness: 0.32,
                    speed: 0.18,
                    ..pen.clone()
                },
            ),
        ),
        (
            "ペン",
            make(
                12.,
                255,
                Media {
                    start: 9.,
                    end: 16.,
                    smooth: 0.65,
                    ..pen.clone()
                },
            ),
        ),
        (
            "マーカー",
            make(
                28.,
                145,
                Media {
                    square: true,
                    ..pen.clone()
                },
            ),
        ),
        (
            "水彩",
            make(
                38.,
                164,
                Media {
                    rim: 0.53,
                    grain: 0.23,
                    bleed: 0.14,
                    mix: 0.52,
                    ..pen.clone()
                },
            ),
        ),
        (
            "エアブラシ",
            make(
                72.,
                100,
                Media {
                    softness: 1.,
                    ..pen
                },
            ),
        ),
        (
            "ぼかし",
            make(
                40.,
                220,
                Media {
                    blur: 1.,
                    softness: 0.5,
                    ..Default::default()
                },
            ),
        ),
    ]
}
fn sample(b: &Brush) -> ColorImage {
    let mut e = Editor::new(Project::new("試し描き".into(), 128, 40).unwrap());
    let mut brush = b.clone();
    brush.diameter = brush.diameter.clamp(4., 23.);
    if brush.media.blur > 0. {
        e.workspace().brush.color = brush.color;
        e.workspace().brush.diameter = 12.;
        e.begin([12., 21.]).unwrap();
        e.line([116., 21.]).unwrap();
        e.finish(false);
    }
    e.workspace().brush = brush;
    for i in 0..=48 {
        let t = i as f32 / 48.;
        let p = [12. + 104. * t, 20. - 7. * (t * std::f32::consts::TAU).sin()];
        let force = Some(0.38 + 0.62 * (t * std::f32::consts::PI).sin());
        if i == 0 {
            e.begin_pressure(p, force).unwrap()
        } else {
            e.line_pressure(p, force).unwrap()
        }
    }
    e.finish(false);
    let layer = &e.project().layers()[0];
    let pixels: Vec<_> = (0..5120).map(|i| layer.pixel(i % 128, i / 128)).collect();
    ColorImage::from_rgba_unmultiplied([128, 40], pixels.as_flattened())
}

const TIPS: [(bool, &str); 2] = [(false, "丸"), (true, "角")];
struct Setting {
    name: &'static str,
    words: &'static str,
    range: std::ops::RangeInclusive<f32>,
    value: fn(&mut Brush) -> &mut f32,
}
const SETTINGS: [Setting; 13] = [
    Setting {
        name: "太さの筆圧感度",
        words: "pressure ひつあつ",
        range: -1.0..=1.,
        value: |b| &mut b.media.curve,
    },
    Setting {
        name: "入り",
        words: "いり taper start",
        range: 0.0..=120.,
        value: |b| &mut b.media.start,
    },
    Setting {
        name: "抜き",
        words: "ぬき taper end",
        range: 0.0..=120.,
        value: |b| &mut b.media.end,
    },
    Setting {
        name: "手ぶれ補正",
        words: "てぶれほせい smoothing stabilizer",
        range: 0.0..=1.,
        value: |b| &mut b.media.smooth,
    },
    Setting {
        name: "速いほど細く",
        words: "speed",
        range: 0.0..=1.,
        value: |b| &mut b.media.speed,
    },
    Setting {
        name: "縁の柔らかさ",
        words: "やわらかさ hardness softness",
        range: 0.0..=1.,
        value: |b| &mut b.media.softness,
    },
    Setting {
        name: "間隔",
        words: "かんかく spacing",
        range: 0.0..=1.,
        value: |b| &mut b.media.spacing,
    },
    Setting {
        name: "散布",
        words: "さんぷ scatter",
        range: 0.0..=1.,
        value: |b| &mut b.media.scatter,
    },
    Setting {
        name: "紙目",
        words: "かみめ grain texture",
        range: 0.0..=1.,
        value: |b| &mut b.media.grain,
    },
    Setting {
        name: "下の色と混ぜる",
        words: "mix blend",
        range: 0.0..=1.,
        value: |b| &mut b.media.mix,
    },
    Setting {
        name: "水彩の縁",
        words: "watercolor edge",
        range: 0.0..=1.,
        value: |b| &mut b.media.rim,
    },
    Setting {
        name: "にじみ",
        words: "bleed",
        range: 0.0..=1.,
        value: |b| &mut b.media.bleed,
    },
    Setting {
        name: "ぼかし",
        words: "blur",
        range: 0.0..=1.,
        value: |b| &mut b.media.blur,
    },
];
type Switch = (&'static str, &'static str, fn(&mut Brush) -> &mut bool);
const SWITCHES: [Switch; 2] = [
    ("筆圧を有効にする", "ひつあつ pressure", |b| {
        &mut b.media.ignore_pressure
    }),
    ("筆圧で濃さも変える", "density 筆圧", |b| {
        &mut b.media.density
    }),
];
impl Doc {
    pub(in crate::ui) fn brush_choices(&self, out: &mut commands::Choices, ctx: &Context) {
        let brush = &self.editor.project().workspace.brush;
        let shelf = &self.state.drawing.shelf;

        let ctx = ctx.clone();
        if shelf.tip.is_none() {
            out.run("先端の画像を選ぶ", "brush tip png", move |d| {
                d.tool(Key::B);
                d.state.drawing.shelf.pick_tip(ctx);
            });
        }
        out.run("筆を選ぶ", "ブラシ プリセット", |d| {
            d.tool(Key::B);
            d.solo = false;
            d.show_pane(doc::Tab::Settings);
            d.state.drawing.show_brushes = true;
        });
        if let Some((_, base)) = &shelf.base
            && brush != base
        {
            out.run("筆を元に戻す", "brush reset", |d| {
                if let Some((_, base)) = &d.state.drawing.shelf.base {
                    d.editor.workspace().brush = base.clone();
                }
            });
        }
        out.edit(
            "筆の名前",
            "別の名前で残す register brush",
            |d, ui, focus| {
                let shelf = &mut d.state.drawing.shelf;
                let b = &d.editor.project().workspace.brush;
                ui.label("筆の名前");
                let r = ui.add(TextEdit::singleline(&mut shelf.name).char_limit(32));
                if focus {
                    creation::select(&r, shelf.name.chars().count());
                }
                let name = shelf.name.trim().to_owned();
                let taken = shelf.saved.contains_key(&name)
                    || presets(b.color).iter().any(|(n, _)| *n == name);
                if ui
                    .add_enabled(
                        !shelf.blocked && !taken && !name.is_empty(),
                        Button::new("別の名前で残す"),
                    )
                    .clicked()
                {
                    shelf.save(name, b);
                }
                if !shelf.warning.is_empty() {
                    ui.colored_label(RED, &shelf.warning);
                }
            },
        );
        if let Some((name, base)) = &shelf.base
            && shelf.saved.contains_key(name)
            && brush != base
            && shelf.name.trim().is_empty()
            && !shelf.blocked
        {
            let name = name.clone();
            out.run(&format!("「{name}」に上書き"), "筆", move |d| {
                d.state
                    .drawing
                    .shelf
                    .save(name, &d.editor.project().workspace.brush)
            });
        }
        for (i, label) in ["R", "G", "B"].into_iter().enumerate() {
            out.edit(
                &format!("描画色　{label}"),
                "RGB",
                move |d, ui, focus| {
                    let r = ui.add(
                        DragValue::new(&mut d.editor.workspace().brush.color[i])
                            .prefix(format!("{label} "))
                            .update_while_editing(false),
                    );
                    if focus {
                        r.request_focus()
                    }
                },
            );
        }
        let ws = &self.editor.project().workspace;
        if !ws.palette.contains(&brush.color) {
            out.run("作品の色に追加", "palette swatch", |d| {
                let ws = d.editor.workspace();
                ws.palette.push(ws.brush.color);
            });
        }
        for &[r, g, b] in &ws.palette {
            out.run(
                &format!("作品の色　#{r:02X}{g:02X}{b:02X}"),
                "palette swatch",
                move |d| d.editor.workspace().brush.color = [r, g, b],
            );
        }
        for (name, brush) in shelf.available(brush.color) {
            out.run(
                &format!("筆　{name}"),
                "brush preset プリセット",
                move |d| {
                    d.state
                        .drawing
                        .shelf
                        .choose(&mut d.editor.workspace().brush, name, brush);
                    d.tool(Key::B);
                },
            );
        }
        for (square, name) in TIPS {
            out.run(&format!("筆の先端　{name}"), "brush tip", move |d| {
                let m = &mut d.editor.workspace().brush.media;
                m.tip.clear();
                m.square = square;
            });
        }
        let erase = brush.erase;
        let layer = &self.editor.project().layers()[self.selected_index()];
        if layer.dot_size(self.editor.project().size()).is_none()
            || !matches!(self.state.drawing.mode, "" | "grid")
        {
            out.edit(
                if erase {
                    "消しゴムの太さ"
                } else {
                    "ブラシの太さ"
                },
                "筆 ふとさ size diameter",
                |d, ui, focus| {
                    let b = &mut d.editor.workspace().brush;
                    ui.label(if b.erase {
                        "消しゴムの太さ"
                    } else {
                        "ブラシの太さ"
                    });
                    let r = ui.add(
                        DragValue::new(&mut b.diameter)
                            .range(1.0..=500.)
                            .suffix(" px")
                            .update_while_editing(false),
                    );
                    if focus {
                        r.request_focus()
                    }
                },
            );
        }
        out.edit(
            if erase {
                "消しゴムの不透明度"
            } else {
                "ブラシの不透明度"
            },
            "筆 opacity",
            |d, ui, focus| {
                let b = &mut d.editor.workspace().brush;
                ui.label(if b.erase {
                    "消しゴムの不透明度"
                } else {
                    "ブラシの不透明度"
                });
                let mut percent = (f64::from(b.opacity) * 100. / 255.).round();
                let r = ui.add(
                    DragValue::new(&mut percent)
                        .range(0.0..=100.)
                        .suffix("%")
                        .update_while_editing(false),
                );
                if focus {
                    r.request_focus()
                }
                if r.changed() {
                    b.opacity = (percent * 255. / 100.).round() as u8;
                }
            },
        );
        for (name, words, value) in SWITCHES {
            out.run(name, &format!("筆 ブラシ brush {words}"), move |d| {
                let v = value(&mut d.editor.workspace().brush);
                *v = !*v;
            });
        }
        for setting in SETTINGS {
            out.edit(
                setting.name,
                &format!("筆 ブラシ brush {}", setting.words),
                move |d, ui, focus| {
                    let b = &mut d.editor.workspace().brush;
                    let label = ui.label(setting.name);
                    let response = ui
                        .add(
                            DragValue::new((setting.value)(b))
                                .range(setting.range.clone())
                                .speed(0.01)
                                .update_while_editing(false),
                        )
                        .labelled_by(label.id);
                    if focus {
                        response.request_focus()
                    }
                },
            );
        }
    }
}
impl Shelf {
    fn available(&self, color: [u8; 3]) -> impl Iterator<Item = (String, Brush)> + use<> {
        self.saved
            .clone()
            .into_iter()
            .chain(presets(color).into_iter().map(|(n, b)| (n.to_owned(), b)))
    }
    fn choose(&mut self, b: &mut Brush, name: String, brush: Brush) {
        self.tip = None;
        *b = brush.clone();
        self.base = Some((name, brush));
    }
    fn load(file: PathBuf) -> Self {
        let mut shelf = Self {
            file,
            ..Default::default()
        };
        match fs::read(&shelf.file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            data => match data
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            {
                Some(saved) => shelf.saved = saved,
                None => {
                    shelf.blocked = true;
                    shelf.warning = "筆の一覧を開けません。".into();
                }
            },
        }
        shelf
    }
    fn save(&mut self, name: String, b: &Brush) {
        if self.blocked {
            return;
        }
        let disk = Self::load(self.file.clone());
        if disk.blocked || disk.saved != self.saved {
            self.warning = "筆の一覧が変わりました。作品を開き直して登録してください。".into();
            return;
        }
        let mut saved = self.saved.clone();
        saved.insert(name.clone(), b.clone());
        let tmp = self.file.with_extension("tmp");
        let result = fs::create_dir_all(self.file.parent().unwrap())
            .and_then(|_| fs::write(&tmp, serde_json::to_vec(&saved)?))
            .and_then(|_| fs::rename(tmp, &self.file));
        if result.is_ok() {
            self.saved = saved;
            self.base = Some((name, b.clone()));
            self.name.clear();
            self.warning.clear();
        } else {
            self.warning = "筆の保存に失敗しました。".into();
        }
    }
    fn preview(&mut self, ui: &mut Ui, key: &str, b: &Brush) {
        let (r, _) = ui.allocate_exact_size(vec2(128., 40.), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        if self.samples.get(key).is_none_or(|(old, _)| old != b) {
            let tex = ui
                .ctx()
                .load_texture("試し描き", sample(b), TextureOptions::LINEAR);
            self.samples.insert(key.into(), (b.clone(), tex));
        }

        let bg = if b.color.iter().map(|v| u16::from(*v)).sum::<u16>() > 540 {
            50
        } else {
            245
        };
        ui.painter().rect_filled(r, 4, Color32::from_gray(bg));
        ui.painter().image(
            self.samples[key].1.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }

    fn current(&mut self, ui: &mut Ui, b: &mut Brush) {
        ui.horizontal_wrapped(|ui| {
            self.preview(ui, "", b);
            if let Some((name, base)) = &self.base {
                let brush = ui.label(name.as_str());
                ui.ctx()
                    .accesskit_node_builder(brush.id, |n| n.set_description("選択中"));
                if b != base && ui.button("元に戻す").clicked() {
                    *b = base.clone();
                }
            } else {
                ui.label("今の筆");
            }
        });
    }

    fn pick_tip(&mut self, ctx: Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.tip = Some(rx);

        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("PNG", &["png"])
                .pick_file()
            {
                let _ = tx.send(render::brush_tip(&path));
            }
            ctx.request_repaint();
        });
    }
    fn panel(&mut self, ui: &mut Ui, b: &mut Brush) -> bool {
        let mut picked = false;
        ui.collapsing("筆を調整", |ui| {
            let mut pressure = !b.media.ignore_pressure;
            if crate::ui::widgets::toggle(ui, SWITCHES[0].0, &mut pressure).changed() {
                b.media.ignore_pressure = !pressure;
            }
            ui.add_enabled_ui(pressure, |ui| {
                crate::ui::widgets::toggle(ui, SWITCHES[1].0, &mut b.media.density)
            });
            for setting in SETTINGS {
                let value = (setting.value)(b);
                if setting.range == (0.0..=1.) {
                    let mut percent = *value * 100.;
                    if crate::ui::widgets::slider(ui, setting.name, &mut percent, 0.0..=100., "%")
                        .changed()
                    {
                        *value = percent / 100.;
                    }
                } else {
                    let length = setting.range.end() == &120.;
                    ui.add_enabled_ui(length || pressure, |ui| {
                        let suffix = if length { " px" } else { "" };
                        crate::ui::widgets::slider(
                            ui,
                            setting.name,
                            value,
                            setting.range.clone(),
                            suffix,
                        );
                    });
                }
            }
            let m = &mut b.media;
            ui.horizontal(|ui| {
                for (square, label) in TIPS {
                    if ui
                        .choice(m.tip.is_empty() && m.square == square, label)
                        .clicked()
                    {
                        m.tip.clear();
                        m.square = square;
                    }
                }
                if ui.choice(!m.tip.is_empty(), "先端の画像を選ぶ").clicked() {
                    self.pick_tip(ui.ctx().clone());
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("筆の名前");
            ui.add(
                TextEdit::singleline(&mut self.name)
                    .char_limit(32)
                    .desired_width(92.),
            )
            .labelled_by(label.id);
            let name = self.name.trim().to_owned();
            let taken =
                self.saved.contains_key(&name) || presets(b.color).iter().any(|(n, _)| *n == name);
            if taken {
                ui.label("この名前は使われています");
            }
            if ui
                .add_enabled(
                    !self.blocked && !taken && !name.is_empty(),
                    Button::new("別の名前で残す"),
                )
                .clicked()
            {
                self.save(name, b);
            }
        });
        if let Some((name, base)) = &self.base
            && self.saved.contains_key(name)
            && b != base
            && self.name.trim().is_empty()
            && ui.button(format!("「{name}」に上書き")).clicked()
        {
            self.save(name.clone(), b);
        }
        if !self.warning.is_empty() {
            ui.colored_label(RED, &self.warning);
        }
        ui.separator();
        let list = self.available(b.color);
        for (name, brush) in list {
            ui.horizontal(|ui| {
                let row = ui.scope(|ui| self.preview(ui, &name, &brush)).response;
                let selected = self.base.as_ref().is_some_and(|(key, _)| key == &name);
                if ui.add(Button::selectable(selected, &name).wrap()).clicked()
                    || row.interact(Sense::click()).clicked()
                {
                    self.choose(b, name, brush);
                    picked = true;
                }
            });
        }
        picked
    }
}
impl Doc {
    pub(in crate::ui) fn load_brushes(&mut self, config: &std::path::Path) {
        self.state.drawing.shelf = Shelf::load(config.join("brushes.json"));
    }
    pub(in crate::ui) fn brush_menu(&mut self, ui: &mut Ui) {
        let shelf = &mut self.state.drawing.shelf;
        let b = &mut self.editor.workspace().brush;
        if let Some(rx) = shelf.tip.take() {
            match rx.try_recv() {
                Ok(Some(tip)) => {
                    b.media.tip = tip;
                    shelf.warning.clear();
                }
                Ok(None) => {
                    shelf.warning = "先端の形を読み取れません。別のPNGを選んでください。".into()
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => shelf.tip = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        let button = ui.button("筆を選ぶ");
        if button.clicked() {
            self.state.drawing.show_brushes = !self.state.drawing.show_brushes;
        }
        let mut picked = false;
        let mut open = self.state.drawing.show_brushes;
        if open {
            let mut bounds = ui.ctx().content_rect();
            bounds.min.y = button.rect.bottom() + 8.;
            let height = (bounds.height() - 64.).max(160.);
            Window::new("筆")
                .open(&mut open)
                .constrain_to(bounds)
                .default_pos(bounds.right_top() - vec2(266., 0.))
                .default_width(258.)
                .default_height(height.min(462.))
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    shelf.current(ui, b);
                    ui.spacing_mut().slider_width = 78.;
                    ScrollArea::vertical()
                        .max_height(ui.available_height())
                        .show(ui, |ui| {
                            picked = shelf.panel(ui, b);
                        });
                });
        }
        self.state.drawing.show_brushes = open && !picked;
        if picked {
            self.tool(Key::B);
        }
    }

    pub(in crate::ui) fn close_brush_menu(&mut self) {
        self.state.drawing.show_brushes = false;
    }
}

pub(in crate::ui) fn wheel(ui: &mut Ui, ws: &mut theo_core::Workspace, hue: &mut f32) {
    let rgb = &mut ws.brush.color;
    wheel_rgb(ui, rgb, hue);
    palette(ui, ws);
}
pub(in crate::ui) fn wheel_rgb(ui: &mut Ui, rgb: &mut [u8; 3], hue: &mut f32) {
    use eframe::egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
    let (h, mut sat, mut value) = hsv_from_rgb(rgb.map(|v| v as f32 / 255.));
    if sat > 0. && value > 0. {
        *hue = h;
    }
    let size = ui
        .available_width()
        .min((ui.available_height() - 92.).clamp(88., 212.));
    let scale = size / 212.;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "色相環"));
    let center = rect.center();
    let square = Rect::from_center_size(center, Vec2::splat(120. * scale));
    let ring = response.id.with("ring");
    if let Some(pos) = response.interact_pointer_pos() {
        let delta = pos - center;
        if ui.input(|i| i.pointer.primary_pressed()) {
            ui.data_mut(|d| d.insert_temp(ring, !square.contains(pos)));
        }
        if ui.data(|d| d.get_temp::<bool>(ring)).unwrap_or(false) {
            *hue = (delta.angle() / std::f32::consts::TAU).rem_euclid(1.);
            if sat == 0. || value == 0. {
                sat = 1.;
                value = 1.;
            }
        } else {
            sat = ((pos.x - square.left()) / square.width()).clamp(0., 1.);
            value = ((square.bottom() - pos.y) / square.height()).clamp(0., 1.);
        }
        *rgb = rgb_from_hsv((*hue, sat, value)).map(|v| (255. * v).round() as u8);
    }
    let at = |h: f32| center + Vec2::angled(h * std::f32::consts::TAU) * 96. * scale;
    let color = |h, s, v| {
        let [r, g, b] = rgb_from_hsv((h, s, v)).map(|c| (255. * c).round() as u8);
        Color32::from_rgb(r, g, b)
    };
    for i in 0..240 {
        let h = i as f32 / 240.;
        ui.painter().line_segment(
            [at(h), at(h + 1. / 240.)],
            Stroke::new(16. * scale, color(h, 1., 1.)),
        );
    }
    let mut mesh = Mesh::default();
    for (p, c) in [
        (square.left_top(), Color32::WHITE),
        (square.right_top(), color(*hue, 1., 1.)),
        (square.left_bottom(), Color32::WHITE),
        (square.right_bottom(), color(*hue, 1., 1.)),
        (square.left_top(), Color32::TRANSPARENT),
        (square.right_top(), Color32::TRANSPARENT),
        (square.left_bottom(), Color32::BLACK),
        (square.right_bottom(), Color32::BLACK),
    ] {
        mesh.colored_vertex(p, c);
    }
    for i in [0, 4] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 2, i + 3);
    }
    ui.painter().add(mesh);
    for p in [
        at(*hue),
        square.min + vec2(sat, 1. - value) * square.width(),
    ] {
        for (w, c) in [(3., Color32::BLACK), (1.5, Color32::WHITE)] {
            ui.painter().circle_stroke(p, 5., Stroke::new(w, c));
        }
    }
    ui.horizontal(|ui| {
        for (label, v) in ["R", "G", "B"].into_iter().zip(rgb.iter_mut()) {
            ui.add_sized(
                [((ui.max_rect().width() - 16.) / 3.).clamp(32., 62.), 24.],
                crate::ui::widgets::number(label, DragValue::new(v).prefix(format!("{label} "))),
            );
        }
    });
}
fn palette(ui: &mut Ui, ws: &mut theo_core::Workspace) {
    let rgb = &mut ws.brush.color;
    if ui
        .add_enabled(!ws.palette.contains(rgb), Button::new("作品の色に追加"))
        .clicked()
    {
        ws.palette.push(*rgb);
    }
    ui.horizontal_wrapped(|ui| {
        for &[r, g, b] in &ws.palette {
            if ui
                .add_sized([24., 24.], Button::new("").fill(Color32::from_rgb(r, g, b)))
                .on_hover_text(format!("#{r:02X}{g:02X}{b:02X}"))
                .clicked()
            {
                *rgb = [r, g, b];
            }
        }
    });
}

#[cfg(test)]
pub(in crate::ui) fn setting_names() -> impl Iterator<Item = &'static str> {
    SETTINGS
        .into_iter()
        .map(|setting| setting.name)
        .chain(SWITCHES.into_iter().map(|(name, _, _)| name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brush_numbers_line_up_beside_wrapped_names() {
        use egui_kittest::kittest::Queryable as _;
        let mut shelf = Shelf::default();
        let mut brush = Brush::default();
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(246., 1200.))
            .with_context_setup(crate::ui::style)
            .build_ui(|ui| {
                shelf.panel(ui, &mut brush);
            });
        h.get_by_label("筆を調整").click();
        h.run();
        crate::ui::tests::aligned_numbers(
            &h,
            &[
                "太さの筆圧感度",
                "入り",
                "抜き",
                "手ぶれ補正",
                "下の色と混ぜる",
                "ぼかし",
            ],
        );
    }

    #[test]
    fn stale_or_broken_shelf_keeps_the_file() {
        let file = crate::ui::tests::root().join("brushes.json");
        let mut stale = Shelf::load(file.clone());
        let brush = Brush::default();
        Shelf::load(file.clone()).save("先に登録".into(), &brush);
        stale.save("別の筆".into(), &brush);
        assert!(!stale.warning.is_empty());
        assert_eq!(Shelf::load(file.clone()).saved["先に登録"], brush);
        fs::write(&file, b"{").unwrap();
        Shelf::load(file.clone()).save("別の筆".into(), &brush);
        assert_eq!(fs::read(file).unwrap(), b"{");
    }
    #[test]
    fn personal_brush_round_trip() {
        let file = crate::ui::tests::root().join("brushes.json");
        let mut shelf = Shelf::load(file.clone());
        let mut brush = presets([13, 72, 86])[3].1.clone();
        brush.media.tip = (0..1024).map(|i| (i % 256) as u8).collect();
        brush.media.scatter = 0.27;
        shelf.save("水紋".into(), &brush);
        let original = brush.clone();
        brush.media.grain = 0.72;
        shelf.save("砂浜".into(), &brush);
        brush.diameter = 73.;
        shelf.save("砂浜".into(), &brush);
        let other = Shelf::load(file);
        assert_eq!(other.saved["水紋"], original);
        assert_eq!(other.saved["砂浜"], brush);
    }
}
