use super::*;
use crate::ui::widgets::Choices as _;
use std::io;
mod job;
mod picture;
use job::Job;
pub(super) use job::resize;
use theo_core::{Op, Value};

#[derive(Default)]
struct MediaLengths {
    known: std::collections::HashMap<PathBuf, Option<f64>>,
    pending: Option<std::thread::JoinHandle<(PathBuf, io::Result<f64>)>>,
}
impl MediaLengths {
    fn end(&mut self, p: &Project, ctx: &Context) -> Option<(f64, bool)> {
        if self.pending.as_ref().is_some_and(|j| j.is_finished()) {
            let (path, result) = self.pending.take().unwrap().join().ok()?;
            self.known.insert(path, result.ok());
        }
        let mut end = 0_f64;
        let mut missing = false;
        for i in p
            .items(theo_core::Kind::Reference)
            .filter(|r| r.stage.is_none_or(|stage| stage == p.selected_stage()))
        {
            let Some(Value::Choice(kind)) = i.values.get("type") else {
                continue;
            };
            if kind == "sequence" {
                if let Some(Value::List(ids)) = i.values.get("frames") {
                    let delays = storage::clips::intervals(p, i, ids);
                    let fps = i
                        .values
                        .get("fps")
                        .and_then(|v| v.number().ok())
                        .unwrap_or(24.);
                    end = end.max(if delays.len() == ids.len() {
                        delays.iter().sum()
                    } else {
                        ids.len() as f64 / fps
                    });
                }
                continue;
            }
            if !matches!(kind.as_str(), "video" | "gif") {
                continue;
            }
            let Some(file) = i.link("asset").and_then(|id| p.asset_file(id).ok()) else {
                missing = true;
                continue;
            };
            let path = file.path().to_owned();
            if let Some(&len) = self.known.get(&path) {
                if let Some(len) = len {
                    end = end.max(len);
                } else {
                    missing = true;
                }
            } else {
                if self.pending.is_none() {
                    let gif = kind == "gif";
                    self.pending = Some(std::thread::spawn(move || {
                        let read = || -> io::Result<f64> {
                            let c = theo_media::Cancel::default();
                            if gif {
                                theo_media::gif(&path, &c)?
                                    .try_fold(0., |sum, pair| Ok(sum + pair?.1))
                            } else {
                                Ok(theo_media::Video::open(&path, c)?.info.duration)
                            }
                        };
                        let result = read();
                        (path, result)
                    }));
                }
                ctx.request_repaint_after(Duration::from_millis(50));
                return None;
            }
        }
        Some((end, missing))
    }
}

