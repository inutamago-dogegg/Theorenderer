use super::*;
use std::io;
mod job;
mod picture;
use job::Job;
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
    reveal_cleanup: bool,
    options: Option<Options>,
    media: MediaLengths,
    location: PathBuf,
    picker: Picker,
    job: Option<Job>,
    notice: String,
    output_error: String,
    loose: Option<(bool, Vec<(String, u64)>)>,
    preview: AssetPreview,
    picture: picture::Picture,
    thumbnail: Option<TextureHandle>,
    began: Option<std::time::Instant>,
}
impl PanelState {
    pub(super) fn cleanup(&mut self) {
        self.open = true;
        self.reveal_cleanup = true;
    }
    pub fn label(&self) -> &'static str {
        match self.job.as_ref().map(|j| &j.result) {
            Some(None) => "書き出し中",
            Some(Some(Err(_))) => "書き出し中断",
            Some(Some(Ok(()))) => "書き出し完了",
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
                    ui.add(
                        ProgressBar::new(fraction)
                            .desired_width((ui.available_width() - 158.).max(48.))
                            .fill(DARK),
                    );
                    if let Some(start) = self.began.filter(|_| completed > 0 && completed < total) {
                        let seconds = (start.elapsed().as_secs_f64() * (total - completed) as f64
                            / completed as f64)
                            .ceil() as u64;
                        ui.label(format!("残り 約{seconds}秒"));
                    } else {
                        ui.label("残り —");
                    }
                    let cancel = ui.button("×");
                    ui.ctx()
                        .accesskit_node_builder(cancel.id, |n| n.set_label("書き出しを取りやめる"));
                    if cancel.on_hover_text("書き出しを取りやめる").clicked() {
                        job.cancel()
                    }
                });
                return;
            }
            Some(Ok(())) => {
                if let Some(image) = job.first() {
                    let t = self.thumbnail.get_or_insert_with(|| {
                        ui.ctx()
                            .load_texture("書き出した絵", image.clone(), TextureOptions::LINEAR)
                    });
                    ui.image((t.id(), t.resolution_vec2()));
                }
            }
            Some(Err(e)) => {
                if e.kind() == io::ErrorKind::Interrupted {
                    ui.label("書き出しを中断しました");
                } else {
                    ui.colored_label(
                        RED,
                        match e.kind() {
                            io::ErrorKind::AlreadyExists => {
                                "同名のファイルがあり、書き出せません".into()
                            }
                            io::ErrorKind::InvalidData => e.to_string(),
                            _ => format!("書き出せません。{}", reason(e)),
                        },
                    );
                }
                if ui.button("続きから書き出す").clicked() {
                    self.began = Some(std::time::Instant::now());
                    job.resume()
                }
            }
        }
        if creation::folder_button(ui, "保存先を開く")
            .on_hover_text(display_location(&job.dir))
            .clicked()
        {
            let cmd = if cfg!(windows) {
                "explorer.exe"
            } else if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            };
            if let Err(e) = std::process::Command::new(cmd).arg(&job.dir).spawn() {
                self.output_error = format!("保存先を開けません。{}", reason(&e))
            }
        }
        ui.separator();
    }
}

