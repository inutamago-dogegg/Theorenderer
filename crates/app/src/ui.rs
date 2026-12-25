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
mod creation;
mod doc;
mod folder;
mod fonts;
mod preview;
mod title;
use doc::Doc;
use folder::{Picker, Purpose};
const DARK: Color32 = Color32::from_rgb(57, 57, 54);
const WHITE: Color32 = Color32::from_rgb(238, 237, 232);
const RED: Color32 = Color32::from_rgb(206, 49, 29);
const PAPER: Color32 = Color32::from_rgb(237, 234, 230);
const PANEL: Color32 = Color32::from_rgb(212, 208, 200);
fn setup() -> egui_wgpu::WgpuSetup {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    if render::warp_only() {
        setup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
            adapters
                .iter()
                .find(|a| render::is_warp(a) && surface.is_none_or(|s| a.is_surface_supported(s)))
                .cloned()
                .ok_or_else(|| "Microsoft Basic Render Driver が見つかりません。".into())
        }));
    }
    setup.device_descriptor = Arc::new(|_| wgpu::DeviceDescriptor {
        required_features: wgpu::Features::PASSTHROUGH_SHADERS,
        // 同じ装置でビルド時の DXIL だけを使う。
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        ..Default::default()
    });
    egui_wgpu::WgpuSetup::CreateNew(setup)
}
pub fn run() -> eframe::Result {
    let opts = eframe::NativeOptions {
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
            viewport: opts.viewport.with_active(false),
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
            let home = PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default());
            let settings = env::var_os("THEORENDERER_CONFIG")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join("AppData/Local/Theorenderer"));
            let projects = env::var_os("THEORENDERER_PROJECTS")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    folder::native::documents()
                        .unwrap_or_else(|| home.join("Documents"))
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
    ctx.set_fonts(fonts::system());
    ctx.set_theme(Theme::Light);
    let mut v = Visuals::light();
    v.panel_fill = PANEL;
    v.window_fill = PAPER;
    v.extreme_bg_color = PAPER;
    v.override_text_color = Some(Color32::from_rgb(39, 39, 37));
    v.selection.bg_fill = RED;
    v.selection.stroke = Stroke::new(1., Color32::WHITE);
    v.widgets.inactive.weak_bg_fill = PAPER;
    v.widgets.inactive.bg_stroke = Stroke::new(1., Color32::from_rgb(147, 144, 136));
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.window_margin = Margin::same(8);
        s.visuals.window_corner_radius = CornerRadius::same(2);
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.active,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(2);
        }
        for ty in [TextStyle::Body, TextStyle::Button] {
            s.text_styles.insert(ty, FontId::proportional(12.5));
        }
        s.spacing.interact_size = vec2(36., 27.);
        s.spacing.button_padding = vec2(8., 4.);
        s.spacing.item_spacing = vec2(7., 6.);
    });
}
#[derive(Serialize, Deserialize, Clone)]
struct Recent {
    name: String,
    path: PathBuf,
    opened: String,
    #[serde(skip)]
    preview: Option<TextureHandle>,
    #[serde(skip)]
    unavailable: bool,
}
fn date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        + 9 * 3600;
    let mut days = secs / 86400;
    let mut year = 1970;
    loop {
        let n = if leap(year) { 366 } else { 365 };
        if days < n {
            break;
        }
        days -= n;
        year += 1;
    }
    let mut month = 1;
    for n in [
        31,
        if leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < n {
            break;
        }
        days -= n;
        month += 1;
    }
    format!(
        "{year}/{month:02}/{:02}  {:02}:{:02}",
        days + 1,
        secs / 3600 % 24,
        secs / 60 % 60
    )
}
fn leap(y: u32) -> bool {
    y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400))
}
struct Gpu {
    state: egui_wgpu::RenderState,
    renderer: render::Renderer,
}
impl Gpu {
    fn image(&self, p: &Project, id: &mut Option<TextureId>) -> std::io::Result<()> {
        let tex = self.renderer.screen(p, p.workspace.time)?;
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
            *id = Some(r.register_native_texture_with_sampler_options(&self.state.device, &view, f))
        }
        Ok(())
    }
}
#[derive(PartialEq, Clone, Copy, Debug)]
enum Dialog {
    New,
    Open,
    Blocked,
    Commands,
}
enum Exit {
    Open(Box<Doc>),
    New,
    Home,
    Quit,
}
#[cfg(feature = "replay")]
mod replay;
struct Studio {
    #[cfg(feature = "replay")]
    replay: Option<replay::Run>,
    config: PathBuf,
    projects: PathBuf,
    recent: Vec<Recent>,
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
    search: String,
    command: String,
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
    creating: Option<Doc>,
    focus: bool,
}
impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
        #[cfg(feature = "replay")]
        if let Some(mut r) = self.replay.take() {
            r.tick(self, ui.ctx());
            self.replay = Some(r);
        }
    }
    #[cfg(feature = "replay")]
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if let Some(r) = &mut self.replay {
            r.input(input)
        }
    }
}
impl Studio {
    fn new(config: PathBuf, projects: PathBuf, state: Option<egui_wgpu::RenderState>) -> Self {
        let gpu = state.map(|state| Gpu {
            renderer: render::Renderer::init(state.device.clone(), state.queue.clone()),
            state,
        });
        let mut recent: Vec<Recent> = fs::read(config.join("recent.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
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
            config,
            projects,
            recent,
            load: None,
            gpu,
            doc: None,
            dialog: None,
            leaving: None,
            alternate: None,
            after_save: false,
            #[cfg(feature = "replay")]
            replay: replay::Run::new(),
            quit: false,
            ime: false,
            ime_commit: None,
            search: String::new(),
            command: String::new(),
            name: String::new(),
            location,
            remembered,
            form: Default::default(),
            title: Default::default(),
            picker: Picker::default(),
            width: 1920,
            height: 1080,
            white: true,
            error: String::new(),
            creating: None,
            focus: false,
        }
    }
    fn enter(&mut self, doc: Doc) {
        self.dialog = None;
        self.error.clear();
        self.search.clear();
        self.load = None;
        for r in &mut self.recent {
            r.preview = None;
            r.unavailable = false;
        }
        self.recent.retain(|r| r.path != doc.path);
        self.recent.insert(
            0,
            Recent {
                name: doc.editor.project().name.clone(),
                path: doc.path.clone(),
                opened: date(),
                preview: None,
                unavailable: false,
            },
        );
        self.save_recents();
        self.doc = Some(doc);
    }
    fn open(&mut self, path: PathBuf) {
        let path = if path.ends_with("project.json") {
            path.parent().unwrap().to_owned()
        } else {
            path
        };
        match storage::Writer::open(path.clone()) {
            Err(e) => {
                self.dialog = Some(Dialog::Open);
                self.error = if e.kind() == std::io::ErrorKind::WouldBlock {
                    "この作品は別のウィンドウで開いています".into()
                } else if !path.join("project.json").exists() {
                    "場所が変わったか、削除されています。作品フォルダを指定し直してください。"
                        .into()
                } else {
                    format!("作品を開けません。{}", reason(&e))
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
                    doc.error = notice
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
        let name = &self.name;
        let path = self.location.join(creation::folder_name(name));
        let mut p = Project::new(name.into(), self.width, self.height)?;
        p.white = self.white;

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
            d.flush(None);
            self.after_save = true
        } else {
            self.finish_leave()
        }
    }
    fn finish_leave(&mut self) {
        if let Some(mut d) = self.doc.take() {
            if let (Some(g), Some(id)) = (&self.gpu, d.texture.take()) {
                g.renderer.release_images();
                g.state.renderer.write().free_texture(&id)
            }
            if let Some(path) = self.alternate.take() {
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
        if blocked {
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(
                        e,
                        Event::Key {
                            key: Key::Enter | Key::Escape,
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
            if self.dialog.is_some() {
                self.dialog = None;
                self.form = Default::default();
                self.leaving = None;
                self.error.clear()
            } else if let Some(d) = &mut self.doc {
                d.cancel()
            }
            return;
        }
        if self.dialog.is_none()
            && self.doc.as_ref().is_some_and(|d| d.solo)
            && ctx.input(|i| i.key_pressed(Key::Tab))
        {
            self.doc.as_mut().unwrap().solo = false;
            ctx.memory_mut(|m| m.stop_text_input());
            return;
        }
        if self.dialog.is_some()
            || ctx
                .memory(|m| m.focused())
                .is_some_and(|id| egui_text_focused(ctx, id))
        {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        if ctx.input(|i| i.modifiers.command || i.modifiers.ctrl) {
            if pressed(Key::K) {
                self.command.clear();
                self.dialog = Some(Dialog::Commands);
                self.focus = true
            } else if let Some(d) = &mut self.doc {
                if pressed(Key::S) {
                    d.write(Mode::Save)
                }
                if pressed(Key::Z) {
                    d.history(true)
                }
                if pressed(Key::Y) {
                    d.history(false)
                }
            }
        } else if let Some(d) = &mut self.doc {
            if pressed(Key::OpenBracket) || pressed(Key::CloseBracket) {
                let b = &mut d.editor.workspace().brush;
                let grow = pressed(Key::CloseBracket);
                let x = b.diameter;
                let below = |limit| x < limit || (!grow && x == limit);
                let step = if below(10.) {
                    1.
                } else if below(30.) {
                    2.
                } else if below(100.) {
                    5.
                } else if below(200.) {
                    10.
                } else {
                    25.
                };
                b.diameter = (x + if grow { step } else { -step }).clamp(1., 500.);
            }
            for key in [Key::B, Key::E, Key::H] {
                if pressed(key) {
                    d.tool(key)
                }
            }
            if pressed(Key::Tab) {
                d.solo = !d.solo
            }
        }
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
                    self.error="選んだフォルダに作品がありません。作品を保存したフォルダを選んでください。".into();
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
                        "同じ名前のコピーがあります。別のフォルダを選んでください。".into();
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
        if ctx.input(|i| i.viewport().close_requested())
            && (self.title.editing.is_some() || self.title.busy())
        {
            self.title.commit = self.title.editing.is_some();
            self.title.closing = true;
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        self.poll_title(&ctx);
        if self.title.closing && !self.title.busy() {
            self.title.closing = false;
            self.leave(Exit::Quit);
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.title.busy()
            && !self.quit
            && (self.doc.is_some() || self.creating.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.doc.is_some() && !self.after_save && !self.picker.busy() {
                self.leave(Exit::Quit)
            }
        }
        if !self.after_save && !self.picker.busy() && self.creating.is_none() && !self.title.busy()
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
                if !self.form.duplicate {
                    self.error.push_str(" 別の保存先を選んでください。");
                }
                self.creating = None
            }
        }
        if let Some(d) = &mut self.doc {
            d.poll(&ctx);
            if d.conflict && !self.after_save {
                self.dialog = Some(Dialog::Blocked);
                d.conflict = false;
            }
            if self.after_save && !d.waiting() {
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
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.after_save || self.picker.busy() || self.title.busy() {
            ui.disable()
        }
        if self.doc.is_some() {
            self.work(ui)
        } else {
            self.home(ui)
        }
        if let Some(dialog) = self.dialog {
            self.modal(&ctx, dialog)
        }
        if let Some(d) = &mut self.doc
            && d.needs_write
            && !d.painting
            && !d.waiting()
            && !self.after_save
            && self.dialog != Some(Dialog::Blocked)
        {
            d.write(Mode::Recovery)
        }
        if self.picker.busy()
            || self.creating.is_some()
            || self.doc.as_ref().is_some_and(|d| d.waiting() || d.refresh)
            || self.quit
        {
            ctx.request_repaint_after(Duration::from_millis(20))
        }
    }
    fn home(&mut self, ui: &mut Ui) {
        preview::Load::poll(&mut self.load, &mut self.recent, ui.ctx());
        header(ui, |ui| {
            brand(ui);
            ui.label("作品一覧");
        });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::from_rgb(189, 186, 178))
                    .inner_margin(30),
            )
            .show(ui, |ui| {
                ui.add_space(68.);
                let margin = ((ui.available_width() - 1072.) * 0.5).max(0.);
                let width = (ui.available_width().min(1072.) - 40.) / 3.;
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    ui.allocate_ui_with_layout(
                        vec2(width * 3. + 40., 32.),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui.button("作品を開く").clicked() {
                                self.pick_open()
                            }
                            let new = ui.button("作品を新しく作る");
                            #[cfg(feature = "replay")]
                            replay::mark("作品を新しく作る", &new);
                            if new.clicked() {
                                self.new_dialog()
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
                ui.add_space(31.);
                if !self.error.is_empty() && self.dialog.is_none() {
                    ui.colored_label(RED, &self.error);
                }
                if !self.error.is_empty() && self.dialog.is_none() {
                    ui.colored_label(RED, &self.error);
                }
                if self.recent.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(margin);
                        ui.label("まだ作品はありません");
                    });
                }
                let mut open = None;
                let query = self.search.to_lowercase();
                let mut cards = Vec::new();
                for r in &mut self.recent {
                    if r.name.to_lowercase().contains(&query) {
                        cards.push(r)
                    } else {
                        r.preview = None;
                    }
                }
                ui.spacing_mut().item_spacing = vec2(16., 20.);
                let row_height = width * 9. / 16. + 90.;
                ScrollArea::vertical().show_rows(
                    ui,
                    row_height,
                    cards.len().div_ceil(3),
                    |ui, rows| {
                        for (i, row) in cards.chunks_mut(3).enumerate() {
                            if !rows.contains(&i) {
                                for r in row {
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
                                        Frame::new()
                                            .fill(PANEL)
                                            .corner_radius(2)
                                            .stroke(Stroke::new(1., Color32::from_gray(155)))
                                            .inner_margin(0)
                                            .show(ui, |ui| {
                                                ui.vertical(|ui| {
                                                    ui.set_width(width);
                                                    ui.spacing_mut().item_spacing = vec2(7., 9.);
                                                    let (rect, image) = ui.allocate_exact_size(
                                                        vec2(width, width * 9. / 16.),
                                                        Sense::click(),
                                                    );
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
                                                        ui.label(&r.opened);
                                                    });
                                                    ui.add_space(6.);
                                                });
                                            });
                                    }
                                },
                            );
                        }
                    },
                );
                if let Some(path) = open {
                    self.open(path)
                }
            });
    }
    fn new_dialog(&mut self) {
        self.form = Default::default();
        self.name = "作品1".into();
        self.width = 1920;
        self.height = 1080;
        self.white = true;
        self.inspect(true);
        self.dialog = Some(Dialog::New);
        self.error.clear();
        self.focus = true;
    }
    fn work(&mut self, ui: &mut Ui) {
        let d = self.doc.as_mut().unwrap();
        if d.refresh {
            let p = d.editor.project();
            let preview = d.opacity.map(|v| p.preview_opacity(v));
            if let Some(g) = &self.gpu
                && let Err(e) = g.image(preview.as_ref().unwrap_or(p), &mut d.texture)
            {
                d.error = format!("描画できません。{}", reason(&e))
            }
            d.refresh = false;
        }
        let mut home = false;
        let mut new = false;
        let mut open = false;
        if !d.solo {
            header(ui, |ui| {
                if dark_button(ui, "‹ 作品一覧に戻る").clicked() {
                    home = true
                }
                if ui.available_width() > 970. {
                    brand(ui);
                    let (rect, _) = ui.allocate_exact_size(vec2(52., 46.), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, 0, Color32::from_gray(38));
                    p.rect_filled(
                        Rect::from_min_max(rect.left_bottom() - vec2(0., 3.), rect.right_bottom()),
                        0,
                        Color32::from_rgb(250, 80, 54),
                    );
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "制作",
                        FontId::proportional(14.),
                        WHITE,
                    );
                }
                ui.separator();
                let w = if ui.available_width() < 710. {
                    80.
                } else {
                    158.
                };
                self.title
                    .field(ui, &d.path, &d.editor.project().name, w, false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary(ui, "この時点を保存   Ctrl+S").clicked() {
                        d.write(Mode::Save)
                    }
                    if dark_button(ui, "別の作品を開く").clicked() {
                        open = true
                    }
                    if dark_button(ui, "作品を新しく作る").clicked() {
                        new = true
                    }
                    if dark_button(ui, "コマンドを探す   Ctrl+K").clicked() {
                        self.dialog = Some(Dialog::Commands);
                        self.command.clear();
                        self.focus = true;
                    }
                });
            });
            Panel::top("bar")
                .exact_size(42.)
                .resizable(false)
                .frame(Frame::new().fill(Color32::from_rgb(228, 225, 218)))
                .show(ui, |ui| d.toolbar(ui));
        }
        if !d.solo || !d.error.is_empty() {
            Panel::bottom("status")
                .exact_size(27.)
                .resizable(false)
                .frame(Frame::new().fill(DARK))
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.add_space(10.);
                        ui.visuals_mut().override_text_color = Some(WHITE);
                        ui.label(format!("{:.0} %", d.editor.project().workspace.zoom * 100.));
                        ui.separator();
                        if d.dirty
                            && !d.waiting()
                            && dark_button(ui, "保存した時点に戻す").clicked()
                        {
                            d.restore()
                        }
                        if !d.error.is_empty() && self.dialog != Some(Dialog::Blocked) {
                            ui.add(
                                Label::new(
                                    RichText::new(&d.error).color(Color32::from_rgb(255, 155, 123)),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&d.error);
                        } else if d.waiting() {
                            ui.label("書き込み中…");
                        } else if !d.status.is_empty() {
                            ui.label(&d.status);
                        } else {
                            ui.label(&self.error);
                        }
                    });
                });
        }
        CentralPanel::default()
            .frame(Frame::new().fill(PANEL))
            .show(ui, |ui| d.body(ui));
        if new {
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
            ui.set_width(410.);
            ui.add_space(6.);
            match kind {
                Dialog::New => {
                    self.creation(ui);
                    return;
                }
                Dialog::Open => {
                    ui.heading("作品を開く");
                    if primary(ui, "作品フォルダを選ぶ").clicked() {
                        self.pick_open()
                    }
                }
                Dialog::Blocked => {
                    let d = self.doc.as_mut().unwrap();
                    ui.heading(format!(
                        "「{}」の続きを残せません",
                        short(&d.editor.project().name, 14)
                    ));
                    ui.label(
                        d.error
                            .split_once('。')
                            .map_or(d.error.as_str(), |(_, reason)| reason),
                    );
                    if primary(ui, "別の場所に保存").clicked() {
                        self.picker.start(Purpose::Copy, self.projects.clone());
                    }
                    if ui.button("元の場所にもう一度保存").clicked() {
                        self.error.clear();
                        d.flush(None);
                        self.after_save = true;
                        self.dialog = None
                    }
                }
                Dialog::Commands => {
                    ui.heading("コマンドを探す");
                    let r = ui.add(
                        TextEdit::singleline(&mut self.command)
                            .align(Align2::LEFT_CENTER)
                            .hint_text("コマンド名で検索")
                            .desired_width(400.),
                    );
                    ui.ctx()
                        .accesskit_node_builder(r.id, |n| n.set_label("コマンド名で検索"));
                    if self.focus {
                        r.request_focus();
                        self.focus = false
                    }
                    let (up, down);
                    let mut list = vec![("作品を新しく作る", ""), ("作品を開く", "")];
                    if let Some(d) = &self.doc {
                        list.extend([
                            ("作品名を変更", ""),
                            ("ブラシ", "B"),
                            ("消しゴム", "E"),
                            ("表示を移動", "H"),
                            ("この時点を保存", "Ctrl+S"),
                        ]);
                        let i = d.selected_index();
                        let layers = d.editor.project().layers();
                        let name = short(&layers[i].name, 15);
                        up = format!("『{name}』を上へ");
                        down = format!("『{name}』を下へ");
                        if i + 1 < layers.len() {
                            list.push((&up, ""));
                        }
                        if i > 0 {
                            list.push((&down, ""));
                        }
                        if d.dirty && !d.waiting() {
                            list.push(("保存した時点に戻す", ""))
                        }
                        if d.editor.can_undo() {
                            list.push(("元に戻す", "Ctrl+Z"))
                        }
                        if d.editor.can_redo() {
                            list.push(("やり直す", "Ctrl+Y"))
                        }
                        list.extend([
                            (
                                if d.solo {
                                    "道具と欄を表示"
                                } else {
                                    "作品だけ表示"
                                },
                                "Tab",
                            ),
                            ("作品全体を表示", ""),
                            ("配置を初期状態に戻す", ""),
                            ("作品一覧に戻る", ""),
                        ]);
                    }
                    ScrollArea::vertical().max_height(390.).show(ui, |ui| {
                        for (name, key) in list {
                            if name.contains(&self.command)
                                && ui
                                    .button(if key.is_empty() {
                                        name.to_string()
                                    } else {
                                        format!("{name}    {key}")
                                    })
                                    .clicked()
                            {
                                self.dialog = None;
                                match name {
                                    "作品を新しく作る" => self.leave(Exit::New),
                                    "作品を開く" => self.pick_open(),
                                    "作品一覧に戻る" => self.leave(Exit::Home),
                                    _ => {
                                        let d = self.doc.as_mut().unwrap();
                                        match name {
                                            "作品名を変更" => {
                                                d.solo = false;
                                                self.title.begin(
                                                    d.path.clone(),
                                                    d.editor.project().name.clone(),
                                                );
                                            }
                                            "ブラシ" => d.tool(Key::B),
                                            "消しゴム" => d.tool(Key::E),
                                            "表示を移動" => d.tool(Key::H),
                                            "保存した時点に戻す" => d.restore(),
                                            "この時点を保存" => d.write(Mode::Save),
                                            "元に戻す" => d.history(true),
                                            "やり直す" => d.history(false),
                                            "作品だけ表示" | "道具と欄を表示" => {
                                                d.solo = !d.solo
                                            }
                                            "作品全体を表示" => d.fit(),
                                            "配置を初期状態に戻す" => d.reset(),
                                            _ if name.ends_with("を上へ") => {
                                                d.move_selected(true)
                                            }
                                            _ => d.move_selected(false),
                                        }
                                    }
                                }
                            }
                        }
                    });
                }
            }
            if !self.error.is_empty() {
                ui.colored_label(RED, &self.error);
            }
            if self.dialog == Some(kind)
                && ui
                    .button(match kind {
                        Dialog::Blocked => "作品に戻る",
                        Dialog::Commands => "閉じる",
                        _ => "キャンセル",
                    })
                    .clicked()
            {
                self.dialog = None;
                self.leaving = None;
                self.error.clear()
            }
        });
    }
}
fn primary(ui: &mut Ui, name: &str) -> Response {
    let r = ui.add(Button::new(RichText::new(name).color(Color32::WHITE)).fill(RED));
    #[cfg(feature = "replay")]
    replay::mark(name, &r);
    r
}
fn dark_button(ui: &mut Ui, name: &str) -> Response {
    let r = ui.add(
        Button::new(RichText::new(name).color(WHITE))
            .fill(Color32::from_rgb(66, 66, 63))
            .stroke(Stroke::new(1., Color32::from_rgb(35, 35, 34))),
    );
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
                ui.visuals_mut().override_text_color = Some(WHITE);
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

fn short(name: &str, limit: usize) -> String {
    let name = name.trim().replace(['\r', '\n', '\t'], " ");
    if name.is_empty() {
        return "新しい作品".into();
    }
    if name.chars().count() <= limit {
        return name;
    }
    format!(
        "{}…{}",
        name.chars().take(limit - 3).collect::<String>(),
        name.chars()
            .skip(name.chars().count() - 2)
            .collect::<String>()
    )
}
fn reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    if e.to_string() == storage::CONFLICT {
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