fn display_location(path: &std::path::Path) -> String {
    #[cfg(test)]
    {
        format!(
            "作品例/{}",
            path.file_name().unwrap_or_default().to_string_lossy()
        )
    }
    #[cfg(not(test))]
    {
        path.display().to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Kind {
    Still,
    Sequence,
    Movie,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Options {
    kind: Kind,
    start: f64,
    end: f64,
    fps: u32,
    size: (u32, u32),
    white: bool,
}
impl Options {
    fn new(p: &Project) -> Self {
        Options {
            // 動きを付けた作品は、動画から始める。
            kind: if motion::moves(p) {
                Kind::Movie
            } else {
                Kind::Still
            },
            start: 0.,
            end: motion::duration(p),
            fps: p
                .fps
                .map_or(30, |v| v.seconds().round() as u32)
                .clamp(1, 120),
            size: p.size(),
            white: p.white,
        }
    }

    fn count(&self) -> io::Result<u32> {
        let (w, h) = self.size;
        if w == 0 || h == 0 || w.max(h) > 8192 || self.fps == 0 || self.fps > 120 {
            return Err(io::Error::other("幅・高さは1～8192、毎秒1～120枚です。"));
        }
        if self.kind == Kind::Still {
            return Ok(1);
        }
        if self.kind == Kind::Movie && (!w.is_multiple_of(2) || !h.is_multiple_of(2)) {
            return Err(io::Error::other("動画の幅と高さを偶数にしてください。"));
        }
        let n = ((self.end - self.start) * self.fps as f64 - 1e-9).ceil();
        if !(1.0..=u32::MAX as f64).contains(&n) {
            return Err(io::Error::other(
                "終わりの時刻を始まりより後にしてください。",
            ));
        }
        Ok(n as u32)
    }
}

#[derive(Default)]
pub(super) struct PanelState {
    pub open: bool,
    shown: bool,
    #[cfg(test)]
    pub(super) bounds: Option<Rect>,
    options: Option<Options>,
    media: MediaLengths,
    location: PathBuf,
    picker: Picker,
    job: Option<Job>,
    job_stage: Option<String>,
    notice: String,
    output_error: String,
    loose: Option<(bool, Vec<(String, u64)>)>,
    preview: AssetPreview,
    picture: picture::Picture,
    cleanup: bool,
    focus_location: bool,
    requested: Option<&'static str>,
}
const FORMATS: [(Kind, &str, &str); 3] = [
    (Kind::Movie, "動画", "mp4 movie どうが"),
    (Kind::Sequence, "連番", "png sequence れんばん"),
    (Kind::Still, "一枚", "静止画 png still"),
];
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    if d.export.job.as_ref().is_some_and(|j| j.result.is_none()) {
        return;
    }
    for (kind, label, words) in FORMATS {
        out.run(
            &format!("書き出しの種類　{label}"),
            words,
            move |d| {
                let p = d.editor.project();
                d.export.options.get_or_insert_with(|| Options::new(p)).kind = kind;
                d.export.open = true;
            },
        );
    }
    out.run("書き出し　原寸", "original size", |d| {
        let p = d.editor.project();
        d.export.options.get_or_insert_with(|| Options::new(p)).size = p.size();
        d.export.open = true;
    });
    if d.export.options.is_none_or(|o| o.kind != Kind::Movie) {
        for (white, label) in [(true, "白"), (false, "透明")] {
            out.run(
                &format!("書き出しの背景　{label}"),
                "background",
                move |d| {
                    let p = d.editor.project();
                    d.export
                        .options
                        .get_or_insert_with(|| Options::new(p))
                        .white = white;
                    d.export.open = true;
                },
            );
        }
    }
    for (key, name, words) in [
        ("size.0", "書き出しの幅", "width 横 解像度"),
        ("size.1", "書き出しの高さ", "height 縦 解像度"),
        ("fps", "1秒あたりの枚数", "書き出し fps フレームレート"),
        ("start", "書き出しの始まり", "start"),
        ("end", "書き出しの終わり", "end"),
    ] {
        if !key.starts_with("size") && d.export.options.is_none_or(|o| o.kind == Kind::Still) {
            continue;
        }
        let label = if key == "fps" {
            format!("書き出し　{name}")
        } else {
            name.to_owned()
        };
        out.run(&label, words, move |d| {
            d.export.requested = Some(key);
            d.export.open = true;
        });
    }
}
impl PanelState {
    pub(super) fn stage_changed(&mut self) {
        self.options = None;
        self.picture = Default::default();
        self.location.clear();
        self.media = Default::default();
    }
    pub(super) fn cleanup(&mut self) {
        self.cleanup = true;
    }
    #[cfg(all(windows, feature = "replay"))]
    pub(super) fn walk_settings(&self, movie: bool) -> Option<((u32, u32), u32, u32)> {
        let o = self.options?;
        let kind = if movie { Kind::Movie } else { Kind::Still };
        (o.kind == kind && (!movie || o.start == 0.)).then_some((o.size, o.fps, o.count().ok()?))
    }
    pub fn label(&self) -> &'static str {
        match self.job.as_ref().map(|j| &j.result) {
            Some(None) => "書き出し中",
            Some(Some(Err(_))) => "書き出し中断",
            Some(Some(Ok(_))) => "書き出し完了",
            None => "書き出す",
        }
    }
    pub(super) fn settings_open(&self) -> bool {
        self.open && !self.job.as_ref().is_some_and(|j| j.result.is_none())
    }
    fn progress(&mut self, ui: &mut Ui) {
        let Some(job) = &mut self.job else { return };
        match &job.result {
            None => {
                let (n, encoding) = job.status();
                let completed = u64::from(n) + if encoding { u64::from(job.total) } else { 0 };
                let total = u64::from(job.total) * if job.movie { 2 } else { 1 };
                let fraction = completed as f32 / total as f32;
                ui.horizontal(|ui| {
                    // 切り替えのつまみに見えないよう、細い角の棒で溝を暗くする。
                    ui.scope(|ui| {
                        ui.visuals_mut().extreme_bg_color = Color32::from_gray(168);
                        ui.add(
                            ProgressBar::new(fraction)
                                .desired_width((ui.available_width() - 188.).max(32.))
                                .desired_height(8.)
                                .corner_radius(1)
                                .fill(DARK),
                        );
                    });
                    let step = if encoding { "変換" } else { "描画" };
                    ui.label(format!("{step} {n} / {} 枚", job.total));
                    if ui.button("中止").clicked() {
                        job.cancel()
                    }
                });
                return;
            }
            Some(Ok(saved)) => {
                let file = saved
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .and_then(|name| name.to_str())
                    .unwrap_or("000000.png");
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [(ui.available_width() - 135.).max(24.), 24.],
                        Label::new(file).truncate(),
                    )
                    .on_hover_text(file);
                    if ui.button("見る").clicked() {
                        let path = saved.clone().unwrap_or_else(|| job.dir.join(file));
                        const FAILURE: &str =
                            "ファイルを開けません。既定のアプリを確認してください。";
                        self.output_error = if !path.is_file() {
                            "書き出したファイルが見つかりません。".into()
                        } else if crate::launch::launch(&path, FAILURE).is_err() {
                            FAILURE.into()
                        } else {
                            String::new()
                        };
                    }
                    if ui.button("フォルダを開く").clicked() {
                        let cmd = if cfg!(windows) {
                            "explorer.exe"
                        } else if cfg!(target_os = "macos") {
                            "open"
                        } else {
                            "xdg-open"
                        };
                        if let Err(e) = std::process::Command::new(cmd).arg(&job.dir).spawn() {
                            self.output_error = format!("保存先を開けません。{}", reason(&e));
                        }
                    }
                });
            }
            Some(Err(e)) => {
                if e.kind() == io::ErrorKind::Interrupted {
                    ui.label("書き出しを中断しました");
                } else {
                    ui.colored_label(
                        RED,
                        match e.kind() {
                            io::ErrorKind::AlreadyExists => {
                                "同名のファイルを別の場所に移してください。".into()
                            }
                            io::ErrorKind::InvalidData => e.to_string(),
                            _ => format!("書き出せません。{}", reason(e)),
                        },
                    );
                }
                if ui.button("続きから書き出す").clicked() {
                    job.resume()
                }
            }
        }
        ui.separator();
    }
}

