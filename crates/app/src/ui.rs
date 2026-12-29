#[cfg(test)]
macro_rules! shortcut {
    ($left:literal,$right:literal) => {
        if cfg!(target_os = "macos") {
            concat!($left, "⌘", $right)
        } else {
            concat!($left, "Ctrl+", $right)
        }
    };
}
use eframe::{egui::*, egui_wgpu, wgpu};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use theo_core::{
    Edit, Editor, Project,
    storage::{self, Mode},
};
mod elsewhere;
mod export;
mod incoming;
mod jobs;
mod registry;
mod widgets;
use registry::{REG, Registry};
mod bindings;
mod calculations;
mod commands;
mod compare;
mod creation;
mod gallery;
use theocore::works;
mod doc;
mod drawing;
mod fitting;
mod folder;
mod fonts;
mod motion;
mod nodes;
pub(crate) mod outside;
mod panels;
mod preview;
mod references;
mod scene;
mod sparks;
mod title;
mod transfer;
use doc::Doc;
use folder::{Picker, Purpose};
const SURROUND: Color32 = Color32::from_gray(103);
const TAB_PAD: f32 = 4.;
const DARK: Color32 = Color32::from_rgb(57, 57, 54);
const WHITE: Color32 = Color32::from_rgb(238, 237, 232);
const RED: Color32 = Color32::from_rgb(206, 49, 29);
const PAPER: Color32 = Color32::from_rgb(237, 234, 230);
const PANEL: Color32 = Color32::from_rgb(212, 208, 200);
fn setup() -> egui_wgpu::WgpuSetup {
    #[cfg(test)]
    render::wait_in_tests();
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = render::BACKENDS;
    if render::warp_only() {
        setup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            adapters
                .iter()
                .find(|a| render::is_warp(a) && surface.is_none_or(|s| a.is_surface_supported(s)))
                .cloned()
                .ok_or_else(|| {
                    "描画に必要なドライバーが見つかりません（Microsoft Basic Render Driver）。"
                        .into()
                })
        }));
    }
    setup.device_descriptor = Arc::new(|_| render::device_descriptor());
    #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
    if matches!(
        std::env::var("REPLAY_PHASE").as_deref(),
        Ok("brush" | "play")
    ) {
        setup.device_descriptor = Arc::new(|adapter| {
            let mut desc = render::device_descriptor();
            let flags =
                wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
            if adapter.features().contains(flags) {
                desc.required_features |= flags;
            }
            desc
        });
    }
    egui_wgpu::WgpuSetup::CreateNew(setup)
}
pub fn run() -> eframe::Result {
    if fonts::system().font_data.is_empty() {
        fonts::missing();
        return Err(eframe::Error::AppCreation(
            "Japanese font not found. Install Noto Sans CJK JP.".into(),
        ));
    }
    let opts = eframe::NativeOptions {
        clipboard_shortcuts: incoming::native_shortcuts(),
        viewport: ViewportBuilder::default()
            .with_inner_size([1280., 800.])
            .with_min_inner_size([960., 600.]),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup(),
            ..Default::default()
        },
        ..Default::default()
    };
    #[cfg(feature = "replay")]
    let opts = if env::var_os("THEORENDERER_REPLAY").is_some() {
        eframe::NativeOptions {
            viewport: if cfg!(windows) && env::var("REPLAY_PHASE").as_deref() == Ok("walk") {
                opts.viewport
                    .with_position([16., 16.])
                    .with_min_inner_size([860., 600.])
                    .with_active(true)
            } else if cfg!(windows) && env::var("REPLAY_PHASE").as_deref() == Ok("input") {
                opts.viewport
                    .with_position([16., 16.])
                    .with_inner_size([960., 600.])
                    .with_always_on_top()
                    .with_active(true)
            } else {
                opts.viewport.with_active(false)
            },
            ..opts
        }
    } else {
        opts
    };
    eframe::run_native(
        "Theorenderer",
        opts,
        Box::new(|cc| {
            style(&cc.egui_ctx);

            if env::var_os("THEORENDERER_REPLAY").is_some() {
                for key in [
                    "THEORENDERER_CONFIG",
                    "THEORENDERER_PROJECTS",
                    "THEORENDERER_SHELF",
                ] {
                    assert!(
                        env::var_os(key).is_some_and(|dir| PathBuf::from(dir).is_absolute()),
                        "試験の保存先が未指定です"
                    );
                }
            }
            let settings = outside::config();
            theo_core::storage::clips::configure(settings.clone());
            // 片付けられなくても作品は作れる。次に開いた時にもう一度試す。
            let _ = theo_core::storage::clips::tidy_cache();
            let projects = env::var_os("THEORENDERER_PROJECTS")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    folder::native::documents()
                        .unwrap_or_else(|| {
                            std::env::home_dir()
                                .expect("Home directory unavailable")
                                .join("Documents")
                        })
                        .join("Theorenderer")
                });
            Ok(Box::new(Studio::new(
                settings,
                projects,
                cc.wgpu_render_state.clone(),
            )))
        }),
    )
}
fn style(ctx: &Context) {
    ctx.replace_widget_theme::<widget_style::ButtonStyle>(widgets::Controls);
    ctx.replace_widget_theme::<widget_style::CheckboxStyle>(widgets::Controls);
    ctx.set_fonts(fonts::system());
    ctx.add_glyph_rasterizer(fonts::copy_mark());
    ctx.set_theme(Theme::Light);
    let mut v = Visuals::light();
    v.panel_fill = PANEL;
    v.window_fill = PAPER;
    widgets::theme(&mut v);
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.window_margin = Margin::same(8);
        s.visuals.window_corner_radius = CornerRadius::same(2);
        for ty in [TextStyle::Body, TextStyle::Button] {
            s.text_styles.insert(ty, FontId::proportional(12.));
        }
        s.spacing.interact_size = vec2(32., 24.);
        s.spacing.button_padding = vec2(6., 3.);
        s.spacing.item_spacing = vec2(5., 4.);
    });
}
#[derive(Serialize, Deserialize, Clone)]
struct Recent {
    #[serde(flatten)]
    entry: works::Entry,
    #[serde(default)]
    opened: String,
    #[serde(skip)]
    preview: Option<TextureHandle>,
    #[serde(skip)]
    unavailable: bool,
}
#[cfg(unix)]
fn local_parts(time: SystemTime) -> ([i32; 5], i32) {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut out = std::mem::MaybeUninit::<libc::tm>::uninit();
    // localtime_r writes a complete tm on success and keeps no pointer to it.
    let t = unsafe {
        if libc::localtime_r(&seconds, out.as_mut_ptr()).is_null() {
            return Default::default();
        }
        out.assume_init()
    };
    (
        [
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday,
            t.tm_hour,
            t.tm_min,
        ],
        (t.tm_gmtoff / 60) as i32,
    )
}
#[cfg(windows)]
fn local_parts(time: SystemTime) -> ([i32; 5], i32) {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    let ticks = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
        / 100
        + 116444736000000000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut t = SYSTEMTIME::default();
    // Windows applies the machine's time zone at the requested instant.
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut t).is_err()
        {
            return Default::default();
        }
    }
    let days = (i32::from(t.wDayOfWeek) - i32::from(utc.wDayOfWeek) + 8) % 7 - 1;
    let minutes = |v: SYSTEMTIME| i32::from(v.wHour) * 60 + i32::from(v.wMinute);
    (
        [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute].map(i32::from),
        days * 1440 + minutes(t) - minutes(utc),
    )
}
fn local(time: SystemTime) -> String {
    let ([y, m, d, h, min], _) = local_parts(time);
    if y == 0 {
        return String::new();
    }
    format!("{y}/{m:02}/{d:02}  {h:02}:{min:02}")
}
fn display_time(time: SystemTime) -> String {
    if cfg!(test) || (cfg!(feature = "replay") && std::env::var_os("THEORENDERER_REPLAY").is_some())
    {
        "2026/01/01  12:00".into()
    } else {
        local(time)
    }
}
fn date() -> String {
    display_time(SystemTime::now())
}
fn stamp(path: &std::path::Path) -> String {
    fs::metadata(path.join("project.json"))
        .and_then(|m| m.modified())
        .map(display_time)
        .unwrap_or_default()
}

