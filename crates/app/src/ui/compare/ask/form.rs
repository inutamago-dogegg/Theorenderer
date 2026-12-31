use super::*;
use eframe::egui;

mod sheet;
const SEND: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
const PREVIEW_FAILED: &str = "絵の準備に失敗しました。";
type Shot = (Vec<u8>, ColorImage, Vec<f64>);
#[derive(Default)]
pub(super) struct Preview {
    contour: bool,
    pub(super) steps: bool,
    key: Option<(u64, Object, f64, BTreeSet<Object>)>,
    loading: Option<Receiver<Result<Shot, &'static str>>>,
    ready: Option<(Vec<u8>, TextureHandle, Vec<f64>)>,
    attach: bool,
    error: Option<&'static str>,
    motion: bool,
    selected: bool,
    removed: bool,
    reference: Option<std::sync::Arc<image::RgbaImage>>,
    options: bool,
}
fn selected_shot(p: Project, ids: &[Object]) -> Option<Shot> {
    let stage = p.selected_stage();
    let time = p.workspace.time;
    let (w, h) = p.stage_size(stage);
    let rgba = render::Renderer::new()
        .ok()?
        .selected_frame(p, stage, time.into(), ids)
        .ok()?;
    reference_shot(&image::RgbaImage::from_raw(w, h, rgba)?)
}
fn reference_shot(pixels: &image::RgbaImage) -> Option<Shot> {
    use image::ImageEncoder;
    let mut pixels = pixels.clone();
    for pixel in pixels.pixels_mut() {
        if pixel[3] == 0 {
            pixel.0 = [0; 4];
        }
    }
    let (w, h) = pixels.dimensions();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&pixels, w, h, image::ExtendedColorType::Rgba8)
        .ok()?;
    let im = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
    Some((png, im, Vec::new()))
}

fn render_shot(p: &Project) -> Option<Shot> {
    let bytes = render::png(p, p.workspace.time).ok()?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
        .read_info()
        .ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let im = ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf);
    Some((bytes, im, Vec::new()))
}
#[cfg(test)]
#[test]
fn confirmed_frame_is_reencoded_without_original_metadata() {
    let mut pixels = image::RgbaImage::from_pixel(8, 8, image::Rgba([15, 127, 33, 255]));
    pixels.put_pixel(0, 0, image::Rgba([255, 16, 76, 0]));
    let (png, preview, frames) = reference_shot(&pixels).unwrap();
    pixels.put_pixel(0, 0, image::Rgba([0; 4]));
    assert_eq!(preview.resolution(), [8, 8]);
    assert!(frames.is_empty());
    assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8(), pixels);
    let mut rest = &png[8..];
    while !rest.is_empty() {
        let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        assert!(matches!(&rest[4..8], b"IHDR" | b"IDAT" | b"IEND"));
        rest = &rest[12 + length..];
    }
}

// 返事を開き直しても、頼んだ時の案を同じ絵で見分けられるようにする。
pub(super) fn save_thumbnail(project: Project, path: PathBuf) -> Receiver<()> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        theo_core::priority::background();
        if let Some((_, image, _)) = render_shot(&project) {
            let (w, h) = (image.width(), image.height());
            let scale = (240.0 / w as f32).min(150.0 / h as f32);
            let cols = (w as f32 * scale).round().max(1.) as usize;
            let rows = (h as f32 * scale).round().max(1.) as usize;
            let mut bytes = vec![cols as u8, rows as u8];
            for y in 0..rows {
                for x in 0..cols {
                    let pixel = image.pixels()[(y * h / rows) * w + x * w / cols];
                    bytes.extend(pixel.to_array());
                }
            }
            let _ = Ask::write_new(&path.with_extension("thumb"), &bytes);
        }
        let _ = tx.send(());
    });
    rx
}

fn read_thumbnail(mut file: impl std::io::Read) -> Option<ColorImage> {
    let mut header = [0; 2];
    file.read_exact(&mut header).ok()?;
    let [w, h] = header.map(usize::from);
    if !(1..=240).contains(&w) || !(1..=150).contains(&h) {
        return None;
    }
    let mut rgba = vec![0; w * h * 4];
    file.read_exact(&mut rgba).ok()?;
    if file.read(&mut [0]).ok()? != 0 {
        return None;
    }
    Some(ColorImage::from_rgba_premultiplied([w, h], &rgba))
}

fn thumbnail<'a>(
    ui: &Ui,
    textures: &'a mut BTreeMap<PathBuf, TextureHandle>,
    path: &Path,
) -> Option<&'a TextureHandle> {
    if !textures.contains_key(path) {
        let image = read_thumbnail(fs::File::open(path.with_extension("thumb")).ok()?)?;
        textures.insert(
            path.to_owned(),
            ui.ctx()
                .load_texture("返事の絵", image, TextureOptions::LINEAR),
        );
    }
    textures.get(path)
}

#[test]
fn thumbnail_requires_exact_pixel_data() {
    let data = [1, 1, 35, 46, 68, 255, 0];
    assert_eq!(
        read_thumbnail(&data[..6]).unwrap().pixels()[0].to_array(),
        [35, 46, 68, 255]
    );
    assert!(read_thumbnail(&data[..5]).is_none());
    assert!(read_thumbnail(&data[..]).is_none());
    assert!(read_thumbnail(&[0, 1][..]).is_none());
    assert!(read_thumbnail(&[241, 1][..]).is_none());
}

