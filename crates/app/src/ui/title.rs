use super::*;
use std::sync::mpsc;
#[derive(Default)]
pub(super) struct Title {
    pub header: Option<Response>,
    pub editing: Option<PathBuf>,
    pub value: String,
    focus: bool,
    pub commit: bool,
    pub closing: bool,
    retries: std::collections::BTreeMap<PathBuf, String>,
    pending: Option<mpsc::Receiver<Result<(PathBuf, String), String>>>,
}
impl Title {
    pub fn begin(&mut self, path: PathBuf, name: String) {
        self.value = self.retries.get(&path).cloned().unwrap_or(name);
        self.editing = Some(path);
        self.focus = true;
    }
    pub fn field(
        &mut self,
        ui: &mut Ui,
        path: &PathBuf,
        name: &str,
        width: f32,
        card: bool,
    ) -> bool {
        if self.editing.as_ref() == Some(path) {
            let r = ui.add_sized(
                [width, 26.],
                TextEdit::singleline(&mut self.value)
                    .id(Id::unique("project-title"))
                    .align(Align2::LEFT_CENTER)
                    .text_color(DARK),
            );
            #[cfg(feature = "replay")]
            crate::ui::replay::field("作品名", &r, &self.value);
            ui.ctx()
                .accesskit_node_builder(r.id, |n| n.set_label("作品名"));
            if self.focus {
                creation::select(&r, self.value.chars().count());
                self.focus = false;
            } else if r.lost_focus()
                || ui.input(|i| i.key_pressed(Key::Enter))
                || r.clicked_elsewhere()
            {
                self.commit = true;
            }
        } else {
            let text = if card {
                RichText::new(name).strong().size(17.)
            } else {
                RichText::new(name).color(WHITE)
            };
            let r = ui
                .allocate_ui_with_layout(
                    vec2(width, 26.),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(text)
                                .halign(Align::Min)
                                .truncate()
                                .sense(Sense::click()),
                        )
                    },
                )
                .inner
                .on_hover_text(if card {
                    format!("{}\n{}", name, path.display())
                } else {
                    name.to_string()
                });
            #[cfg(feature = "replay")]
            if !card {
                replay::mark("project-title", &r);
            }
            if !card {
                self.header = Some(r.clone());
            }
            if card && r.clicked() && !path.join("project.json").is_file() {
                return true;
            }
            if (card && r.clicked()) || r.double_clicked() || r.triple_clicked() {
                self.begin(path.clone(), name.into());
            }
        }
        false
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
}
impl Studio {
    pub(super) fn save_recents(&mut self) {
        if self.list_error {
            return;
        }
        if let Err(e) = gallery::save(&self.config, &self.recent) {
            self.error = format!("最近開いた作品の一覧を更新できません。{}", reason(&e))
        }
    }
    pub(super) fn poll_title(&mut self, ctx: &Context) {
        if self.title.commit && !self.title.busy() {
            self.title.commit = false;
            if let Some(path) = self.title.editing.take() {
                let name = self.title.value.clone();
                self.title.retries.remove(&path);
                if !name.trim().is_empty()
                    && self.recent.iter().any(|r| r.path == path && r.name != name)
                {
                    let writer = self
                        .doc
                        .as_ref()
                        .filter(|d| d.path == path)
                        .map(|d| d.writer.clone());
                    let old = self
                        .recent
                        .iter()
                        .find(|r| r.path == path)
                        .unwrap()
                        .name
                        .clone();
                    let (tx, rx) = mpsc::channel();
                    self.error.clear();
                    self.title.retries.insert(path.clone(), name.clone());
                    self.gallery.failure = Some((path.clone(), String::new()));
                    self.title.pending = Some(rx);
                    std::thread::spawn(move || {
                        let result = (|| {
                            let writer = match writer {
                                Some(w) => w,
                                None => storage::Writer::open(path.clone())?.0,
                            };
                            writer.rename(&name)
                        })()
                        .map(|_| (path, name))
                        .map_err(|e| {
                            if e.kind() == std::io::ErrorKind::WouldBlock {
                                format!(
                                    "「{old}」を別のウィンドウで閉じてから名前を変えてください。"
                                )
                            } else {
                                format!("作品名を変更できません。{}", reason(&e))
                            }
                        });
                        let _ = tx.send(result);
                    });
                }
            }
        }
        if let Some(rx) = &self.title.pending {
            match rx.try_recv() {
                Ok(Ok((path, name))) => {
                    self.title.retries.remove(&path);
                    if let Some(d) = &mut self.doc
                        && d.path == path
                    {
                        d.editor.rename_project(name.clone());
                        d.checkpoint.name.clone_from(&name);
                    }
                    if let Some(r) = self.recent.iter_mut().find(|r| r.path == path) {
                        let last = r.last;
                        works::update(std::slice::from_mut(&mut r.entry), &path, name, last);
                    }
                    self.save_recents();
                    self.title.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(10));
                }
                other => {
                    self.title.closing = false;
                    self.error = other
                        .unwrap_or_else(|_| Err("作品名の変更に失敗しました。".into()))
                        .unwrap_err();
                    if let Some(d) = &mut self.doc {
                        d.error = self.error.clone();
                    } else if let Some((_, msg)) = &mut self.gallery.failure {
                        msg.clone_from(&self.error);
                    }
                    self.title.pending = None;
                }
            }
        }
    }
}