// 形を編集中も直前の絵を残す。待ち行列には古いドラッグ位置をためない。
type StopShape = std::sync::Arc<std::sync::atomic::AtomicBool>;
type ShapeResult = (
    std::io::Result<wgpu::Texture>,
    Option<render::scene::PreviewScene>,
);
#[derive(PartialEq)]
struct ShapeKey {
    stamp: u64,
    stage: theo_core::Id,
    time: f64,
    draft: bool,
}
struct ShapePreview {
    send: std::sync::mpsc::SyncSender<(Project, bool, StopShape)>,
    receive: std::sync::mpsc::Receiver<ShapeResult>,
    pending: Option<(ShapeKey, StopShape)>,
    ready: Option<render::scene::PreviewScene>,
}
impl Drop for ShapePreview {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl ShapePreview {
    fn cancel(&mut self) {
        if let Some((_, stop)) = &self.pending {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.ready = None;
    }
    fn start(state: &egui_wgpu::RenderState) -> Self {
        let (send, requests) = std::sync::mpsc::sync_channel::<(Project, bool, StopShape)>(1);
        let (results, receive) = std::sync::mpsc::sync_channel(1);
        let device = state.device.clone();
        let queue = state.queue.clone();
        std::thread::spawn(move || {
            let renderer = render::Renderer::init(device, queue);
            while let Ok((p, draft, stop)) = requests.recv() {
                let stage = p.selected_stage();
                let result = render::scene::with_preview(stage, stop.clone(), || {
                    renderer.screen_quality(&p, stage, p.workspace.time.into(), draft)
                });
                if result.0.is_err() || stop.load(std::sync::atomic::Ordering::Relaxed) {
                    renderer.release_images();
                }
                if results.send(result).is_err() {
                    break;
                }
            }
        });
        Self {
            send,
            receive,
            pending: None,
            ready: None,
        }
    }
    fn poll(&mut self, p: &Project, draft: bool) -> std::io::Result<Option<wgpu::Texture>> {
        let stopped =
            || std::io::Error::other("形の計算が止まりました。作品を開き直してください。");
        let key = ShapeKey {
            stamp: p.render_stamp(),
            stage: p.selected_stage(),
            time: p.workspace.time,
            draft,
        };
        if let Some((previous, stop)) = &self.pending {
            if *previous != key {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            match self.receive.try_recv() {
                Ok((result, scene)) => {
                    let current = !stop.load(std::sync::atomic::Ordering::Relaxed);
                    self.pending = None;
                    if current {
                        let texture = result?;
                        self.ready = scene;
                        return Ok(Some(texture));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(None),
                Err(_) => return Err(stopped()),
            }
        }
        let stop = StopShape::default();
        self.send
            .try_send((p.clone(), draft, stop.clone()))
            .map_err(|_| stopped())?;
        self.pending = Some((key, stop));
        Ok(None)
    }
}
fn has_combination(p: &Project) -> bool {
    p.items(theo_core::Kind::Node).any(|n| {
        matches!(n.values.get("combine"), Some(theo_core::Value::Choice(op))
            if matches!(op.as_str(), "union" | "cut" | "common"))
    })
}
struct Gpu {
    shapes: std::cell::RefCell<Option<ShapePreview>>,
    state: egui_wgpu::RenderState,
    renderer: render::Renderer,
}
impl Gpu {
    fn image(&self, p: &Project, draft: bool, id: &mut Option<TextureId>) -> std::io::Result<bool> {
        let modeling = has_combination(p) || p.items(theo_core::Kind::Node).any(|n| {
            matches!(n.values.get("pickedFaces"),Some(theo_core::Value::Text(s)) if !s.is_empty())
                || matches!(
                    n.values.get("wholeSurface"),
                    Some(theo_core::Value::Bool(true))
                )
        });
        let texture = if modeling {
            self.shapes
                .borrow_mut()
                .get_or_insert_with(|| ShapePreview::start(&self.state))
                .poll(p, draft)?
        } else {
            if let Some(worker) = self.shapes.borrow_mut().as_mut() {
                worker.cancel();
            }
            let slot = match *id {
                Some(TextureId::User(id)) => Some(id),
                _ => None,
            };
            self.renderer.try_screen_for(p, draft, slot).transpose()?
        };
        let Some(tex) = texture else { return Ok(false) };
        let view = tex.create_view(&Default::default());
        let mut r = self.state.renderer.write();
        let f = wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        };
        if let Some(id) = id {
            r.update_egui_texture_from_wgpu_texture_with_sampler_options(
                &self.state.device,
                &view,
                f,
                *id,
            )
        } else {
            let registered =
                r.register_native_texture_with_sampler_options(&self.state.device, &view, f);
            if !modeling && let TextureId::User(slot) = registered {
                self.renderer.bind_screen(&tex, slot);
            }
            *id = Some(registered);
        }
        Ok(true)
    }
}
#[derive(PartialEq, Clone, Copy, Debug)]
enum Dialog {
    Jobs,
    New,
    Open,
    Blocked,
    Commands,
}
enum Exit {
    Duplicate(works::Entry),
    Open(Box<Doc>),
    New,
    Home,
    Quit,
}
#[cfg(feature = "replay")]
mod replay;
struct Studio {
    bindings: bindings::Bindings,
    graph_commands: Option<Pos2>,
    #[cfg(any(test, feature = "replay"))]
    capture_location: bool,
    #[cfg(feature = "replay")]
    replay: Option<replay::Run>,
    config: PathBuf,
    projects: PathBuf,
    recent: Vec<Recent>,
    gallery: gallery::Gallery,
    load: Option<preview::Load>,
    gpu: Option<Gpu>,
    doc: Option<Doc>,
    dialog: Option<Dialog>,
    leaving: Option<Exit>,
    alternate: Option<PathBuf>,
    after_save: bool,
    quit: bool,
    ime: bool,
    ime_commit: Option<f64>,
    close_after_focus: bool,
    search: String,
    command: String,
    choice: usize,
    missing: Option<(PathBuf, String)>,
    list_error: bool,
    name: String,
    location: PathBuf,
    remembered: bool,
    form: creation::Form,
    title: title::Title,
    picker: Picker,
    width: u32,
    height: u32,
    white: bool,
    error: String,
    elsewhere: Option<elsewhere::Pending>,
    creating: Option<Doc>,
    focus: bool,
}
impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        #[cfg(feature = "replay")]
        if self.replay.is_some() {
            self.capture_location = true;
        }
        self.show(ui);
        self.poll_elsewhere(ui.ctx());
        #[cfg(feature = "replay")]
        if let Some(mut r) = self.replay.take() {
            r.tick(self, ui.ctx());
            self.replay = Some(r);
        }
    }
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        #[cfg(all(feature = "replay", windows))]
        if let Some(r) = &mut self.replay
            && r.is_input_probe()
        {
            ctx.data_mut(|data| data.remove::<(&'static str, String)>(Id::unique("input-field")));
            r.input(input);
            self.bindings.refresh_focus(input.focused);
            return;
        }
        self.bindings.refresh_focus(input.focused);
        let work = self.doc.is_some()
            && !self.doc.as_ref().is_some_and(|d| d.state.compare.ask.open)
            && !self.front_window(ctx)
            && !self.ime
            && !input.events.iter().any(|e| matches!(e, Event::Ime(_)));
        if self.dialog != Some(Dialog::Commands) || !self.bindings.waiting() {
            incoming::clipboard(ctx, input, work, &self.bindings, self.doc.as_ref());
        }
        #[cfg(feature = "replay")]
        if let Some(r) = &mut self.replay {
            r.input(input)
        }
    }
}
impl Studio {
    fn new(config: PathBuf, projects: PathBuf, state: Option<egui_wgpu::RenderState>) -> Self {
        std::sync::LazyLock::force(&REG);
        let gpu = state.map(|state| Gpu {
            shapes: Default::default(),
            renderer: render::Renderer::init(state.device.clone(), state.queue.clone()),
            state,
        });
        let loaded = gallery::load(&config);
        let list_error = loaded.is_err();
        let (mut recent, error) = loaded.unwrap_or_default();
        for r in &mut recent {
            if let Some(name) = storage::title(&r.path) {
                r.name = name
            }
        }
        let saved = fs::read(config.join("location.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<PathBuf>(&b).ok());
        let remembered = saved.is_some();
        let location = saved.unwrap_or_else(|| projects.clone());
        Self {
            bindings: bindings::Bindings::new(&config),
            graph_commands: None,
            config,
            projects,
            recent,
            gallery: Default::default(),
            load: None,
            gpu,
            doc: None,
            dialog: None,
            leaving: None,
            alternate: None,
            after_save: false,
            #[cfg(feature = "replay")]
            replay: replay::Run::new(),
            #[cfg(any(test, feature = "replay"))]
            capture_location: false,
            quit: false,
            ime: false,
            ime_commit: None,
            close_after_focus: false,
            search: String::new(),
            command: String::new(),
            choice: 0,
            missing: None,
            list_error,
            name: String::new(),
            location,
            remembered,
            form: Default::default(),
            title: Default::default(),
            picker: Picker::default(),
            width: 1920,
            height: 1080,
            white: true,
            error,
            elsewhere: None,
            creating: None,
            focus: false,
        }
    }
    fn enter(&mut self, mut doc: Doc) {
        doc.check_shapes = self.gpu.is_some();
        self.elsewhere = None;
        doc.load_brushes(&self.config);
        self.dialog = None;
        self.error.clear();
        self.search.clear();
        self.load = None;
        for r in &mut self.recent {
            r.preview = None;
            r.unavailable = false;
        }
        self.gallery.reset();
        let old = self.missing.take().map(|(path, _)| path);
        self.register(doc.path.clone(), doc.editor.project().name.clone(), old);
        self.doc = Some(doc);
    }
    fn open(&mut self, path: PathBuf) {
        self.elsewhere = None;
        let path = if path.ends_with("project.json") {
            path.parent().unwrap().to_owned()
        } else {
            path
        };
        if self.gallery.busy(&path).is_some() {
            return;
        }
        match storage::Writer::open(path.clone()) {
            Err(e) => {
                let name = self
                    .recent
                    .iter()
                    .find(|r| r.path == path)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| {
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    });
                if e.kind() == std::io::ErrorKind::WouldBlock {
                    return self.open_elsewhere(path, name);
                }
                self.dialog = Some(Dialog::Open);
                self.error = if e.kind() == std::io::ErrorKind::NotFound
                    && !path.join("project.json").exists()
                {
                    self.missing = Some((path, name.clone()));
                    format!("「{name}」が見つかりません。移動先のフォルダを選んでください。")
                } else {
                    format!("「{name}」を開けません。{}", reason(&e))
                };
            }
            Ok((writer, r)) => {
                let mut doc = Doc::with_writer(path, r.project.clone(), r.continued, writer);
                doc.checkpoint = r.checkpoint;
                doc.dirty = !r.project.same_art(&doc.checkpoint);

                if let Some(before) = r.undo {
                    doc.editor = Editor::new(before);
                    doc.editor.restore(r.project)
                }
                if let Some(notice) = r.notice {
                    doc.error = if notice.starts_with("戻す前の絵") {
                        "復元前の絵を読み込めません。取り消しで戻れない場合があります。".into()
                    } else if notice.starts_with("保存した後の変更") {
                        format!(
                            "保存後の変更を復元できませんでした。{} の状態で開いています。",
                            doc.saved_at
                        )
                    } else {
                        notice
                    }
                }
                if self.doc.is_some() {
                    self.leave(Exit::Open(Box::new(doc)))
                } else {
                    self.enter(doc);
                }
            }
        }
    }
    fn create(&mut self) -> Result<(), String> {
        self.elsewhere = None;
        let name = &self.name;
        let path = self.location.join(creation::folder_name(name));
        let mut p = Project::new(name.into(), self.width, self.height)?;
        p.white = self.white;
        let last = creation::Last {
            size: (self.width, self.height),
            white: self.white,
            ..creation::Last::load(&self.config)
        };
        p.workspace.brush = last.brush.clone();
        last.save(&self.config);

        let mut doc = Doc::new(path, p, false);
        doc.fit();
        doc.write(Mode::Create);
        self.creating = Some(doc);
        Ok(())
    }
    fn leave(&mut self, dest: Exit) {
        if self.after_save {
            return;
        }
        self.dialog = None;
        self.leaving = Some(dest);
        self.alternate = None;
        if let Some(d) = &mut self.doc {
            if !d.jobs.is_empty() || d.state.references.busy() {
                self.dialog = Some(Dialog::Jobs);
                return;
            }
            d.flush(None);
            self.after_save = true
        } else {
            self.finish_leave()
        }
    }
    fn duplicate_project(&mut self) {
        let Some(d) = &self.doc else { return };
        let entry = works::Entry {
            path: d.path.clone(),
            name: d.editor.project().name.clone(),
            last: 0,
        };
        // 既存の複製処理が元の作品を開けるよう、続きを保存してから編集を終える。
        self.leave(Exit::Duplicate(entry));
    }
    fn finish_leave(&mut self) {
        if let Some(mut d) = self.doc.take() {
            if let Some(g) = &self.gpu
                && let Some(worker) = g.shapes.borrow_mut().as_mut()
            {
                worker.cancel();
            }
            if let Some(g) = &self.gpu {
                d.state.nodes.release_probes(g);
            }
            creation::Last::keep_brush(&self.config, &d.editor.project().workspace.brush);
            if let (Some(g), Some(id)) = (&self.gpu, d.texture.take()) {
                g.renderer.release_images();
                g.state.renderer.write().free_texture(&id)
            }
            if let Some(path) = self.alternate.take() {
                if matches!(self.leaving, Some(Exit::Duplicate(_))) {
                    self.leaving = None;
                }
                d.path = path;
                self.enter(d);
                self.doc = None;
            }
        }
        self.dialog = None;
        self.after_save = false;
        match self.leaving.take() {
            Some(Exit::Quit) => self.quit = true,
            Some(Exit::Open(doc)) => self.enter(*doc),
            Some(Exit::New) => self.new_dialog(),
            Some(Exit::Duplicate(entry)) => self.card_action(entry, "同じ場所に作品を複製"),
            _ => (),
        }
    }
    fn shortcut(&mut self, ctx: &Context) {
        let mut blocked = self.ime;
        ctx.input(|i| {
            for e in &i.events {
                if let Event::Ime(ime) = e {
                    blocked = true;
                    if matches!(ime, ImeEvent::Commit(_)) {
                        self.ime_commit = Some(i.time);
                    }
                    self.ime = matches!(ime,ImeEvent::Preedit{text,..} if !text.is_empty())
                }
            }
        });
        if ctx.input(|i| i.key_pressed(Key::Enter))
            && self
                .ime_commit
                .take()
                .is_some_and(|t| ctx.input(|i| i.time - t < 0.12))
        {
            blocked = true;
        }
        if let Some(d) = &mut self.doc {
            d.composing = blocked;
        }
        if !blocked && widgets::color_open(ctx) {
            widgets::color_input(ctx);
            return;
        }
        if self.dialog == Some(Dialog::Commands) && self.bindings.waiting() {
            self.bindings.capture(ctx, blocked);
            return;
        }
        if blocked {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Key {
                            key: Key::Enter | Key::Escape | Key::ArrowUp | Key::ArrowDown,
                            ..
                        }
                    )
                })
            });
            return;
        }
        if self.title.editing.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.title.editing = None;
            } else if ctx.input(|i| i.key_pressed(Key::Enter))
                || ctx.input(|i| i.pointer.any_pressed())
                    && ctx
                        .read_response(Id::unique("project-title"))
                        .is_some_and(|r| !r.contains_pointer())
            {
                self.title.commit = true;
                self.poll_title(ctx);
            }
            return;
        }
        if let Some(d) = &mut self.doc
            && d.renaming
            && ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .read_response(Id::unique("rename"))
                .is_some_and(|r| !r.contains_pointer())
        {
            d.commit_name();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // メニューを閉じる Escape で、背後の立体の選択まで解除しない。
            if Popup::is_any_open(ctx)
                || (self.dialog.is_none()
                    && (self.front_window(ctx)
                        || self.doc.as_ref().is_some_and(|d| d.state.compare.ask.open)))
            {
                return;
            }
            if self.dialog.is_some() {
                ctx.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(
                            e,
                            Event::Key {
                                key: Key::Escape,
                                ..
                            }
                        )
                    })
                });
                self.dialog = None;
                self.missing = None;
                self.form = Default::default();
                self.leaving = None;
                self.error.clear()
            } else if let Some(d) = &mut self.doc {
                if d.screen_id() == "compare"
                    && !d.state.compare.view.mode().active()
                    && !d.state.compare.dragging()
                    && !d.previewing()
                    && !ctx.input(|i| i.pointer.primary_down())
                {
                    d.visit("canvas");
                    return;
                }
                if d.screen_id() != "references" {
                    let reviewing = d.state.compare.view.mode().active();
                    d.state.compare.view.reset();
                    if reviewing && d.screen_id() == "scene" && !d.previewing() {
                        return;
                    }
                }
                if d.previewing() {
                    ctx.stop_dragging();
                }
                // egui は Esc の処理前に入力欄のフォーカスを外す。
                if d.screen_id() == "scene"
                    && ctx.memory(|m| m.had_focus_last_frame(Id::unique("scene-object-name")))
                {
                    return;
                }
                d.cancel()
            }
            return;
        }
        self.route_keys(ctx);
    }
    fn pick_open(&mut self) {
        self.picker.start(Purpose::Open, self.projects.clone())
    }
    fn picked(&mut self, kind: Purpose, path: PathBuf) {
        self.error.clear();
        match kind {
            Purpose::Create => {
                self.location = path;
                self.remembered = true;
                self.inspect(true);
                if let Err(e) = fs::create_dir_all(&self.config).and_then(|_| {
                    fs::write(
                        self.config.join("location.json"),
                        serde_json::to_vec(&self.location)?,
                    )
                }) {
                    self.error = format!("保存先を記録できません。{}", reason(&e));
                }
            }
            Purpose::Open => {
                if !path.join("project.json").is_file() {
                    self.dialog = Some(Dialog::Open);
                    self.error="このフォルダにはTheorendererの作品がありません。別のフォルダを選んでください。".into();
                } else {
                    self.dialog = None;
                    self.open(path)
                }
            }
            Purpose::Copy => {
                let Some(d) = &mut self.doc else { return };
                let name = creation::folder_name(&d.editor.project().name);
                let dest = path.join(format!("{name} のコピー"));
                if dest.exists() {
                    self.error =
                        format!("「{name} のコピー」は既にあります。別の保存先を選んでください。");
                    return;
                }
                d.flush(Some(dest.clone()));
                self.alternate = Some(dest);
                self.after_save = true;
                self.dialog = None;
            }
        }
    }
    fn show(&mut self, ui: &mut Ui) {
        if let Some(d) = &mut self.doc {
            outside::poll(d, ui.ctx(), self.ime);
        }
        self.bindings.begin(ui.ctx());
        let ctx = ui.ctx().clone();
        if let Some((purpose, result)) = self.picker.poll() {
            match result {
                Ok(Some(path)) => self.picked(purpose, path),
                Ok(None) => (),
                Err(e) => {
                    self.error = e;
                    if self.dialog.is_none() {
                        self.dialog = Some(Dialog::Open)
                    }
                }
            }
        }
        if self.picker.busy() {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
        // 終了と同時に届いた文字は、欄が受け取ってから保存する。
        let finishing = std::mem::take(&mut self.close_after_focus);
        let close_after_input = (finishing || ctx.input(|i| i.viewport().close_requested()))
            && (self.title.editing.is_some() || self.doc.is_some())
            && !self.after_save
            && !self.picker.busy()
            && !self.title.busy();
        if close_after_input {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if finishing {
                // 数の欄はフォーカスを失った回に文字列を数値に変える。
                ctx.memory_mut(|m| m.stop_text_input());
            }
        }
        if !close_after_input
            && ctx.input(|i| i.viewport().close_requested())
            && (self.title.editing.is_some() || self.title.busy())
        {
            self.title.commit = self.title.editing.is_some();
            self.title.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        self.poll_gallery(&ctx, ctx.input(|i| i.viewport().close_requested()));
        self.poll_title(&ctx);
        if self.title.closing && !self.title.busy() {
            self.title.closing = false;
            self.leave(Exit::Quit);
        }
        if !close_after_input
            && ctx.input(|i| i.viewport().close_requested())
            && !self.title.busy()
            && !self.quit
            && (self.doc.is_some() || self.creating.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.doc.is_some() && !self.after_save && !self.picker.busy() {
                self.leave(Exit::Quit)
            }
        }
        if !self.after_save
            && !self.picker.busy()
            && self.creating.is_none()
            && !self.title.busy()
            && self.gallery.menu.is_none()
        {
            self.shortcut(&ctx);
        }
        if let Some(d) = &mut self.creating {
            d.poll(&ctx);
            if d.saved {
                let doc = self.creating.take().unwrap();
                self.enter(doc)
            } else if !d.waiting() {
                self.error = d.error.clone();
                self.form.duplicate = self.error.contains("同じ名前");
                if self.form.duplicate {
                    self.inspect(false);
                }
                if !self.form.duplicate {
                    self.error.push_str(" 別の保存先を選んでください。");
                }
                self.creating = None
            }
        }
        if let Some(d) = &mut self.doc {
            d.poll(&ctx);
            d.poll_jobs(&ctx);
            if d.conflict && !self.after_save {
                self.dialog = Some(Dialog::Blocked);
                d.conflict = false;
            }
            if self.after_save && !d.waiting() && d.needs_write && !d.failed {
                // 閉じるための保存を頼んだ後に、前の形への交換が終わることがある。
                d.flush(None);
            }
            if self.after_save && !d.waiting() && (d.failed || !d.keeping()) {
                if d.failed {
                    d.conflict = false;
                    self.after_save = false;
                    self.dialog = Some(Dialog::Blocked);
                    self.alternate = None;
                } else {
                    self.finish_leave()
                }
            }
        }
        if self.quit {
            self.poll_gallery(&ctx, true);
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.after_save || self.picker.busy() || self.title.busy() {
            ui.disable()
        }
        // 手前の入力欄に届く文字とキーを、下の画面が先に処理しないようにする。
        let modal_events = self.dialog.is_some().then(|| {
            ctx.input_mut(|i| {
                let events = i.events.clone();
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Key { .. }
                            | Event::Text(_)
                            | Event::Copy
                            | Event::Cut
                            | Event::Paste(_)
                            | Event::PasteImage(_)
                            | Event::Ime(_)
                    )
                });
                events
            })
        });
        if self.doc.is_some() {
            if let Some(d) = &mut self.doc {
                widgets::before_color(&ctx, d);
            }
            self.work(ui);
            if let Some(d) = &mut self.doc {
                widgets::after_color(&ctx, d);
            }
            if let Some(d) = &mut self.doc {
                d.finish_sample(self.gpu.as_ref(), &ctx);
                d.finish_field_drag(&ctx)
            }
        } else {
            self.home(ui)
        }
        if let Some(events) = modal_events {
            ctx.input_mut(|i| i.events = events);
        }
        if let Some(dialog) = self.dialog {
            self.modal(&ctx, dialog)
        }
        if close_after_input {
            if self.title.editing.is_some() || self.title.busy() {
                self.title.commit = self.title.editing.is_some();
                self.title.closing = true;
                ctx.request_repaint();
            } else if !finishing && ctx.memory(|m| m.focused().is_some()) {
                self.close_after_focus = true;
                ctx.request_repaint();
            } else {
                self.leave(Exit::Quit);
                ctx.request_repaint();
            }
        }
        if let Some(d) = &mut self.doc
            && d.color_group.is_none()
            && (d.needs_write || d.painting)
            && d.shape_failed != Some(d.editor.project().render_stamp())
            && !d.waiting()
            && !self.after_save
            && self.dialog != Some(Dialog::Blocked)
        {
            if d.painting {
                d.recover_stroke(&ctx);
            } else {
                d.write(Mode::Recovery)
            }
        }
        if self.picker.busy()
            || self.creating.is_some()
            || self.doc.as_ref().is_some_and(|d| d.waiting() || d.refresh)
            || self.quit
        {
            ctx.request_repaint_after(Duration::from_millis(20))
        }
    }
    const GRID_WIDTH: f32 = 1072.;
    const CARD_GAP: f32 = 16.;
    const GRID_INSET: f32 = 8.;
    fn home(&mut self, ui: &mut Ui) {
        preview::Load::poll(&mut self.load, &mut self.recent, ui.ctx());
        header(ui, |ui| {
            brand(ui);
            ui.label("作品一覧");
            self.samples(ui, &REG);
        });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(189, 186, 178))
                    .inner_margin(Margin::symmetric(30, 4)),
            )
            .show(ui, |ui| {
                let margin = ((ui.available_width() - Self::GRID_WIDTH) * 0.5).max(0.);
                let columns = if self.recent.len() >= 6 { 4 } else { 3 };
                let grid = ui.available_width().min(Self::GRID_WIDTH);
                let width = (grid - Self::CARD_GAP * (columns - 1) as f32 - Self::GRID_INSET)
                    / columns as f32;
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    ui.allocate_ui_with_layout(
                        vec2(grid, 32.),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui.button("作品フォルダを開く").clicked() {
                                self.pick_open()
                            }
                            let search = ui.add_sized(
                                [158., 32.],
                                TextEdit::singleline(&mut self.search)
                                    .align(Align2::LEFT_CENTER)
                                    .hint_text("作品名で検索"),
                            );
                            ui.ctx()
                                .accesskit_node_builder(search.id, |n| n.set_label("作品名で検索"));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.heading(RichText::new("最近開いた作品").size(19.).strong());
                            });
                        },
                    );
                });
                self.notice_row(ui, margin);
                if !self.search.is_empty()
                    && !self
                        .recent
                        .iter()
                        .any(|r| r.name.to_lowercase().contains(&self.search.to_lowercase()))
                {
                    ui.label(format!("「{}」に一致する作品はありません", self.search));
                }
                let mut open = None;
                let query = self.search.to_lowercase();

                let mut cards = vec![None];
                let mut create = false;
                for r in &mut self.recent {
                    if r.name.to_lowercase().contains(&query) {
                        cards.push(Some(r))
                    } else {
                        r.preview = None;
                    }
                }
                ui.spacing_mut().item_spacing = vec2(Self::CARD_GAP, 6.);
                let row_height = (width * 9. / 16. + 72.)
                    .ceil()
                    .max((ui.available_height() / 3. - ui.spacing().item_spacing.y).min(240.));
                let mut scroll = ScrollArea::vertical();
                if self.gallery.focus.is_some() {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show_rows(ui, row_height, cards.len().div_ceil(columns), |ui, rows| {
                    for (i, row) in cards.chunks_mut(columns).enumerate() {
                        if !rows.contains(&i) {
                            for r in row.iter_mut().flatten() {
                                r.preview = None;
                            }
                            continue;
                        }
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), row_height),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                ui.add_space(margin);
                                for r in row {
                                    let Some(r) = r else {
                                        let w = width;
                                        let new = ui
                                            .add_sized(
                                                [w, row_height],
                                                Button::new(RichText::new("新しい作品").size(19.))
                                                    .fill(PAPER)
                                                    .stroke(Stroke::NONE),
                                            )
                                            .on_hover_text(bindings::label(ui.ctx(), "new"));
                                        #[cfg(feature = "replay")]
                                        replay::mark("新しい作品", &new);
                                        create = new.clicked();
                                        continue;
                                    };
                                    // 枠を含む外寸を「新しい作品」とそろえる。
                                    let width = width - 2.;
                                    let busy = self.gallery.busy(&r.path);
                                    let mut button = None;
                                    let card = Frame::new()
                                        .fill(PANEL)
                                        .corner_radius(2)
                                        .stroke(Stroke::new(1., Color32::from_gray(155)))
                                        .inner_margin(0)
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(width);
                                                ui.set_min_height(row_height - 2.);
                                                if busy.is_some() {
                                                    ui.disable();
                                                }
                                                ui.spacing_mut().item_spacing = vec2(7., 2.);
                                                let (rect, image) = ui.allocate_exact_size(
                                                    vec2(width, width * 9. / 16.),
                                                    Sense::click(),
                                                );
                                                image.widget_info(|| {
                                                    WidgetInfo::labeled(
                                                        Role::Button,
                                                        busy.is_none(),
                                                        format!("『{}』を開く", r.name),
                                                    )
                                                });
                                                let image = image.on_hover_text(format!(
                                                    "{}\n{}",
                                                    r.name,
                                                    r.path.display()
                                                ));
                                                if image.clicked() {
                                                    open = Some(r.path.clone());
                                                }
                                                #[cfg(feature = "replay")]
                                                replay::mark(&r.name, &image);
                                                ui.painter().rect_filled(
                                                    rect,
                                                    2,
                                                    Color32::from_rgb(107, 104, 96),
                                                );
                                                preview::Load::show(
                                                    &mut self.load,
                                                    self.gpu.as_ref(),
                                                    r,
                                                    ui,
                                                    rect,
                                                );
                                                ui.horizontal(|ui| {
                                                    ui.add_space(12.);
                                                    if self.title.field(
                                                        ui,
                                                        &r.path,
                                                        &r.name,
                                                        width - 30.,
                                                        true,
                                                    ) {
                                                        open = Some(r.path.clone())
                                                    }
                                                });
                                                ui.horizontal(|ui| {
                                                    ui.add_space(12.);
                                                    let failure =
                                                        self.gallery.failure.as_ref().filter(
                                                            |(path, msg)| {
                                                                *path == r.path
                                                                    && !msg.is_empty()
                                                                    && msg == &self.error
                                                            },
                                                        );
                                                    let text = if let Some((_, msg)) = failure {
                                                        RichText::new(msg).color(RED)
                                                    } else {
                                                        RichText::new(busy.unwrap_or(&r.opened))
                                                    };
                                                    ui.allocate_ui_with_layout(
                                                        vec2(width - 76., 26.),
                                                        Layout::left_to_right(Align::Center),
                                                        |ui| ui.add(Label::new(text).truncate()),
                                                    )
                                                    .inner
                                                    .on_hover_text(failure.map_or_else(
                                                        || {
                                                            format!(
                                                                "{}\n{}",
                                                                r.name,
                                                                r.path.display()
                                                            )
                                                        },
                                                        |(_, msg)| msg.clone(),
                                                    ));
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            ui.add_space(6.);
                                                            let visible = ui.rect_contains_pointer(
                                                                Rect::from_min_size(
                                                                    rect.min,
                                                                    vec2(width, row_height),
                                                                ),
                                                            );
                                                            let b = ui.add(Button::new(
                                                                RichText::new("…").color(
                                                                    if visible {
                                                                        DARK
                                                                    } else {
                                                                        Color32::TRANSPARENT
                                                                    },
                                                                ),
                                                            ));
                                                            if b.has_focus() {
                                                                ui.painter().text(
                                                                    b.rect.center(),
                                                                    Align2::CENTER_CENTER,
                                                                    "…",
                                                                    FontId::proportional(16.),
                                                                    DARK,
                                                                );
                                                            }
                                                            let b =
                                                                b.on_hover_text("作品のメニュー");
                                                            ui.ctx().accesskit_node_builder(
                                                                b.id,
                                                                |n| {
                                                                    n.set_label(format!(
                                                                        "{}のメニュー",
                                                                        r.name
                                                                    ))
                                                                },
                                                            );
                                                            button = Some(b);
                                                        },
                                                    );
                                                });
                                                ui.add_space(4.);
                                            });
                                        });
                                    if let Some(b) = button
                                        && busy.is_none()
                                    {
                                        self.gallery.card(ui, &card.response, &b, r);
                                    }
                                    #[cfg(test)]
                                    ui.ctx().data_mut(|data| {
                                        data.insert_temp(
                                            Id::unique(("recent-card", &r.name)),
                                            card.response.rect,
                                        )
                                    });
                                    card.response.on_hover_text(format!(
                                        "{}\n{}",
                                        r.name,
                                        r.path.display()
                                    ));
                                }
                            },
                        );
                    }
                });
                // 絞り込みで出ていなくても、並びを上に留め続けない。
                self.gallery.focus = None;
                self.gallery_menu(ui);
                if create {
                    self.new_dialog();
                }
                if let Some(path) = open {
                    self.open(path)
                }
            });
    }
    fn new_dialog(&mut self) {
        self.form = Default::default();
        self.name = "作品1".into();
        let last = creation::Last::load(&self.config);
        (self.width, self.height) = last.size;
        self.white = last.white;
        self.inspect(true);
        self.dialog = Some(Dialog::New);
        self.error.clear();
        self.focus = true;
    }
    fn work(&mut self, ui: &mut Ui) {
        let d = self.doc.as_mut().unwrap();
        #[cfg(feature = "replay")]
        let start = self.replay.as_ref().and_then(replay::Run::play_start);
        motion::tick(d, ui);
        #[cfg(feature = "replay")]
        if let Some(start) = start {
            self.replay.as_mut().unwrap().play_clock(start.elapsed());
        }
        if let Some(g) = &self.gpu {
            d.state.nodes.update_probes(g, ui.ctx());
        }
        if d.screen_id() == "scene"
            && let Some(g) = &self.gpu
        {
            d.state.scene.prepare(&g.renderer);
        }
        d.view_refresh(ui);
        d.spark_refresh(ui.ctx());
        if d.refresh {
            #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
            let _composition = replay::brush::timer(1);
            let mut texture = d.texture;
            let p = d.displayed();
            let trial = d.fitting.view(p);
            let p = trial.as_ref().unwrap_or(p);
            let preview = d
                .spark_trial()
                .or_else(|| d.opacity.map(|v| p.preview_opacity(v)));
            let mut retry = false;
            if let Some(g) = &self.gpu {
                let shown = preview.as_ref().unwrap_or(p);
                // 比較や試し描きの絵が開いていても、保存するのは確定した寸法。
                let checking = d.shape_write.is_some()
                    && shown.render_stamp() != d.editor.project().render_stamp()
                    && (!d.previewing() || self.after_save);
                let stamp = if checking {
                    d.editor.project().render_stamp()
                } else {
                    shown.render_stamp()
                };
                #[cfg(feature = "replay")]
                let timing = self
                    .replay
                    .as_ref()
                    .and_then(replay::Run::play_image_start)
                    .map(|start| (p.workspace.time, start));
                let image = if checking {
                    g.shapes
                        .borrow_mut()
                        .get_or_insert_with(|| ShapePreview::start(&g.state))
                        .poll(d.editor.project(), false)
                        .map(|image| image.is_some())
                } else {
                    g.image(
                        shown,
                        (d.screen_id() == "scene" && d.previewing()) || d.state.sparks.draft,
                        &mut texture,
                    )
                };
                if !matches!(image, Ok(false)) {
                    d.shape_result(stamp, image.is_ok());
                    if image.is_err() && self.after_save && d.shape_failed == Some(stamp) {
                        self.after_save = false;
                        self.leaving = None;
                        self.alternate = None;
                    }
                }
                match image {
                    Ok(done) if !done || checking => {
                        retry = true;
                        ui.ctx().request_repaint();
                    }
                    Ok(_) => {
                        #[cfg(feature = "replay")]
                        if let Some((time, start)) = timing {
                            self.replay
                                .as_mut()
                                .unwrap()
                                .play_image(time, start.elapsed());
                        }
                        if let Some(worker) = g.shapes.borrow_mut().as_mut()
                            && let Some(scene) = worker.ready.take()
                        {
                            d.state.scene.calculated = Some(scene);
                        }
                        #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
                        replay::brush::composed();
                    }
                    Err(e)
                        if e.to_string().starts_with("「面を押し出す」")
                            || e.to_string().contains("形の足し引きを止めました") =>
                    {
                        d.error = e.to_string()
                    }
                    Err(e) => d.error = format!("作品を表示できません。{}", reason(&e)),
                }
            }
            d.texture = texture;
            d.refresh = retry;
        }
        let mut home = false;
        let mut new = false;
        outside::show(d, ui.ctx(), &self.config);
        export::show(d, ui.ctx(), &self.config);
        let mut open = false;
        let mut duplicate = false;
        if !d.solo {
            header(ui, |ui| {
                if ui.available_width() < 700. && d.screen_id() == "references" {
                    ui.spacing_mut().button_padding.x = 2.;
                    ui.spacing_mut().item_spacing.x = 2.;
                    // 全角の字幅でも、作品名を挟む左右のボタンが重ならないようにする。
                    if ui.available_width() < 640. {
                        ui.style_mut().override_font_id = Some(FontId::proportional(10.));
                    }
                }
                if dark_button(ui, "‹ 作品一覧").clicked() {
                    home = true
                }
                let w = (ui.available_width() - 510.).clamp(64., 270.);
                self.title
                    .field(ui, &d.path, &d.editor.project().name, w, false);
                if let Some(title) = self.title.header.take() {
                    Popup::menu(&title).show(|ui| {
                        if ui.button("名前を変える").clicked() {
                            self.title
                                .begin(d.path.clone(), d.editor.project().name.clone());
                        }
                        ui.separator();
                        if ui
                            .button("新しい作品")
                            .on_hover_text(bindings::label(ui.ctx(), "new"))
                            .clicked()
                        {
                            new = true;
                        }
                        if ui.button("作品フォルダを開く").clicked() {
                            open = true;
                        }
                        ui.separator();
                        if ui
                            .button(bindings::hint(ui.ctx(), "保存   ", "save"))
                            .clicked()
                        {
                            d.write(Mode::Save);
                        }
                        if ui.button("別の場所に素材ごとコピー").clicked() {
                            self.picker.start(Purpose::Copy, self.projects.clone());
                        }
                        if ui
                            .add_enabled(!d.waiting(), Button::new("同じ場所に作品を複製"))
                            .clicked()
                        {
                            duplicate = true;
                        }
                        if ui.button("作品の場所を表示").clicked()
                            && let Err(e) = gallery::reveal(&d.path)
                        {
                            d.error = reason(&e);
                        }
                        ui.separator();
                        if ui.button("前の形").clicked() {
                            d.visit("past");
                        }
                        ui.separator();
                        ui.add_enabled_ui(!d.saving() && !d.waiting() && d.jobs.is_empty(), |ui| {
                            if ui.button("未使用の素材を「退避した素材」に移す").clicked()
                            {
                                d.export.cleanup();
                            }
                        });
                    });
                }
                if d.dirty {
                    let dot = ui
                        .add(
                            Label::new(RichText::new("●").color(WHITE).size(9.))
                                .sense(Sense::click()),
                        )
                        .on_hover_text("未保存　右クリックで作品を保存時の状態に戻す");
                    ui.ctx()
                        .accesskit_node_builder(dot.id, |n| n.set_value("未保存"));
                    if dot.secondary_clicked() && !d.waiting() {
                        d.restore();
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let search = ui.allocate_response(vec2(28., 26.), Sense::click());
                    let c = search.rect.center();
                    let stroke = Stroke::new(1.6, WHITE);
                    ui.painter().circle_stroke(c - vec2(2., 2.), 6., stroke);
                    ui.painter()
                        .line_segment([c + vec2(2., 2.), c + vec2(8., 8.)], stroke);
                    let hint = bindings::hint(ui.ctx(), "操作を検索   ", "commands");
                    ui.ctx()
                        .accesskit_node_builder(search.id, |n| n.set_label(hint.clone()));
                    #[cfg(feature = "replay")]
                    replay::mark(&hint, &search);
                    if search.on_hover_text(hint).clicked() {
                        self.graph_commands = None;
                        self.dialog = Some(Dialog::Commands);
                        self.command.clear();
                        self.focus = true;
                    }
                    if !d.export.settings_open() && dark_button(ui, d.export.label()).clicked() {
                        d.export.open = true;
                    }
                    if !matches!(d.screen_id(), "compare" | "past") {
                        let open = d.state.compare.ask.open;
                        let (ink, fill) = if open { (DARK, WHITE) } else { (WHITE, DARK) };
                        let ask = ui.add(
                            Button::new(RichText::new("AIに頼む").color(ink))
                                .fill(fill)
                                .stroke(Stroke::NONE),
                        );
                        #[cfg(feature = "replay")]
                        replay::mark("AIに頼む", &ask);
                        if ask.clicked() {
                            d.state.compare.ask.open = true;
                        }
                    }
                    d.switch_screen(ui, &REG);
                });
            });
            if d.screen_id() != "references" {
                Panel::top("bar")
                    .exact_size(42.)
                    .resizable(false)
                    .frame(Frame::new().fill(Color32::from_rgb(228, 225, 218)))
                    .show(ui, |ui| d.toolbar(ui));
            }
        }
        let failed_mode = d
            .save_failure
            .as_ref()
            .filter(|(_, message)| message == &d.error)
            .map(|(mode, _)| *mode);
        let save_error = failed_mode.is_some()
            && !d.error.is_empty()
            && self.dialog != Some(Dialog::Blocked)
            && d.screen_id() != "references";
        if save_error {
            Panel::top("save-failure").resizable(false).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let reason = d
                        .error
                        .split('。')
                        .find(|part| {
                            !part.is_empty()
                                && !part.contains("保存できません")
                                && !part.contains("自動保存も失敗")
                        })
                        .unwrap_or(&d.error);
                    let reason = if reason.contains("使用中") {
                        "別の窓でこの作品を使用中"
                    } else {
                        reason
                    };
                    ui.colored_label(RED, format!("保存できません　{reason}"));
                    if ui
                        .add_enabled(!d.waiting(), Button::new("もう一度"))
                        .clicked()
                    {
                        d.write(failed_mode.unwrap_or(Mode::Save));
                    }
                });
            });
        }
        if d.screen_id() != "references" {
            motion::panel(d, ui);
        }
        if !d.jobs.is_empty() {
            Panel::bottom("jobs").show(ui, |ui| d.job_list(ui));
        }
        if d.outside.arrived.is_some()
            || d.outside.connected()
            || !d.solo
            || !d.error.is_empty() && d.hidden.is_none()
        {
            let show_error = !save_error
                && !d.error.is_empty()
                && d.hidden.is_none()
                && self.dialog != Some(Dialog::Blocked);
            let shelf_error = show_error && d.screen_id() == "references";
            let warning = Color32::from_rgb(255, 155, 123);
            if shelf_error {
                // 復元ボタンの幅にかかわらず、再保存の手順まで読めるようにする。
                let font = TextStyle::Body.resolve(ui.style());
                let width = (ui.available_width() - 20.).max(1.);
                let message = ui.painter().layout(d.error.clone(), font, warning, width);
                Panel::bottom("reference-save-error")
                    .exact_size(message.size().y + 8.)
                    .resizable(false)
                    .frame(
                        Frame::new()
                            .fill(DARK)
                            .inner_margin(Margin::symmetric(10, 4)),
                    )
                    .show(ui, |ui| {
                        ui.label(message);
                    });
            }
            d.sheet_window(ui.ctx());
            Panel::bottom("status")
                .exact_size(30.)
                .resizable(false)
                .frame(Frame::new().fill(DARK))
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().interact_size.y = 24.;
                        ui.add_space(10.);
                        widgets::dark(ui);
                        outside::arrival(d, ui);
                        if d.outside.connected()
                            && ui
                                .add(outside::status("接続中"))
                                .on_hover_text("切断")
                                .clicked()
                        {
                            d.outside.open = true;
                        }
                        if d.screen_id() != "references" {
                            motion::toggle(d, ui);
                            d.cel_time(ui);
                        }
                        ui.label(d.view_scale());
                        ui.separator();
                        if shelf_error {
                            return;
                        }
                        if show_error {
                            ui.add(Label::new(RichText::new(&d.error).color(warning)).truncate())
                                .on_hover_text(&d.error);
                        } else if d.restored {
                            let undo = bindings::label(ui.ctx(), "undo");
                            ui.label(if undo.is_empty() {
                                "元に戻す操作で続きに戻れます".into()
                            } else {
                                format!("{undo}で続きに戻れます")
                            });
                        } else if !d.status.is_empty() {
                            ui.label(&d.status);
                        } else {
                            ui.label(&self.error);
                        }
                    });
                });
        }
        compare::consult(d, ui, &self.config);
        CentralPanel::default()
            .frame(Frame::new().fill(PANEL))
            .show(ui, |ui| d.body(ui));
        if let Some(id) = d.hidden
            && self.dialog.is_none()
        {
            let pos = d.attempted + vec2(10., 12.);
            Area::new(Id::unique("hidden-layer"))
                .order(Order::Foreground)
                .movable(false)
                .fixed_pos(pos)
                .constrain_to(d.rect)
                .show(ui.ctx(), |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_max_width(320.);
                        ui.label(&d.error);
                        if primary(ui, "表示する").clicked() {
                            d.toggle(id);
                        }
                    });
                });
        }
        if duplicate {
            self.duplicate_project();
        } else if new {
            self.leave(Exit::New)
        } else if open {
            self.pick_open()
        } else if home {
            self.leave(Exit::Home)
        }
    }
    fn modal(&mut self, ctx: &Context, kind: Dialog) {
        Modal::new(Id::unique(format!("{kind:?}"))).show(ctx, |ui| {
            if self.picker.busy() {
                ui.disable()
            }
            ui.set_width(if kind == Dialog::Commands {
                (ctx.content_rect().width() - 40.).clamp(1., 410.)
            } else {
                410.
            });
            ui.add_space(6.);
            match kind {
                Dialog::New => {
                    self.creation(ui);
                    return;
                }
                Dialog::Open => {
                    let label = if let Some((_, name)) = &self.missing {
                        ui.heading(format!("「{name}」が見つかりません"));
                        "場所を選ぶ"
                    } else {
                        ui.heading("作品フォルダを開く");
                        "作品フォルダを選ぶ"
                    };
                    if primary(ui, label).clicked() {
                        self.pick_open()
                    }
                }
                Dialog::Blocked => {
                    let d = self.doc.as_mut().unwrap();
                    ui.heading(format!(
                        "「{}」の続きを自動保存できません",
                        fitted(ui, &d.editor.project().name, 225., 18.)
                    ));
                    ui.label(
                        d.error
                            .split_once('。')
                            .map_or(d.error.as_str(), |(_, reason)| reason),
                    );
                    if primary(ui, "別の場所に素材ごとコピー").clicked() {
                        self.picker.start(Purpose::Copy, self.projects.clone());
                    }
                    if ui.button("保存を再試行").clicked() {
                        self.error.clear();
                        d.flush(None);
                        self.after_save = true;
                        self.dialog = None
                    }
                }
                Dialog::Jobs => {
                    let d = self.doc.as_mut().unwrap();
                    let finished = d.jobs.is_empty() && !d.state.references.busy();
                    if finished {
                        ui.label("処理が終わりました。");
                    } else {
                        ui.heading("処理が続いています");
                        if d.state.references.busy() {
                            ui.label("資料を取り込み中…");
                        }
                        d.job_list(ui);
                    }
                    if ui
                        .button(if finished {
                            "閉じる"
                        } else {
                            "処理を取りやめて閉じる"
                        })
                        .clicked()
                    {
                        d.jobs.clear();
                        d.state.references.cancel_imports();
                        if let Some(dest) = self.leaving.take() {
                            self.leave(dest)
                        }
                    }
                }
                Dialog::Commands => self.commands(ui),
            }
            if !self.error.is_empty()
                && !(kind == Dialog::Open
                    && self.missing.is_some()
                    && self.error.contains("が見つかりません"))
            {
                ui.colored_label(RED, &self.error);
            }
            if self.dialog == Some(kind)
                && ui
                    .button(match kind {
                        Dialog::Jobs | Dialog::Blocked => "編集に戻る",
                        Dialog::Commands => "閉じる",
                        _ => "キャンセル",
                    })
                    .clicked()
            {
                self.dialog = None;
                self.missing = None;
                self.leaving = None;
                self.error.clear()
            }
        });
    }
}
fn primary(ui: &mut Ui, name: &str) -> Response {
    let r = ui.add(widgets::primary_button(name));
    #[cfg(feature = "replay")]
    replay::mark(name, &r);
    r
}
fn dark_button(ui: &mut Ui, name: &str) -> Response {
    let r = ui.button(name);
    #[cfg(feature = "replay")]
    replay::mark(name, &r);
    r
}
fn header(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Panel::top("header")
        .resizable(false)
        .exact_size(46.)
        .frame(
            Frame::new()
                .fill(DARK)
                .inner_margin(Margin::symmetric(10, 0)),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                widgets::dark(ui);
                content(ui)
            });
        });
}
fn brand(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(23., 18.), Sense::hover());
    for x in [3., 13.] {
        ui.painter().line_segment(
            [
                r.left_bottom() + vec2(x, 0.),
                r.left_top() + vec2(x + 5., 0.),
            ],
            Stroke::new(6., Color32::from_rgb(250, 80, 54)),
        );
    }
    ui.label(
        RichText::new("Theorenderer")
            .font(
                if ui
                    .ctx()
                    .fonts(|f| f.families().contains(&FontFamily::Name("Bold".into())))
                {
                    FontId::new(19., FontFamily::Name("Bold".into()))
                } else {
                    FontId::proportional(19.)
                },
            )
            .color(WHITE),
    );
    ui.add_space(12.);
}
#[cfg(test)]
mod tests;