impl Preview {
    #[cfg(any(test, feature = "replay"))]
    pub(in crate::ui) fn confirmed(&self) -> Option<bool> {
        self.ready.as_ref().map(|_| self.attach)
    }

    pub(super) fn request_words(&self, words: &str) -> String {
        if self.steps {
            let instructions = format!(
                "{} 効果名は{}。",
                steps::INSTRUCTIONS,
                render::effects::NAMES[1..].join("、")
            );
            return join_words(&instructions, words);
        }
        if self.attach
            && let Some((_, _, frames)) = &self.ready
            && !frames.is_empty()
        {
            let times = frames
                .iter()
                .map(|t| format!("{t:.3}"))
                .collect::<Vec<_>>()
                .join("、");
            return format!("{words}\n左上から順に{times}秒");
        }
        words.to_owned()
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        rev: u64,
        references: Option<&crate::ui::references::State>,
        allowed: bool,
        targets: (&BTreeSet<Object>, &BTreeSet<Object>),
    ) {
        let stage = p.selected_stage();
        let (scope, included) = targets;
        let pixels = references.and_then(|s| s.preview_pixels(p));
        let selected = self.selected;
        let options = self.options;
        if (!allowed && self.reference.is_none())
            || self
                .reference
                .as_ref()
                .is_some_and(|old| pixels.is_none_or(|now| !std::sync::Arc::ptr_eq(old, now)))
            || self.key.as_ref().is_some_and(|(r, s, t, ids)| {
                *r != rev || *s != stage || (!self.motion && *t != p.workspace.time)
                    // 資料の絵は、作品の何を送るかで変わらない。
                    || (self.reference.is_none() && ids != scope)
            })
        {
            *self = Self {
                contour: self.contour,
                selected,
                options,
                removed: self.removed,
                ..Default::default()
            };
        }
        if !allowed && references.is_none() {
            return;
        }
        let mut just_loaded = false;
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if self.motion {
                            "コマを並べています"
                        } else {
                            "絵を用意しています"
                        });
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return;
                }
                result => {
                    self.loading = None;
                    just_loaded = true;
                    let result = result.unwrap_or(Err(PREVIEW_FAILED));
                    self.error = result.as_ref().err().copied();
                    // 送る前にここで見て、違えば外せる。
                    self.attach = result.is_ok();
                    self.ready = result.ok().map(|(png, im, frames)| {
                        (
                            png,
                            ui.ctx().load_texture("送る絵", im, TextureOptions::LINEAR),
                            frames,
                        )
                    });
                }
            }
        }
        if let Some((_, texture, frames)) = &self.ready {
            let preview = if !frames.is_empty() {
                let cols = if frames.len() <= 4 { 2 } else { 3 };
                let rows = frames.len().div_ceil(cols);
                let size = texture.resolution_vec2();
                let step = vec2((size.x + 4.) / cols as f32, (size.y + 4.) / rows as f32);
                let tile = step - vec2(4., 4.);
                let width = (ui.available_width()
                    - (cols - 1) as f32 * ui.spacing().item_spacing.x)
                    / cols as f32;
                let scale = (width / tile.x).min(92. / rows as f32 / tile.y);
                ui.vertical(|ui| {
                    for (row, times) in frames.chunks(cols).enumerate() {
                        ui.horizontal_top(|ui| {
                            for (col, t) in times.iter().enumerate() {
                                let origin = vec2(col as f32 * step.x, row as f32 * step.y);
                                let uv = Rect::from_min_max(
                                    (origin / size).to_pos2(),
                                    ((origin + tile) / size).to_pos2(),
                                );
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    ui.add(
                                        Image::new(texture).uv(uv).fit_to_exact_size(tile * scale),
                                    );
                                    ui.label(format!("{t:.3}秒"));
                                });
                            }
                        });
                    }
                })
                .response
            } else {
                ui.add(
                    Image::new(texture)
                        .max_width(ui.available_width())
                        .max_height(92.),
                )
            };
            if self.reference.is_some() {
                ui.checkbox(&mut self.steps, "作り方を手順ごとに聞く");
            }
            if self.contour {
                if just_loaded {
                    ui.ctx().request_repaint();
                }
                return;
            }
            let remove = ui.button("絵を外す");
            if just_loaded && remove.rect.bottom() > ui.clip_rect().bottom() {
                ui.scroll_to_rect(preview.rect.union(remove.rect), Some(egui::Align::Center));
            }
            if remove.clicked() {
                self.remove();
            }
        } else {
            if let Some(error) = self.error {
                ui.label(error);
                if selected && ui.button("絵を外す").clicked() {
                    self.remove();
                    return;
                }
            }
            if self.contour && self.error.is_some() && !ui.button("絵を用意し直す").clicked()
            {
                return;
            }
            let prepare_selection =
                self.contour || (selected && self.key.is_none() && !self.removed);
            if !prepare_selection && !self.options && references.is_none() {
                return;
            }
            let single = if prepare_selection {
                true
            } else if references.is_some() {
                ui.add_enabled(pixels.is_some(), Button::new("今の資料の絵を添える"))
                    .clicked()
            } else {
                ui.button("今の絵を添える").clicked()
            };
            let motion = !prepare_selection && allowed && ui.button("動きのコマを添える").clicked();
            if single || motion {
                self.removed = false;
                self.motion = motion;
                let ids = (selected && single).then(|| {
                    included
                        .iter()
                        .copied()
                        .filter(|id| matches!(id.0, Kind::Layer | Kind::Object))
                        .collect::<Vec<_>>()
                });
                let objects = motion.then(|| included.clone());
                self.error = None;
                let (tx, rx) = mpsc::channel();
                self.key = Some((rev, stage, p.workspace.time, scope.clone()));
                self.loading = Some(rx);
                ui.ctx().request_repaint();
                self.reference = if single { pixels.cloned() } else { None };
                let reference = self.reference.clone();
                let p = p.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(if let Some(pixels) = reference {
                        reference_shot(&pixels).ok_or(PREVIEW_FAILED)
                    } else if let Some(ids) = ids {
                        selected_shot(p, &ids).ok_or(PREVIEW_FAILED)
                    } else if let Some(objects) = objects {
                        let times = sheet::times(&p, &objects);
                        if times.len() < 2 {
                            Err("節目を並べるには、異なる時刻のキーが必要です。")
                        } else {
                            sheet::render_sheet(&p, &times).ok_or(PREVIEW_FAILED)
                        }
                    } else {
                        render_shot(&p).ok_or(PREVIEW_FAILED)
                    });
                });
            }
        }
    }

    fn remove(&mut self) {
        *self = Self {
            selected: self.selected,
            removed: true,
            ..Default::default()
        };
    }

    pub(super) fn close(&mut self) {
        *self = Self {
            selected: self.selected,
            removed: self.removed,
            ..Default::default()
        };
    }
}
#[cfg(not(test))]
fn executable() -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(if cfg!(windows) { "codex.exe" } else { "codex" }))
        .find(|p| p.is_file())
}
pub(super) struct CachedDraft {
    revision: u64,
    stage: Object,
    scope: BTreeSet<Object>,
    automatic: bool,
    fixed: BTreeSet<Object>,
    draft: ai::Draft,
}
fn send_button(ui: &mut Ui, enabled: bool, by_key: bool) -> bool {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(enabled, |ui| primary(ui, "Codex に頼む"))
                .inner
                .on_hover_text(ui.ctx().format_shortcut(&SEND))
                .clicked()
        })
        .inner
    })
    .inner
        || by_key && enabled
}
impl Ask {
    pub(in crate::ui) fn conversation(&self) -> Option<ai::Conversation> {
        if self.contour.active {
            return Some(ai::Conversation::Once);
        }
        Some(match self.mode {
            1 => ai::Conversation::New,
            2 => ai::Conversation::Resume(self.thread.clone()?),
            _ => ai::Conversation::Once,
        })
    }

