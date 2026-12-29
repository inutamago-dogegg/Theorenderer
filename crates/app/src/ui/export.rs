use super::*;
use std::io;
mod job;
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

#[derive(Clone, Copy, PartialEq, Serialize)]
enum Kind {
    Still,
    Sequence,
    Movie,
}
#[derive(Clone, Copy, Serialize)]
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
    options: Option<Options>,
    media: MediaLengths,
    location: PathBuf,
    picker: Picker,
    job: Option<Job>,
    notice: String,
    loose: Option<(bool, Vec<(String, u64)>)>,
    preview: AssetPreview,
}
impl PanelState {
    pub fn label(&self) -> &'static str {
        match self.job.as_ref().map(|j| &j.result) {
            Some(None) => "書き出し中",
            Some(Some(Err(_))) => "書き出し中断",
            Some(Some(Ok(_))) => "書き出し完了",
            None => "書き出す",
        }
    }
    fn progress(&mut self, ui: &mut Ui) {
        let Some(job) = &mut self.job else { return };
        match &job.result {
            None => {
                let (n, encoding) = job.status();
                let verb = if encoding {
                    "動画に変換中"
                } else {
                    "書き出し中"
                };
                ui.strong(format!(
                    "{verb}　{n} / {} 枚　残り {} 枚",
                    job.total,
                    job.total - n
                ));
                ui.add(ProgressBar::new(n as f32 / job.total as f32));
                if ui.button("取りやめる").clicked() {
                    job.cancel()
                }
            }
            Some(Ok(_)) => {}
            Some(Err(e)) => {
                ui.label(if e.kind() == io::ErrorKind::Interrupted {
                    e.to_string()
                } else {
                    format!(
                        "書き出しが止まりました。{}",
                        match e.kind() {
                            io::ErrorKind::AlreadyExists =>
                                "同名のファイルを別の場所に移してください。".into(),
                            io::ErrorKind::InvalidData => e.to_string(),
                            _ => reason(e),
                        }
                    )
                });
                ui.label("開始時の絵と設定で再開　作品を閉じるか、次の書き出しを始めるまで");
                if ui.button("続きから書き出す").clicked() {
                    job.resume()
                }
            }
        }
        ui.add(Label::new(display_location(&job.dir)).wrap());
        ui.horizontal(|ui| {
            if let Some(Ok(Some(path))) = &job.result
                && ui.button("開く").clicked()
            {
                const FAILURE: &str = "ファイルを開けません。既定のアプリを確認してください。";
                self.notice = if !path.is_file() {
                    "書き出したファイルが見つかりません。".into()
                } else if crate::launch::launch(path, FAILURE).is_err() {
                    FAILURE.into()
                } else {
                    String::new()
                };
            }
            if ui.button("保存先を開く").clicked() {
                let cmd = if cfg!(windows) {
                    "explorer.exe"
                } else if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                if let Err(e) = std::process::Command::new(cmd).arg(&job.dir).spawn() {
                    self.notice = reason(&e)
                }
            }
        });
        ui.separator();
    }
}

pub(super) fn show(d: &mut Doc, ctx: &Context) -> bool {
    let state = &mut d.export;
    if let Some(job) = &mut state.job {
        job.poll();
        if job.result.is_none() {
            ctx.request_repaint_after(Duration::from_millis(120))
        }
    }
    if let Some((_, answer)) = state.picker.poll() {
        match answer {
            Ok(Some(path)) => state.location = path,
            Err(e) => state.notice = e,
            Ok(None) => (),
        }
    }
    if state.picker.busy() {
        ctx.request_repaint_after(Duration::from_millis(120))
    }
    if !state.open {
        state.media.known.retain(|_, len| len.is_some());
        return false;
    }
    let mut open = true;
    let mut copy = false;
    let mut state = std::mem::take(&mut d.export);
    let p = d.displayed();
    let addr = p.selected_stage().at("exportRange");
    let mut change = None;
    if state.location.as_os_str().is_empty() {
        state.location = d.path.join("書き出し")
    }
    Window::new("書き出し")
        .open(&mut open)
        .default_pos(pos2((ctx.content_rect().right() - 400.).max(0.), 54.))
        .default_width(380.)
        .default_height((ctx.content_rect().height() - 64.).clamp(200., 560.))
        .vscroll(true)
        .show(ctx, |ui| {
            state.progress(ui);
            let busy = state.job.as_ref().is_some_and(|j| j.result.is_none());
            if busy {
                if !state.notice.is_empty() {
                    ui.label(&state.notice);
                }
                return;
            }
            ui.scope(|ui| {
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
                        let fps =
                            ui.add(DragValue::new(&mut opt.fps).range(1..=120).suffix(" 枚/秒"));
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
                ui.add(Label::new(display_location(&state.location)).wrap());
                if ui.button("保存先を変える…").clicked() {
                    state.picker.start(Purpose::Open, state.location.clone())
                }
                match opt.count() {
                    Err(e) => {
                        ui.label(e.to_string());
                    }
                    Ok(_) => {
                        if ui
                            .button(match opt.kind {
                                Kind::Still => "一枚を書き出す",
                                Kind::Sequence => "連番を書き出す",
                                Kind::Movie => "動画を書き出す",
                            })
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
                                    state.job = Some(j);
                                    state.notice.clear();
                                    ctx.request_repaint();
                                }
                                Err(e) => state.notice = reason(&e),
                            }
                        }
                    }
                }
            });
            ui.separator();
            ui.add_enabled_ui(!d.saving() && !d.waiting() && d.jobs.is_empty(), |ui| {
                if ui.button("素材ごと別の場所にコピー…").clicked() {
                    copy = true
                }
                ui.collapsing("使っていない素材を片付ける", |ui| {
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