fn row(ui: &mut Ui, label: &str, values: impl FnOnce(&mut Ui)) {
    widgets::setting(ui, label, |ui, _| values(ui));
}

pub(super) fn show(d: &mut Doc, ctx: &Context, config: &std::path::Path) {
    // 右の欄は、後から開いた方だけを出す。
    if d.export.settings_open() && d.state.compare.ask.open {
        if d.export.shown {
            d.export.open = false;
        } else {
            d.state.compare.ask.open = false;
        }
    }
    d.export.shown = d.export.settings_open();
    if d.export.cleanup {
        let mut open = true;
        Window::new("未使用の素材を「退避した素材」に移す")
            .open(&mut open)
            .vscroll(true)
            .show(ctx, |ui| {
                let enabled = !d.saving() && !d.waiting() && d.jobs.is_empty();
                let state = &mut d.export;
                ui.add_enabled_ui(enabled, |ui| {
                    for (restore, label) in [
                        (false, "使っていない素材を見る"),
                        (true, "退避した素材を見る"),
                    ] {
                        if ui.button(label).clicked() {
                            match d.editor.loose_assets(&d.path, restore) {
                                Ok(files) => {
                                    state.preview = AssetPreview::default();
                                    state.loose = Some((restore, files));
                                    state.notice.clear()
                                }
                                Err(e) => state.notice = reason(&e),
                            }
                        }
                    }
                    if let Some((restore, files)) = &state.loose {
                        if files.is_empty() {
                            ui.add_enabled(
                                false,
                                Button::new(if *restore {
                                    "元に戻す　0件"
                                } else {
                                    "退避する　0件"
                                }),
                            );
                            return;
                        }
                        for (name, len) in files {
                            let folder = if *restore {
                                "退避した素材"
                            } else {
                                "assets"
                            };
                            let path = d.path.join(folder).join(name);
                            if ui
                                .button(format!("{}…　{len} バイト　中身を見る", &name[..12]))
                                .on_hover_text(name.as_str())
                                .clicked()
                            {
                                state.preview.start(path.clone());
                            }
                            state.preview.show(ui, &path);
                        }
                        let count = files.len();
                        let label = if *restore {
                            format!("{count} 件すべてを元に戻す")
                        } else {
                            format!("{count} 件すべてを「退避した素材」に移す")
                        };
                        if ui.button(label).clicked() {
                            state.notice =
                                match d.editor.move_loose_assets(&d.path, *restore, files) {
                                    Ok(()) => "移動しました。".into(),
                                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                                        "移動先に同名の素材があります。".into()
                                    }
                                    Err(e) => reason(&e),
                                };
                            state.loose = None;
                            state.preview = AssetPreview::default();
                        }
                    }
                });
                if !state.notice.is_empty() {
                    ui.label(&state.notice);
                }
            });
        d.export.cleanup = open;
    }
    let top = d
        .state
        .references
        .side_rect
        .filter(|r| r.left() >= d.rect.right() && r.is_positive())
        .map_or(46., |r| {
            (r.bottom() - ctx.content_rect().top() + 8.).max(46.)
        });
    let state = &mut d.export;
    if let Some(job) = &mut state.job {
        job.poll();
        if job.result.is_none() {
            ctx.request_repaint_after(Duration::from_millis(120))
        }
    }
    if let Some((_, answer)) = state.picker.poll() {
        match answer {
            Ok(Some(path)) => {
                state.location = path;
                state.output_error.clear();
            }
            Err(e) => {
                state.output_error = e;
                state.focus_location = true;
            }
            Ok(None) => (),
        }
    }
    if state.picker.busy() {
        ctx.request_repaint_after(Duration::from_millis(120))
    }
    if !state.open {
        state.picture = Default::default();
        state.media.known.retain(|_, len| len.is_some());
        return;
    }
    let panel_width = (ctx.content_rect().right() - d.rect.right() - 26.).clamp(140., 298.);
    if !state.settings_open() {
        state.picture = Default::default();
        Area::new(Id::unique("export-progress"))
            .anchor(Align2::RIGHT_TOP, vec2(-2., top))
            .show(ctx, |ui| {
                Frame::window(ui.style()).show(ui, |ui| {
                    ui.set_width(panel_width);
                    if let Some(name) = &state.job_stage {
                        ui.strong(name.as_str());
                    }
                    state.progress(ui);
                });
            });
        return;
    }
    let mut open = true;

    let mut state = std::mem::take(&mut d.export);
    let p = d.displayed();
    let addr = p.selected_stage().at("exportRange");
    let mut change = None;
    let stage = p.selected_stage();
    let multiple = p.items(theo_core::Kind::Stage).nth(1).is_some();
    let suffix = if stage == theo_core::FIRST {
        String::new()
    } else {
        format!("-{}", stage.1)
    };
    let settings_file = config.join(format!(
        "export-{:016x}{suffix}.json",
        Id::unique(&d.path).value()
    ));
    if state.location.as_os_str().is_empty() {
        state.location = d.path.join("書き出し");
        if let Some((path, options, folder)) = fs::read(&settings_file)
            .or_else(|e| {
                if stage == theo_core::FIRST {
                    fs::read(config.join("export.json"))
                } else {
                    Err(e)
                }
            })
            .ok()
            .and_then(|bytes| serde_json::from_slice::<(PathBuf, Options, PathBuf)>(&bytes).ok())
            && path == d.path
            && options.count().is_ok()
        {
            state.options = Some(options);
            state.location = folder;
        }
    }
    // 下端の一行は、タイムラインを開くと時間の帯の終わりになる。その時は下まで覆う。
    let foot = if d.state.motion.open { 0. } else { 30. };
    let height = (ctx.content_rect().height() - top - foot).max(120.);
    let _window = Window::new("書き出し")
        .open(&mut open)
        .anchor(Align2::RIGHT_TOP, vec2(0., top))
        .resizable(false)
        .title_bar(false)
        .frame(Frame::new().fill(PANEL))
        .fixed_size(vec2(panel_width + 16., height))
        .show(ctx, |ui| {
            // 後ろの設定が途中から見えないよう、右の列の下まで占める。
            ui.set_min_height(height);
            widgets::overlay_pane(ui, "書き出し", |ui| {
                ui.set_width(panel_width);
                if multiple {
                    ui.strong(p.stage_name(stage));
                }
                ui.spacing_mut().item_spacing.x = 3.;
                ui.spacing_mut().interact_size.x = 30.;
                ui.spacing_mut().button_padding.x = 2.;
                // 選んだ種類と違う物を前に書き出していても、その名前は並べない。
                let kind = state.options.as_ref().map(|o| o.kind);
                if state.job.as_ref().is_some_and(|job| match &job.result {
                    Some(Ok(saved)) => kind.is_none_or(|kind| match kind {
                        Kind::Movie => job.movie,
                        Kind::Sequence => saved.is_none(),
                        Kind::Still => !job.movie && saved.is_some(),
                    }),
                    _ => true,
                }) {
                    state.progress(ui);
                }
                // 今の設定と絵で書き出した動画は、名前のすぐ下で動かして見せる。
                let film = state
                    .options
                    .and_then(|opt| Some((state.job.as_ref()?.film(p, opt)?.to_owned(), opt)));
                if let Some((path, opt)) = &film {
                    state.picture.show(ui, p, d.revision, *opt, Some(path));
                    ui.separator();
                }
                ui.vertical(|ui| {
                    let opt = state.options.get_or_insert_with(|| Options::new(p));
                    row(ui, "種類", |ui| {
                        for (kind, label, _) in FORMATS.into_iter().rev() {
                            let _format = ui.choose(&mut opt.kind, kind, label);
                            #[cfg(feature = "replay")]
                            crate::ui::replay::mark(label, &_format);
                        }
                    });
                    if opt.kind != Kind::Still {
                        let saved = match p.read_value(&addr) {
                            Ok(Value::Vec2(range)) => Some(range),
                            _ => None,
                        };
                        let Some((media, missing)) = state.media.end(p, ctx) else {
                            ui.label("動画の長さを調べています。");
                            return;
                        };
                        let end = motion::picture_end(p).max(media);
                        [opt.start, opt.end] = saved.unwrap_or([0., end]);
                        let before = [opt.start, opt.end];
                        let mut dragging = false;
                        row(ui, "始まり", |ui| {
                            let response = ui.add(widgets::number(
                                "書き出しの始まり",
                                DragValue::new(&mut opt.start)
                                    .speed(0.01)
                                    .clamp_existing_to_range(false)
                                    .range(0.0..=86400.)
                                    .suffix(" 秒"),
                            ));
                            if state.requested == Some("start") {
                                response.request_focus();
                                state.requested = None;
                            }
                            dragging |= response.dragged();
                        });
                        row(ui, "終わり", |ui| {
                            let response = ui.add(widgets::number(
                                "書き出しの終わり",
                                DragValue::new(&mut opt.end)
                                    .speed(0.01)
                                    .clamp_existing_to_range(false)
                                    .range(0.0..=86400.)
                                    .suffix(" 秒"),
                            ));
                            if state.requested == Some("end") {
                                response.request_focus();
                                state.requested = None;
                            }
                            dragging |= response.dragged();
                        });
                        row(ui, "コマ数", |ui| {
                            let response = ui.add(widgets::number(
                                "1秒あたりの枚数",
                                DragValue::new(&mut opt.fps).range(1..=120).suffix(" 枚/秒"),
                            ));
                            if state.requested == Some("fps") {
                                response.request_focus();
                                state.requested = None;
                            }
                            if let Ok(n) = opt.count() {
                                ui.label(format!("{n} 枚"));
                            }
                        });
                        if missing {
                            ui.label("資料の長さを読み取れません。");
                        }
                        if saved.is_some() && opt.end + 1e-9 < end {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(format!(
                                    "作品は{}秒まであります",
                                    (end * 1000.).round() / 1000.
                                ));
                                if ui.button("作品の終わりに合わせる").clicked() {
                                    opt.end = end;
                                }
                            });
                        }
                        if before != [opt.start, opt.end] {
                            change = Some((
                                Op::Set(addr.clone(), Value::Vec2([opt.start, opt.end])),
                                dragging,
                            ));
                        }
                    }
                    row(ui, "大きさ", |ui| {
                        let response = ui.add(widgets::number(
                            "書き出しの幅",
                            DragValue::new(&mut opt.size.0).range(1..=8192),
                        ));
                        if state.requested == Some("size.0") {
                            response.request_focus();
                            state.requested = None;
                        }
                        ui.label("×");
                        let response = ui.add(widgets::number(
                            "書き出しの高さ",
                            DragValue::new(&mut opt.size.1).range(1..=8192),
                        ));
                        if state.requested == Some("size.1") {
                            response.request_focus();
                            state.requested = None;
                        }
                        if ui.button("原寸").clicked() {
                            opt.size = p.size();
                        }
                    });
                    row(ui, "背景", |ui| {
                        let movie = opt.kind == Kind::Movie;
                        let mut white = movie || opt.white;
                        ui.choose(&mut white, true, "白");
                        ui.add_enabled_ui(!movie, |ui| {
                            ui.choose(&mut white, false, "透明");
                        });
                        if !movie {
                            opt.white = white;
                        }
                    });
                    ui.separator();
                    let field = widgets::setting(ui, "保存先", |ui, _| {
                        let location = display_location(&state.location);
                        let r = ui
                            .add_sized(
                                [(ui.available_width() - 42.).max(32.), 28.],
                                Button::new(RichText::new(&location).color(DARK))
                                    .truncate()
                                    .fill(PAPER)
                                    .stroke(Stroke::new(
                                        1.,
                                        if state.output_error.is_empty() {
                                            Color32::GRAY
                                        } else {
                                            RED
                                        },
                                    )),
                            )
                            .on_hover_text(location);
                        let folder = creation::folder_button(ui, "保存先を変更");
                        if r.clicked() || folder.clicked() {
                            state.picker.start(Purpose::Open, state.location.clone());
                        }
                        r
                    });
                    if std::mem::take(&mut state.focus_location) {
                        field.request_focus();
                    }
                    if !state.output_error.is_empty() {
                        ui.colored_label(RED, &state.output_error);
                    }
                    match opt.count() {
                        Err(e) => {
                            ui.colored_label(RED, e.to_string());
                        }
                        Ok(_) => {
                            if ui
                                .horizontal(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().button_padding = vec2(12., 5.);
                                        primary(ui, "書き出す").clicked()
                                    })
                                    .inner
                                })
                                .inner
                            {
                                let mut settings = *opt;
                                if settings.kind == Kind::Still {
                                    settings.start = p.workspace.time
                                }
                                if settings.kind == Kind::Movie {
                                    settings.white = true
                                }
                                match Job::start(p.clone(), settings, &state.location) {
                                    Ok(j) => {
                                        state.job_stage = multiple.then(|| p.stage_name(stage));
                                        state.job = Some(j);
                                        if let Ok(bytes) =
                                            serde_json::to_vec(&(&d.path, *opt, &state.location))
                                        {
                                            let _ = fs::create_dir_all(config)
                                                .and_then(|_| fs::write(&settings_file, bytes));
                                        }
                                        state.output_error.clear();
                                        ctx.request_repaint();
                                    }
                                    Err(e) => {
                                        field.request_focus();
                                        ctx.request_repaint();
                                        state.output_error =
                                            format!("書き出せません。{}", reason(&e))
                                    }
                                }
                            }
                        }
                    }
                });
                if film.is_some() {
                } else if let Some(opt) = state.options
                    && (opt.kind != Kind::Still
                        || opt.size != p.size()
                        || opt.white != p.white
                        || d.screen_id() != "canvas"
                        || d.state.compare.view.mode().active())
                {
                    state.picture.show(ui, p, d.revision, opt, None);
                } else {
                    state.picture = Default::default();
                }
            });
        });
    #[cfg(test)]
    {
        state.bounds = _window.map(|w| w.response.rect);
    }
    if let Some((op, dragging)) = change {
        if dragging {
            d.preview_ops(vec![op])
        } else {
            d.apply_ops(vec![op])
        }
    }
    if !open {
        close_range(d, ctx.input(|i| i.key_pressed(Key::Escape)));
    }
    state.open = open;
    d.export = state;
}