fn egui_text_focused(ctx: &Context, id: Id) -> bool {
    eframe::egui::text_edit::TextEditState::load(ctx, id).is_some()
}

fn fitted(ui: &Ui, name: &str, width: f32, size: f32) -> String {
    let font = FontId::proportional(size);
    let measure = |s: String| ui.painter().layout_no_wrap(s, font.clone(), DARK).size().x;
    if measure(name.to_owned()) <= width {
        return name.to_owned();
    }
    let offsets: Vec<_> = name.char_indices().map(|(n, _)| n).collect();
    let i = offsets.partition_point(|&end| measure(format!("{}…", &name[..end])) <= width);
    let end = offsets[i.saturating_sub(1)];
    format!("{}…", &name[..end])
}
fn reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    let message = e.to_string();
    if message.starts_with("ほかの画面で資料") || message.starts_with("資料の情報") {
        return message;
    }
    if message == storage::CONFLICT {
        return storage::CONFLICT.into();
    }
    match e.kind() {
        StorageFull => "空き容量が足りません。空きを増やすか、別の場所を選んでください。".into(),
        PermissionDenied => {
            "この場所へのアクセスが許可されていません。アクセス権を確認してください。".into()
        }
        WouldBlock => "作品を使用中です。少し待ってからもう一度試してください。".into(),
        NotFound => "フォルダが見つかりません。場所を確認してください。".into(),
        AlreadyExists => "同じ名前のフォルダがあります。別の名前を指定してください。".into(),
        _ => format!("{e}。作品フォルダを確認してください。"),
    }
}