pub(super) fn show(d: &mut Doc, ctx: &Context, config: &std::path::Path) -> bool {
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
            Err(e) => state.output_error = e,
            Ok(None) => (),
        }
    }
    if state.picker.busy() {
        ctx.request_repaint_after(Duration::from_millis(120))
    }
    if !state.open {
        state.picture = Default::default();
        state.media.known.retain(|_, len| len.is_some());
        return false;
    }
    if !state.settings_open() {
        state.picture = Default::default();
        Area::new(Id::unique("export-progress"))
            .anchor(Align2::RIGHT_TOP, vec2(-12., 54.))
            .show(ctx, |ui| {
                Frame::window(ui.style()).show(ui, |ui| {
                    flat_controls(ui);
                    ui.set_width((ctx.content_rect().width() - 60.).clamp(220., 380.));
                    state.progress(ui);
                });
            });
        return false;
    }
    let mut open = true;
    let mut copy = false;
    let mut state = std::mem::take(&mut d.export);
    let p = d.displayed();
    let addr = p.selected_stage().at("exportRange");
    let mut change = None;
    if state.location.as_os_str().is_empty() {
        state.location = d.path.join("書き出し");
        if let Some((path, options, folder)) = fs::read(config.join("export.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<(PathBuf, Options, PathBuf)>(&bytes).ok())
            && path == d.path
            && options.count().is_ok()
        {
            state.options = Some(options);
            state.location = folder;
        }
    }
    Window::new("書き出し")
        .open(&mut open)
        .default_pos(pos2((ctx.content_rect().right() - 840.).max(0.), 54.))
        .default_width((ctx.content_rect().width() - 48.).clamp(310., 810.))
        .default_height((ctx.content_rect().height() - 64.).clamp(200., 560.))
        .vscroll(true)
        .show(ctx, |ui| {
            flat_controls(ui);
            if state.job.is_some() {
                ui.horizontal_wrapped(|ui| state.progress(ui));
            }
            let width = ui.available_width();
            ui.horizontal_top(|ui| {
                let left = if width >= 620. {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(width - 370., 260.), Sense::hover());
                    Some(
                        ui.new_child(
                            UiBuilder::new()
                                .max_rect(rect)
                                .layout(Layout::top_down(Align::Min)),
                        ),
                    )
                } else {
                    None
                };
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let opt = state.options.get_or_insert_with(|| Options {
                        kind: Kind::Still,
                        start: 0.,
                        end: motion::duration(p),
                        fps: p
                            .fps
                            .map_or(30, |v| v.seconds().round() as u32)
                            .clamp(1, 120),
                        size: p.size(),
                        white: p.white,
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut opt.kind, Kind::Still, "今の一枚（PNG）");
                        ui.selectable_value(&mut opt.kind, Kind::Sequence, "連番（PNG）");
                        ui.selectable_value(&mut opt.kind, Kind::Movie, "動画（MP4）");
                    });
                    if opt.kind == Kind::Still {
                        ui.label(format!("今の位置　{:.3} 秒", p.workspace.time));
                    } else {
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
                        ui.horizontal_wrapped(|ui| {
                            ui.label("始まり");
                            let response = ui.add(
                                DragValue::new(&mut opt.start)
                                    .speed(0.01)
                                    .clamp_existing_to_range(false)
                                    .range(0.0..=86400.)
                                    .suffix(" 秒"),
                            );
                            dragging |= response.dragged();
                            ui.ctx().accesskit_node_builder(response.id, |n| {
                                n.set_label("書き出しの始まり")
                            });
                            ui.label("終わり");
                            let response = ui.add(
                                DragValue::new(&mut opt.end)
                                    .speed(0.01)
                                    .clamp_existing_to_range(false)
                                    .range(0.0..=86400.)
                                    .suffix(" 秒"),
                            );
                            dragging |= response.dragged();
                            ui.ctx().accesskit_node_builder(response.id, |n| {
                                n.set_label("書き出しの終わり")
                            });
                            let fps = ui
                                .add(DragValue::new(&mut opt.fps).range(1..=120).suffix(" 枚/秒"));
                            ui.ctx()
                                .accesskit_node_builder(fps.id, |n| n.set_label("1秒あたりの枚数"));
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
                        if let Ok(n) = opt.count() {
                            ui.label(format!("終わりの時刻を含めず {n} 枚"));
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("大きさ");
                        let width = ui.add(DragValue::new(&mut opt.size.0).range(1..=8192));
                        ui.ctx()
                            .accesskit_node_builder(width.id, |n| n.set_label("書き出しの幅"));
                        ui.label("×");
                        let height = ui.add(DragValue::new(&mut opt.size.1).range(1..=8192));
                        ui.ctx()
                            .accesskit_node_builder(height.id, |n| n.set_label("書き出しの高さ"));
                        if ui.button("原寸").clicked() {
                            opt.size = p.size()
                        }
                    });
                    if opt.kind == Kind::Movie {
                        ui.label("動画の背景　白");
                        if ui.button("透過連番に切り替える").clicked() {
                            opt.kind = Kind::Sequence;
                            opt.white = false;
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.label("背景");
                            ui.selectable_value(&mut opt.white, false, "透明");
                            ui.selectable_value(&mut opt.white, true, "白");
                        });
                    }
                    ui.separator();
                    ui.strong(if state.job.is_some() {
                        "次の保存先"
                    } else {
                        "保存先"
                    });
                    ui.horizontal(|ui| {
                        let location = display_location(&state.location);
                        ui.add_sized(
                            [(ui.available_width() - 50.).max(40.), 30.],
                            Label::new(&location).truncate(),
                        )
                        .on_hover_text(location);
                        if creation::folder_button(ui, "保存先を変える…").clicked() {
                            state.picker.start(Purpose::Open, state.location.clone())
                        }
                    });
                    if !state.output_error.is_empty() {
                        ui.colored_label(RED, &state.output_error);
                    }
                    match opt.count() {
                        Err(e) => {
                            ui.colored_label(RED, e.to_string());
                        }
                        Ok(_) => {
                            if ui
                                .add(
                                    Button::new(match opt.kind {
                                        Kind::Still => "一枚を書き出す",
                                        Kind::Sequence => "連番を書き出す",
                                        Kind::Movie => "動画を書き出す",
                                    })
                                    .frame(true),
                                )
                                .clicked()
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
                                        state.began = Some(std::time::Instant::now());
                                        state.thumbnail = None;
                                        state.job = Some(j);
                                        if let Ok(bytes) =
                                            serde_json::to_vec(&(&d.path, *opt, &state.location))
                                        {
                                            let _ = fs::create_dir_all(config).and_then(|_| {
                                                fs::write(config.join("export.json"), bytes)
                                            });
                                        }
                                        state.output_error.clear();
                                        ctx.request_repaint();
                                    }
                                    Err(e) => {
                                        state.output_error =
                                            format!("書き出せません。{}", reason(&e))
                                    }
                                }
                            }
                        }
                    }
                });
                if let Some(mut left) = left
                    && let Some(opt) = state.options
                {
                    state.picture.show(&mut left, p, d.revision, opt);
                }
            });
            if width < 620.
                && let Some(opt) = state.options
            {
                state.picture.show(ui, p, d.revision, opt);
            }
            ui.separator();
            ui.add_enabled_ui(!d.saving() && !d.waiting() && d.jobs.is_empty(), |ui| {
                if ui.button("素材ごと別の場所にコピー…").clicked() {
                    copy = true
                }
                let reveal = std::mem::take(&mut state.reveal_cleanup);
                let cleanup = CollapsingHeader::new("使っていない素材を片付ける")
                    .open(reveal.then_some(true))
                    .show(ui, |ui| {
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
                if reveal {
                    cleanup.header_response.scroll_to_me(Some(Align::Min));
                }
            });
            if !state.notice.is_empty() {
                ui.label(&state.notice);
            }
        });
    if let Some((op, dragging)) = change {
        if dragging {
            d.preview_ops(vec![op])
        } else {
            d.apply_ops(vec![op])
        }
    }
    state.open = open;
    d.export = state;
    copy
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