#[derive(Default)]
struct AssetPreview {
    path: PathBuf,
    cancel: theo_media::Cancel,
    pending: Option<std::thread::JoinHandle<io::Result<theo_media::Frame>>>,
    texture: Option<TextureHandle>,
}
impl Drop for AssetPreview {
    fn drop(&mut self) {
        self.cancel.cancel()
    }
}
impl AssetPreview {
    fn start(&mut self, path: PathBuf) {
        *self = Self::default();
        self.pending = theo_media::thumbnail(path.clone(), 0., self.cancel.clone()).ok();
        self.path = path;
    }
    fn show(&mut self, ui: &mut Ui, path: &std::path::Path) {
        if self.path != path {
            return;
        }
        if self.pending.as_ref().is_some_and(|h| h.is_finished())
            && let Ok(Ok(frame)) = self.pending.take().unwrap().join()
        {
            let pixels = frame.pixels;
            let image = ColorImage::from_rgba_unmultiplied(
                [pixels.width() as usize, pixels.height() as usize],
                pixels.as_raw(),
            );
            self.texture = Some(ui.ctx().load_texture("素材", image, TextureOptions::LINEAR));
        }
        if let Some(t) = &self.texture {
            ui.add(
                eframe::egui::Image::new((t.id(), t.resolution_vec2()))
                    .max_width(ui.available_width()),
            );
        } else if self.pending.is_some() {
            ui.spinner();
            ui.ctx().request_repaint_after(Duration::from_millis(120));
        } else {
            ui.label("素材のプレビューを開けません。");
        }
        ui.add(Label::new(display_location(path)).wrap());
    }
}