    #[cfg(not(test))]
    fn connect(&mut self) -> Option<&ai::Connection> {
        let path = executable()?;
        if self
            .connection
            .as_ref()
            .is_none_or(|c| c.executable() != path)
        {
            #[cfg(feature = "replay")]
            let trial = std::env::var_os("THEORENDERER_REPLAY").is_some();
            #[cfg(not(feature = "replay"))]
            let trial = false;
            self.connection = Some(if trial {
                ai::Connection::for_trial(path)
            } else {
                ai::Connection::new(path)
            });
        }
        self.connection.as_ref()
    }
    fn continues(&mut self, conversation: &str) -> bool {
        #[cfg(test)]
        {
            self.gone.as_deref() != Some(conversation)
        }
        #[cfg(not(test))]
        {
            #[cfg(feature = "replay")]
            if conversation == "replay" {
                return true;
            }
            self.connect().is_some_and(|c| c.continues(conversation))
        }
    }
    /// Codex から消えた会話は、続きとして選べないようにする。返事はそのまま読める。
    pub(super) fn forget_ended(&mut self) {
        if self
            .checked
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(1))
        {
            return;
        }
        let Some(id) = self.thread.clone() else {
            return;
        };
        self.checked = Some(std::time::Instant::now());
        if !self.continues(&id) {
            self.thread = None;
            self.checked = None;
            if self.mode == 2 {
                self.mode = 1;
            }
        }
    }

    fn provider(&mut self) -> Option<Box<dyn Provider + Send>> {
        let conversation = self.conversation()?;
        #[cfg(all(feature = "replay", not(test)))]
        if std::env::var_os("THEORENDERER_REPLAY").is_some()
            && std::env::var("REPLAY_PHASE").as_deref() != Ok("ask")
            && std::env::var_os("REPLAY_CODEX").is_none()
        {
            return Some(Box::new(crate::ui::replay::compare::Reply));
        }
        #[cfg(test)]
        {
            let _ = conversation;
            self.fake.take()
        }
        #[cfg(not(test))]
        {
            Some(Box::new(ai::Codex {
                connection: self.connect()?.clone(),
                conversation,
            }))
        }
    }
    /// 頼み文の欄。Ctrl+Enterで送るよう押されたら真を返す。
    fn words_input(&mut self, ui: &mut Ui) -> bool {
        let question = if self.contour.active {
            "何を囲む？"
        } else if self.thread.is_some() && self.mode == 2 {
            "もう少しどうしたい？"
        } else {
            "どう変えてみたい？"
        };
        ui.input(|i| {
            for event in &i.events {
                if let egui::Event::Ime(ime) = event {
                    self.unsent.composing =
                        matches!(ime, egui::ImeEvent::Preedit { text, .. } if !text.is_empty());
                }
            }
        });
        let id = Id::unique(if self.contour.active {
            "contour-words"
        } else {
            "ask-words"
        });
        let send = self.job.is_none()
            && !self.unsent.composing
            && ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_shortcut(&SEND));
        let input = ui
            .add(
                TextEdit::multiline(if self.contour.active {
                    &mut self.contour.words
                } else {
                    &mut self.words
                })
                .id(id)
                .background_color(Color32::WHITE)
                .frame(
                    Frame::new()
                        .fill(Color32::WHITE)
                        .stroke(Stroke::new(1., Color32::GRAY))
                        .inner_margin(6),
                )
                .hint_text(question)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
            )
            .accessible_name(question);
        #[cfg(feature = "replay")]
        crate::ui::replay::mark("依頼文", &input);
        #[cfg(feature = "replay")]
        crate::ui::replay::field(
            "依頼",
            &input,
            if self.contour.active {
                &self.contour.words
            } else {
                &self.words
            },
        );
        if !self.input_focused {
            self.input_focused = true;
            input.request_focus();
        }
        if input.changed() && !self.unsent.composing && !self.contour.active {
            self.keep_words();
        }
        send
    }

    pub(super) fn saved_reply(&mut self, d: &mut Doc) {
        let Some((sent, path)) = &self.saved else {
            return;
        };
        if let Some(request) = sent.request(d.editor.project()) {
            self.pending = Some(Pending {
                request: Arc::new(request),
                automatic: false,
                archive: path.clone(),
            });
            self.saved = None;
            self.review(d);
        } else {
            self.message =
                "キャンバスか内容が変わりました。今の絵でもう一度頼んでください。".into();
        }
    }
    pub(super) fn leave_reply(&mut self, discard: bool) {
        self.pending = None;
        if discard {
            self.report = Default::default();
        }
        self.message.clear();
    }
    pub(super) fn use_reply(&mut self, d: &mut Doc) {
        if self.save_paste() {
            self.review(d);
        }
    }
    pub(super) fn form(&mut self, d: &mut Doc, ui: &mut Ui) {
        if self.job.is_none() {
            self.forget_ended();
        }
        ui.set_width(ui.available_width().max(220.));
        if self.contour.active && self.job.is_none() {
            if !self.message.is_empty() {
                ui.label(&self.message);
            }
            if self.contour.show(d, ui) {
                if !self.contour.active {
                    self.open = false;
                }
                return;
            }
            self.picture.contour = true;
            let p = d.editor.project();
            let empty = BTreeSet::new();
            let ready = self.picture.attach;
            ui.strong("送る物　今の絵");
            self.picture
                .show(ui, p, d.revision, None, true, (&empty, &empty));
            let by_key = self.words_input(ui);
            let enabled = ready
                && self.picture.attach
                && !self.contour.words.trim().is_empty()
                && !d.composing
                && !self.unsent.composing;
            if send_button(ui, enabled, by_key)
                && let Some((png, _, _)) = &self.picture.ready
            {
                match ai::Request::contours(p, &self.contour.words, png.clone()) {
                    Ok(request) => {
                        self.contour.key = Some(contours::FrameKey::new(p));
                        self.submit(request, p.selected_stage(), "今の絵".into());
                    }
                    Err(e) => self.message = e.into(),
                }
            }
            return;
        }
        if self.research.open {
            self.research.show(d, ui, &self.folder);
            return;
        }
        if self.job.is_none()
            && self.pending.is_none()
            && !(self.steps.is_some() && !self.follow_up)
            && crate::ui::dark_button(ui, "別分野の例を探す").clicked()
        {
            let selection = d
                .selection()
                .into_iter()
                .filter(|id| !self.omitted.contains(id))
                .map(|id| name(d.editor.project(), id))
                .collect::<Vec<_>>()
                .join("、");
            self.research.enter(&self.folder, &self.words, &selection);
            return;
        }
        if let Some(rx) = &self.pending_image {
            if matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            } else {
                self.pending_image = None;
            }
        }
        if !self.target.is_empty() && (self.job.is_some() || self.latest.is_some()) {
            ui.strong(format!("送った対象　{}", self.target));
        }
        // 作り方の返事には、送った一枚のほかに見せる絵がない。
        if let Some(path) = &self.latest
            && self.steps.is_none()
            && let texture = thumbnail(ui, &mut self.thumbnails, path)
            && (texture.is_some() || self.pending_image.is_some())
        {
            // 絵が届く前から場所を空け、届いた時に下のボタンを動かさない。
            let (w, h) = d.editor.project().size();
            let size = vec2(w as f32, h as f32);
            let size = size * (ui.available_width() / size.x).min(140. / size.y).min(1.);
            let (rect, preview) = ui.allocate_exact_size(size, Sense::hover());
            if let Some(texture) = texture {
                Image::new(texture).paint_at(ui, rect);
            }
            #[cfg(feature = "replay")]
            crate::ui::replay::mark("返事の絵", &preview);
            let _ = preview;
        }
        if self.job.is_some() {
            ui.horizontal_wrapped(|ui| self.progress(ui));
            ui.label(&self.job.as_ref().unwrap().sent);
            if !self.contour.active {
                self.words_input(ui);
            }
            return;
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if self.contour.available() && ui.button("囲みの候補を見る").clicked() {
            self.enclose();
            return;
        }
        if let Some(id) = self.report.variant
            && d.editor.project().variant(id).is_ok()
        {
            let compare = primary(ui, "現在の作品と並べる");
            #[cfg(feature = "replay")]
            crate::ui::replay::mark("現在の作品と並べる", &compare);
            if compare.clicked() {
                d.state.compare.active = Some(id);
                d.state.compare.pictures.side_by_side();
                d.state.compare.play = true;
                d.visit("compare");
                self.open = false;
            }
        }
        for (n, why) in &self.report.rejected {
            ui.label(format!("{}番目の変更　{why}", n + 1));
        }
        for code in &self.report.review {
            ui.group(|ui| {
                ui.label(format!(
                    "{} のコード（確認用）",
                    name(d.editor.project(), code.target)
                ));
                ui.monospace(&code.code);
                if ui.button("コードをコピー").clicked() {
                    ui.ctx().copy_text(code.code.clone());
                }
            });
        }
        if !self.report.conflicts.is_empty() {
            self.conflicts(d, ui);
            if self.pending.is_some() && ui.button("変更を見送る").clicked() {
                self.leave_reply(true);
            }
            return;
        }
        if self.pending.is_some() {
            ui.label("AIの返事を貼り付ける");
            let answer = ui.add(
                TextEdit::multiline(&mut self.answer)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
            ui.ctx()
                .accesskit_node_builder(answer.id, |n| n.set_label("AIからの返事"));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !self.answer.trim().is_empty(),
                        Button::new("返事から案を作る"),
                    )
                    .clicked()
                {
                    self.use_reply(d);
                }
                if ui.button("依頼文を編集").clicked() {
                    self.leave_reply(false);
                }
            });
            return;
        }
        if self.steps.is_some() && !self.follow_up {
            self.show_steps(d, ui);
        }
        if self.saved.is_some() && ui.button("保存した返事を案にする").clicked() {
            self.saved_reply(d);
            return;
        }
        if !self.history.is_empty() {
            ui.collapsing("保存した返事", |ui| {
                let mut selected = None;
                let height = 68.;
                ScrollArea::vertical()
                    .id_salt("answers")
                    .max_height(height * 3.)
                    .show_rows(ui, height, self.history.len(), |ui, range| {
                        for n in range {
                            let i = self.history.len() - 1 - n;
                            let path = &self.history[i];
                            ui.horizontal(|ui| {
                                ui.set_height(height);
                                if let Some(texture) = thumbnail(ui, &mut self.thumbnails, path)
                                    && ui
                                        .add(Button::image(
                                            Image::new(texture).max_width(96.).max_height(58.),
                                        ))
                                        .clicked()
                                {
                                    selected = Some(path.clone());
                                }
                                if ui
                                    .add(
                                        Button::new(format!("{}回目\n{}", i + 1, stamp(path)))
                                            .wrap(),
                                    )
                                    .clicked()
                                {
                                    selected = Some(path.clone());
                                }
                            });
                        }
                    });
                if let Some(path) = selected {
                    self.restore(&path);
                }
                ui.collapsing("返事の全文", |ui| {
                    ui.label(&self.answer);
                });
            });
        }
        let made = self
            .report
            .variant
            .is_some_and(|id| d.editor.project().variant(id).is_ok());
        if (made || self.steps.is_some()) && !self.follow_up {
            let next = ui.button("次の案を頼む");
            #[cfg(feature = "replay")]
            crate::ui::replay::mark("次の案を頼む", &next);
            if !next.clicked() {
                return;
            }
            self.next_request();
        }
        if !self.history.is_empty() || !self.message.is_empty() {
            ui.separator();
        }
        let p = d.editor.project();
        let selection: BTreeSet<_> = d.selection().into_iter().collect();
        let names = selection
            .iter()
            .map(|&id| name(p, id))
            .collect::<Vec<_>>()
            .join("と");
        let target = if self.whole {
            "キャンバス全体"
        } else if names.is_empty() {
            "選んだ物"
        } else {
            &names
        };
        let options_name = if self.options {
            "送る物を閉じる"
        } else {
            super::OPTIONS
        };
        ui.horizontal(|ui| {
            let more = ui.button("送る物").accessible_name(options_name);
            let mut toggle = more.on_hover_text(options_name).clicked();
            let included = self
                .draft
                .as_ref()
                .filter(|c| {
                    c.revision == d.revision
                        && c.stage == p.selected_stage()
                        && if self.whole {
                            c.scope.is_empty()
                        } else {
                            !selection.is_empty()
                                && selection.is_subset(&c.scope)
                                && c.scope
                                    .difference(&selection)
                                    .all(|id| id.0 == Kind::Binding)
                        }
                })
                .map_or(&selection, |c| &c.draft.included);
            let items: Vec<_> = included
                .iter()
                .filter(|id| !self.omitted.contains(*id))
                .map(|&id| name(p, id))
                .collect();
            let mut summary = items.join("、");
            let use_target =
                (self.whole && self.omitted.is_empty()) || (!self.whole && selection.is_empty());
            if use_target {
                summary = target.to_owned();
            }
            let font = TextStyle::Body.resolve(ui.style());
            let compact = items.len() > 1
                && !use_target
                && ui
                    .painter()
                    .layout_no_wrap(summary.clone(), font, ui.visuals().text_color())
                    .size()
                    .x
                    > ui.available_width();
            if compact {
                let count = format!("ほか{}つ", items.len() - 1);
                let font = TextStyle::Button.resolve(ui.style());
                let width = ui.available_width()
                    - (ui
                        .painter()
                        .layout_no_wrap(count.clone(), font, ui.visuals().text_color())
                        .size()
                        .x
                        + 2. * ui.spacing().button_padding.x
                        + ui.spacing().item_spacing.x
                        + 4.);
                let caption = items[0].as_str();
                toggle |= ui
                    .add_sized(
                        [width.max(1.), 22.],
                        Label::new(caption)
                            .truncate()
                            .halign(Align::Min)
                            .sense(Sense::click()),
                    )
                    .on_hover_text(caption)
                    .clicked();
                toggle |= ui.button(count).on_hover_text(options_name).clicked();
            } else {
                toggle |= ui
                    .add(
                        Label::new(summary.as_str())
                            .truncate()
                            .sense(Sense::click()),
                    )
                    .on_hover_text(summary.as_str())
                    .clicked();
            }
            if toggle {
                self.options = !self.options;
            }
        });
        // 資料や確認済みの添付画像と、作品の表示用テクスチャを混ぜない。
        if d.screen_id() == "canvas"
            && (self.mode != 2 || self.whole)
            && self.picture.ready.is_none()
            && let Some(texture) = d.texture
        {
            let (w, h) = p.size();
            let scale = (ui.available_width() / w as f32).min(92. / h as f32);
            let thumb = ui
                .add(Image::new((texture, vec2(w as f32, h as f32) * scale)).sense(Sense::click()))
                .accessible_name("送る内容を確認");
            if thumb.on_hover_text("送る内容を確認").clicked() {
                self.options = true;
            }
        }
        let by_key = self.words_input(ui);
        let steps = self.picture.steps;
        let missing =
            selection.is_empty() || (d.screen_id() == "scene" && d.state.selection.is_empty());
        let unavailable = !self.whole
            && !missing
            && d.editor.selection.is_some()
            && !selection.iter().any(|&id| {
                !self.omitted.contains(&id)
                    && !self.hidden.contains(&id.at("pixels"))
                    && ai::can_paint(p, id, d.state.motion.range)
            });
        if unavailable {
            ui.label(ai::NEED_RASTER);
        }
        let enabled = !unavailable
            && self.picture.loading.is_none()
            && !(self.picture.selected && self.picture.error.is_some())
            && (self.whole || !missing)
            && (!self.words.trim().is_empty() || steps)
            && !d.composing
            && self
                .draft
                .as_ref()
                .is_none_or(|c| !c.draft.included.is_subset(&self.omitted));
        let send = send_button(ui, enabled, by_key);
        let mut notes = p
            .items(Kind::Note)
            .filter_map(|note| {
                let Value::Text(memo) = note.values.get("memo")? else {
                    return None;
                };
                (!memo.trim().is_empty()).then_some((note.id, memo))
            })
            .peekable();
        if notes.peek().is_some() {
            ui.group(|ui| {
                ui.strong("資料");
                ScrollArea::vertical()
                    .id_salt("reference_words")
                    .max_height(ui.available_height().clamp(100., 180.))
                    .show(ui, |ui| {
                        for (id, memo) in notes {
                            let mut selected =
                                self.notes.iter().any(|(i, s)| *i == id && s == memo);
                            if ui
                                .push_id(id, |ui| ui.checkbox(&mut selected, memo.as_str()))
                                .inner
                                .changed()
                            {
                                self.notes.retain(|(i, _)| *i != id);
                                if selected {
                                    self.notes.push((id, memo.clone()));
                                }
                            }
                        }
                    });
            });
        }
        if !self.notes.is_empty() {
            ui.strong("送る言葉");
            self.notes.retain(|(_, memo)| {
                ui.horizontal_top(|ui| {
                    let (rect, remove) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                    remove
                        .widget_info(|| WidgetInfo::labeled(Role::Button, true, "この言葉を外す"));
                    let v = ui.style().interact(&remove);
                    ui.painter().rect_filled(rect, 4., v.bg_fill);
                    for dy in [-5., 5.] {
                        ui.painter().line_segment(
                            [rect.center() - vec2(5., dy), rect.center() + vec2(5., dy)],
                            v.fg_stroke,
                        );
                    }
                    ui.add(Label::new(memo.as_str()).wrap());
                    !remove
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("この言葉を外す")
                        .clicked()
                })
                .inner
            });
        }
        if self.options {
            if ui.button("外部AIの接続設定").clicked() {
                d.outside.open = true;
            }
            ui.horizontal_wrapped(|ui| {
                for (v, name) in super::SCOPES {
                    ui.radio_value(&mut self.whole, v, name);
                }
            });
            if !self.picture.steps {
                ui.horizontal_wrapped(|ui| {
                    for (v, name) in super::ADOPTION {
                        ui.radio_value(&mut self.automatic, v, name);
                    }
                });
            }
        } else if self.automatic && !self.picture.steps {
            ui.strong("採用先　現在の作品（自動）");
        }
        if !self.whole && missing {
            self.picture = Default::default();
            ui.label("変えたい物を選ぶ");
            return;
        }
        let mut scope = if self.whole {
            BTreeSet::new()
        } else {
            selection
        };
        if !self.whole && scope.iter().any(|id| id.0 == Kind::Object) {
            let bindings: Vec<_> = p
                .items(Kind::Binding)
                .filter(|i| {
                    i.link("object")
                        .is_some_and(|object| scope.contains(&object))
                })
                .map(|i| i.id)
                .collect();
            if !bindings.is_empty() {
                if self.options {
                    ui.checkbox(&mut self.include_material, "選んだ物の材質も送る");
                }
                if self.include_material {
                    scope.extend(bindings);
                }
            }
        }
        let stage = p.selected_stage();
        if self.draft.as_ref().is_none_or(|c| {
            c.revision != d.revision
                || c.stage != stage
                || c.scope != scope
                || c.automatic != (self.automatic && !steps)
        }) {
            let fixed = p.fixed();
            let grant = Grant {
                origin: Origin::Ai,
                scope: None,
                fixed: fixed.clone(),
                direct: self.automatic && !steps,
            };
            let Ok(draft) = ai::Draft::new(p, stage, &scope, grant, String::new()) else {
                self.picture = Default::default();
                ui.label("このキャンバスで変えたい物を選び直す");
                return;
            };
            self.draft = Some(CachedDraft {
                revision: d.revision,
                stage,
                scope: scope.clone(),
                automatic: self.automatic && !steps,
                fixed,
                draft,
            });
        }
        let cached = self.draft.as_ref().unwrap();
        let fixed = &cached.fixed;
        let draft = &cached.draft;
        if !fixed.is_empty() {
            ui.label(format!(
                "固定中　{}",
                fixed
                    .iter()
                    .map(|&id| name(p, id))
                    .collect::<Vec<_>>()
                    .join("、")
            ));
        }
        if self.options {
            for &id in &draft.included {
                ui.push_id(id, |ui| {
                    let mut include = !self.omitted.contains(&id);
                    if ui.checkbox(&mut include, name(p, id)).changed() {
                        if include {
                            self.omitted.remove(&id);
                        } else {
                            self.omitted.insert(id);
                        }
                    }
                    if include {
                        ui.collapsing("送る内容を選ぶ", |ui| {
                            for f in fields::fields_for(id.0) {
                                let a = id.at(f.name);
                                if f.name == "source" {
                                    continue;
                                }
                                let Ok(v) = p.read_value(&a) else { continue };
                                let mut on = !self.hidden.contains(&a);
                                if ui
                                    .checkbox(
                                        &mut on,
                                        format!(
                                            "{}　{}",
                                            f.label,
                                            describe(
                                                serde_json::to_value(p.light_color(&a, v))
                                                    .ok()
                                                    .as_ref(),
                                                &a
                                            )
                                        ),
                                    )
                                    .changed()
                                {
                                    if on {
                                        self.hidden.remove(&a);
                                    } else {
                                        self.hidden.insert(a);
                                    }
                                }
                            }
                        });
                    }
                });
            }
        }
        if (!self.omitted.is_empty() || !self.hidden.is_empty())
            && ui.button("外した項目をすべて戻す").clicked()
        {
            self.omitted.clear();
            self.hidden.clear();
        }
        let selected = self.mode == 2 && !self.whole && d.screen_id() != "references";
        if self.picture.selected != selected {
            self.picture = Preview {
                selected,
                removed: self.picture.removed,
                ..Default::default()
            };
        }
        self.picture.options = self.options;
        let had_picture = self.picture.attach;
        self.picture.show(
            ui,
            p,
            d.revision,
            (d.screen_id() == "references").then_some(&d.state.references),
            self.omitted.is_empty() && self.hidden.is_empty(),
            (&scope, &draft.included),
        );
        // 資料は一枚の絵なので、背景や光も試せるよう、初めはキャンバス全体を渡す。
        if self.picture.steps && !steps && !self.whole {
            (self.whole, self.widened) = (true, true);
        } else if steps && !self.picture.steps && std::mem::take(&mut self.widened) {
            self.whole = false;
        }
        // 確認した一枚が切り替わったコマで、別の依頼として送らない。
        if send
            && (steps != self.picture.steps
                || had_picture != self.picture.attach
                || self.picture.loading.is_some()
                || (selected && self.picture.error.is_some()))
        {
            return;
        }
        let mode = self.mode;
        if self.options {
            ui.horizontal_wrapped(|ui| {
                ui.label("会話");
                ui.radio_value(&mut self.mode, 0, super::THREADS[0]);
                ui.radio_value(&mut self.mode, 1, super::THREADS[1]);
                if self.thread.is_some() {
                    ui.radio_value(&mut self.mode, 2, super::THREADS[2]);
                }
            });
        }
        if self.mode == 2 {
            ui.weak("送る内容　前の会話を含む");
        }
        if self.mode != mode {
            ui.ctx().request_repaint();
            return;
        }
        if (self.words.trim().is_empty() && !self.picture.steps)
            || draft.included.is_subset(&self.omitted)
        {
            if self.options {
                ui.add_enabled(false, Button::new("依頼文をコピー"));
            }
            return;
        }
        let request = || {
            let mut draft = self.draft.take().unwrap().draft;
            if !self.whole {
                draft.restrict(d.editor.selection.as_ref(), d.state.motion.range);
            }
            draft.words = self.picture.request_words(&self.words);
            draft.included.retain(|id| !self.omitted.contains(id));
            draft.excluded_fields = self
                .hidden
                .iter()
                .filter(|a| draft.included.contains(&a.0))
                .cloned()
                .collect();

            if self.picture.attach
                && let Some((png, _, _)) = &self.picture.ready
            {
                if self.picture.reference.is_some() {
                    return draft
                        .prepare_with_notes(&self.notes)
                        .map(|r| r.with_reference_frame(png.clone()));
                }
                draft.pictures.push(ai::Picture {
                    png: png.clone(),
                    depicts: draft.included.clone(),
                });
            }
            draft.prepare_with_notes(&self.notes)
        };
        let mut prepared = None;
        let mut prepare = Some(request);
        if self.options || !self.notes.is_empty() || self.picture.steps {
            ui.collapsing("送る文を読む", |ui| {
                let result = prepare.take().unwrap()();
                if let Ok(r) = &result {
                    ui.label(r.prompt());
                }
                prepared = Some(result);
            });
        }

        let copy = !self.picture.steps
            && (self.options || self.manual_fallback)
            && ui.button("依頼文をコピー").clicked();
        if !send && !copy && prepared.is_none() {
            return;
        }
        let request = match prepared.unwrap_or_else(|| prepare.take().unwrap()()) {
            Ok(r) => r,
            Err(e) => {
                if send || copy {
                    self.message = e.into();
                }
                ui.label(e);
                return;
            }
        };
        let target = target.to_owned();
        if send {
            self.submit(request, p.selected_stage(), target);
        } else if copy {
            let request = request.without_images();
            let prompt = request.prompt().to_owned();
            if !self.begin(request, p.selected_stage()) {
                return;
            }
            self.target = target;
            ui.ctx().copy_text(prompt);
            self.pending.as_mut().unwrap().automatic = false;
            self.message = "依頼文をコピーしました。".into();
        }
    }
    fn submit(&mut self, request: ai::Request, stage: Object, target: String) {
        if let Some(provider) = self.provider() {
            if self.begin(request, stage) {
                self.target = target;
                self.send(provider);
            }
        } else {
            self.manual_fallback = !self.picture.steps && !self.contour.active;
            self.message = if self.picture.steps || self.contour.active {
                ai::Failure::Missing.message().into()
            } else {
                trouble(&ai::Failure::Missing)
            };
        }
    }
    fn conflicts(&mut self, d: &mut Doc, ui: &mut Ui) {
        if self.reviewed != d.revision {
            self.review(d);
            return;
        }
        for c in &self.report.conflicts {
            let a = &c.address;
            let p = d.editor.project();
            let value = |v: &Value| proposed_text(a, &p.light_color(a, v.clone()));
            ui.group(|ui| {
                ui.strong(name(d.editor.project(), a.0));
                if let Some(t) = c.time {
                    ui.label(format!("{:.2} 秒", t.seconds()));
                }
                let choice = self.choices.get(&c.index);
                let mine = matches!(choice, Some(ai::Choice::Mine));
                let theirs = matches!(choice, Some(ai::Choice::Theirs));
                if ui
                    .choice(
                        mine,
                        format!(
                            "手直し　{}",
                            c.current.as_ref().map_or("なし".into(), value)
                        ),
                    )
                    .clicked()
                {
                    self.choices.insert(c.index, ai::Choice::Mine);
                }
                if ui
                    .choice(theirs, format!("案　{}", value(&c.proposed)))
                    .clicked()
                {
                    self.choices.insert(c.index, ai::Choice::Theirs);
                }
            });
        }
        if ui
            .add_enabled(
                self.report
                    .conflicts
                    .iter()
                    .all(|c| self.choices.contains_key(&c.index)),
                Button::new("選んだ内容で進む"),
            )
            .clicked()
        {
            self.review(d);
        }
    }
}