#[cfg(feature = "replay")]
impl PanelState {
    pub(super) fn film_ready(&self) -> bool {
        self.picture.film_ready()
    }
}
#[cfg(test)]
impl PanelState {
    pub(super) fn picture_ready(&self) -> bool {
        self.picture.texture.is_some()
    }
    // 完了済みのジョブで進行中と中断時の表示だけを撮る。
    pub(super) fn pose_for_capture(&mut self, interrupted: bool) {
        let job = self.job.as_mut().unwrap();
        job.total = 180;
        job.result = interrupted.then(|| {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "完成したコマは保存先にあります。",
            ))
        });
    }
}

fn close_range(d: &mut Doc, cancelled: bool) {
    if !d.previewing_range() {
        return;
    }
    if cancelled {
        d.cancel_preview();
    } else {
        d.finish_field_change();
    }
}

#[test]
fn closing_export_keeps_the_last_range_but_escape_discards_it() {
    let p = Project::new("灯".into(), 64, 64).unwrap();
    let addr = p.selected_stage().at("exportRange");
    let mut d = Doc::new(crate::ui::tests::root().join("灯"), p, false);
    let range = Value::Vec2([0.1, 0.5]);
    d.preview_ops(vec![Op::Set(addr.clone(), range.clone())]);
    close_range(&mut d, false);
    d.preview_ops(vec![Op::Set(addr.clone(), Value::Vec2([0., 0.7]))]);
    close_range(&mut d, true);
    assert_eq!(d.editor.project().read_value(&addr).unwrap(), range);
}
