use super::*;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Instant,
};
use theo_assist::{self as ai, Provider};
mod contours;
mod form;
mod steps;
#[cfg(test)]
mod tests;

enum Event {
    Progress(ai::Progress),
    Done(Result<ai::Answer, ai::Failure>),
}
const SCOPES: [(bool, &str); 2] = [(false, "選んだ物"), (true, "キャンバス全体")];
const ADOPTION: [(bool, &str); 2] = [
    (false, "確かめてから採用"),
    (true, "自動で現在の作品に採用"),
];
const THREADS: [&str; 3] = ["一回限り", "新しく始める", "前の続き"];
const OPTIONS: &str = "送る物を選ぶ";
pub(super) fn choices_for(d: &Doc, out: &mut commands::Choices) {
    let ask = &d.state.compare.ask;
    if ask.job.is_some() || ask.contour.active {
        return;
    }
    if ask.pending.is_some() {
        if !ask.report.conflicts.is_empty() {
            out.selected("変更を見送る", "AI 返事", |d| {
                d.state.compare.ask.leave_reply(true)
            });
        } else {
            out.edit("AIからの返事", "貼り付ける", |d, ui, focus| {
                let r =
                    ui.add(TextEdit::multiline(&mut d.state.compare.ask.answer).desired_rows(4));
                if focus {
                    r.request_focus();
                }
            });
            if !ask.answer.trim().is_empty() {
                out.selected("返事を案にする", "AI", |d| {
                    run_reply(d, Ask::use_reply)
                });
            }
            out.selected("依頼に戻る", "AI 返事", |d| {
                d.state.compare.ask.leave_reply(false)
            });
        }
        return;
    }
    if !ask.follow_up
        && ask.report.conflicts.is_empty()
        && ask
            .report
            .variant
            .is_some_and(|id| d.editor.project().variant(id).is_ok())
    {
        out.selected("次の案を頼む", "AI 返事", |d| {
            d.state.compare.ask.next_request()
        });
    }
    if ask.saved.is_some() && ask.report.conflicts.is_empty() {
        out.selected("保存した返事を案にする", "AI", |d| {
            run_reply(d, Ask::saved_reply)
        });
    }
    out.run(OPTIONS, "AI 送る内容を確認", |d| {
        let a = &mut d.state.compare.ask;
        a.open = true;
        a.options = true;
    });
    for (whole, name) in SCOPES {
        out.run(&format!("AIに頼む　{name}"), "依頼範囲", move |d| {
            let a = &mut d.state.compare.ask;
            a.open = true;
            a.options = true;
            a.whole = whole;
        });
    }
    for (auto, name) in ADOPTION {
        out.run(&format!("AIの案　{name}"), "採用先", move |d| {
            let a = &mut d.state.compare.ask;
            a.open = true;
            a.options = true;
            a.automatic = auto;
        });
    }
    for (i, name) in THREADS.into_iter().enumerate() {
        if i == 2 && ask.thread.is_none() {
            continue;
        }
        out.run(&format!("AIに頼む　{name}"), "会話", move |d| {
            let a = &mut d.state.compare.ask;
            a.open = true;
            a.options = true;
            a.mode = i as u8;
        });
    }
}
fn run_reply(d: &mut Doc, run: fn(&mut Ask, &mut Doc)) {
    let mut ask = std::mem::take(&mut d.state.compare.ask);
    ask.open = true;
    run(&mut ask, d);
    d.state.compare.ask = ask;
}
struct Job {
    progress: Option<(&'static str, Duration)>,
    sent: String,
    events: Receiver<Event>,
    cancel: Arc<AtomicBool>,
    /// 書き終わった変更の数。
    arrived: usize,
}

#[derive(Serialize, Deserialize)]
struct Sent {
    #[serde(default)]
    contour: Option<contours::FrameKey>,
    #[serde(default)]
    steps: bool,
    #[serde(default)]
    limits: Option<ai::Limits>,
    #[serde(default)]
    notes: Vec<(Object, String)>,
    stage: Object,
    words: String,
    ids: BTreeSet<Object>,
    hidden: BTreeSet<Addr>,
    prompt: String,
}
impl Sent {
    fn request(&self, p: &Project) -> Option<ai::Request> {
        let r = self.rebuild(p)?;
        (r.prompt() == self.prompt).then_some(r)
    }
    fn rebuild(&self, p: &Project) -> Option<ai::Request> {
        if self.ids.is_empty() || p.selected_stage() != self.stage {
            return None;
        }
        let mut draft = ai::Draft::new(
            p,
            self.stage,
            &self.ids,
            Grant {
                origin: Origin::Ai,
                scope: None,
                fixed: p.fixed(),
                direct: false,
            },
            self.words.clone(),
        )
        .ok()?;
        draft.limits = self.limits.clone();
        draft.excluded_fields = self.hidden.clone();
        draft.prepare_with_notes(&self.notes).ok()
    }
}
struct Pending {
    request: Arc<ai::Request>,
    automatic: bool,
    archive: PathBuf,
}
const MAX_WORDS: usize = 1024 * 1024;

#[derive(Default)]
struct Unsent {
    path: PathBuf,
    pending: Option<(Instant, String)>,
    writing: Option<std::thread::JoinHandle<()>>,
    composing: bool,
}

impl Unsent {
    fn load(&mut self, folder: &Path) -> Option<String> {
        use std::io::Read;
        self.path = folder.join("draft.txt");
        let file = fs::File::open(&self.path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_WORDS as u64 {
            return None;
        }
        let mut words = String::new();
        file.take(MAX_WORDS as u64 + 1)
            .read_to_string(&mut words)
            .ok()?;
        (words.len() <= MAX_WORDS).then_some(words)
    }

    fn changed(&mut self, words: &str) {
        self.pending = Some((
            Instant::now() + Duration::from_millis(500),
            words.to_owned(),
        ));
    }

    fn flush(&mut self) {
        if let Some(worker) = self.writing.take() {
            let _ = worker.join();
        }
        let Some((_, words)) = self.pending.take() else {
            return;
        };
        if words.is_empty() {
            let _ = fs::remove_file(&self.path);
        } else if words.len() <= MAX_WORDS
            && let Some(dir) = self.path.parent()
        {
            let _ = fs::create_dir_all(dir);
            let old = match fs::metadata(&self.path) {
                Ok(m) if m.is_file() && m.len() <= MAX_WORDS as u64 => fs::read(&self.path).ok(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                _ => return,
            };
            let _ = theocore::history::replace_file(&self.path, old.as_deref(), words.as_bytes());
        }
    }

    fn tick(&mut self, ctx: &Context) {
        let Some((due, _)) = &self.pending else {
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
        } else if self.writing.as_ref().is_some_and(|w| !w.is_finished()) {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else {
            let mut save = Self::default();
            save.path = self.path.clone();
            save.pending = self.pending.take();
            self.writing = std::thread::Builder::new().spawn(move || save.flush()).ok();
        }
    }
}

impl Drop for Unsent {
    fn drop(&mut self) {
        self.flush();
    }
}

fn join_words(sent: &str, next: &str) -> String {
    let gap = if sent.is_empty() || next.is_empty() {
        ""
    } else {
        "\n"
    };
    format!("{sent}{gap}{next}")
}

#[derive(Default)]
pub(in crate::ui) struct Ask {
    contour: contours::Selection,
    steps: Option<steps::Steps>,
    asking_steps: bool,
    pub(in crate::ui) research: references::research::Search,
    unsent: Unsent,
    notes: Vec<(Object, String)>,
    pub(in crate::ui) open: bool,
    input_focused: bool,
    pub(in crate::ui) words: String,
    pub(in crate::ui) camera: Option<(Vec2, f32, Vec2)>,
    target: String,
    latest: Option<PathBuf>,
    thumbnails: BTreeMap<PathBuf, TextureHandle>,
    pending_image: Option<Receiver<()>>,
    options: bool,
    manual_fallback: bool,
    follow_up: bool,
    pub(in crate::ui) whole: bool,
    /// 作り方を聞くために、送る範囲を選んだ物から広げた。
    widened: bool,
    include_material: bool,
    automatic: bool,
    omitted: BTreeSet<Object>,
    hidden: BTreeSet<Addr>,
    mode: u8,
    thread: Option<String>,
    /// 続きを頼めるかを、最後に確かめた時。
    checked: Option<std::time::Instant>,
    #[cfg(test)]
    gone: Option<String>,
    #[cfg(not(test))]
    connection: Option<ai::Connection>,
    job: Option<Job>,
    pending: Option<Pending>,
    paste_draft: Option<(u128, String)>,
    pub(in crate::ui) answer: String,
    message: String,
    report: ai::Report,
    choices: BTreeMap<usize, ai::Choice>,
    reviewed: u64,
    folder: PathBuf,
    history: Vec<PathBuf>,
    saved: Option<(Sent, PathBuf)>,
    picture: form::Preview,
    draft: Option<form::CachedDraft>,
    #[cfg(test)]
    pub(in crate::ui) fake: Option<Box<dyn Provider + Send>>,
}
#[test]
fn limit_tells_when_to_return() {
    assert!(trouble(&ai::Failure::Quota(Some(1_900_000_000))).contains("2030年"));
    assert_eq!(
        trouble(&ai::Failure::Quota(None)),
        ai::Failure::Quota(None).message()
    );
}
#[test]
fn copy_has_its_own_answers() {
    let config = crate::ui::tests::root();
    let root = config.join("春");
    let p = Project::new("春".into(), 8, 8).unwrap();
    theo_core::storage::Writer::new(root.clone())
        .submit(&p, theo_core::storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let (copy, _) = theo_core::storage::duplicate(&root, "春").unwrap();
    let other = theo_core::storage::open(&copy).unwrap();
    let folder = archive_dir(&config, &p);
    let open = |folder: PathBuf| {
        let mut a = Ask {
            folder,
            ..Default::default()
        };
        a.load_words();
        a
    };
    let mut a = open(folder.clone());
    a.words = "春の光を".into();
    a.unsent.changed(&a.words);
    drop(a);
    assert!(open(archive_dir(&config, &other)).words.is_empty());
    let mut reopened = open(folder.clone());
    assert_eq!(reopened.words, "春の光を");
    let sent = reopened.take_sent();
    reopened.words = "波も".into();
    reopened.put_back(sent);
    assert_eq!(reopened.words, "春の光を\n波も");
    // 返事を待つ間に落ちても、送った文が残る。届けば消える。
    reopened.take_sent();
    drop(reopened);
    let mut waiting = open(folder.clone());
    assert_eq!(waiting.words, "春の光を\n波も");
    waiting.take_sent();
    waiting.answered();
    drop(waiting);
    assert!(open(folder).words.is_empty());
}
/// 失敗した訳。上限は、分かる時だけ戻る時刻を添える。
fn trouble(e: &ai::Failure) -> String {
    if matches!(e, ai::Failure::Missing) {
        return "Codex が見つかりません。「依頼文をコピー」を押してください。".into();
    }
    if let ai::Failure::Quota(Some(at)) = e
        && let Some(t) = UNIX_EPOCH.checked_add(Duration::from_secs(*at))
    {
        let when = past::date_label(local_parts(t).0, local_parts(SystemTime::now()).0);
        return format!(
            "{}再開予定　{}",
            e.message(),
            when.strip_prefix("今日 ").unwrap_or(&when)
        );
    }
    e.message().into()
}
fn archive_dir(config: &Path, p: &Project) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    p.project_id.hash(&mut h);
    config.join("answers").join(format!("{:016x}", h.finish()))
}
pub(in crate::ui) fn ask_frame(painter: &Painter, rect: Rect) {
    let frame = rect.shrink(2.);
    if frame.is_positive() {
        for (width, color) in [(3., Color32::BLACK), (1., Color32::WHITE)] {
            painter.rect_stroke(frame, 0, Stroke::new(width, color), StrokeKind::Middle);
        }
    }
}

impl Doc {
    pub(in crate::ui) fn ask_ai(&mut self) {
        let picking = self.screen_id() == "references";
        let ask = &mut self.state.compare.ask;
        // 資料を見ながら開く時は、前の案ではなく、その資料について頼みに来ている。
        if picking && !ask.open && ask.job.is_none() && ask.steps.is_none() {
            ask.next_request();
        }
        ask.open = true;
    }
}

pub(in crate::ui) fn consult(d: &mut Doc, ui: &mut Ui, config: &Path) {
    let mut a = std::mem::take(&mut d.state.compare.ask);
    if a.folder.as_os_str().is_empty() {
        a.folder = archive_dir(config, d.editor.project());
        a.load_words();
        a.history = fs::read_dir(&a.folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "reply"))
            .collect();
        a.history.sort();
        if a.paste_draft.is_some() {
            a.resume_paste(d.editor.project());
        } else if let Some(path) = a.history.iter().rev().find(|p| ai::has_reply(p)).cloned() {
            a.restore(&path);
        }
    }
    a.poll(d, ui.ctx());
    a.research.poll(ui.ctx());
    if !a.open && a.research.busy() {
        Panel::bottom("research_progress").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                a.research.progress(ui);
                if ui.button("依頼を見る").clicked() {
                    a.open = true;
                    a.research.open = true;
                }
            });
        });
    }
    if !a.open && a.job.is_some() {
        Panel::bottom("answer_progress").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                a.progress(ui);
                if ui.button("依頼を見る").clicked() {
                    a.open = true;
                }
            });
        });
    }
    if a.open {
        let mut open = true;
        let mut area = ui.available_rect_before_wrap();
        if matches!(d.screen_id(), "references" | "compare" | "past") {
            // 右に編集欄のない画面では、資料や比較の操作を覆わない。
            area = Panel::right("ask_space")
                .exact_size((area.width() * 0.29).clamp(268., 360.))
                .resizable(false)
                .frame(Frame::NONE)
                .show(ui, |ui| ui.max_rect())
                .inner;
        } else {
            let width = (area.right() - d.rect.right())
                .clamp(240., 360.)
                .min(area.width());
            area.set_left(area.right() - width);
        }

        Window::new("別の案を頼む")
            .open(&mut open)
            .fixed_rect(area)
            .constrain_to(area)
            .title_bar(false)
            .frame(Frame::new().fill(PANEL))
            .show(ui.ctx(), |ui| {
                ui.set_min_height(area.height());
                let title = if a.contour.active {
                    "AIに囲んでもらう"
                } else if a.research.open {
                    "別分野の例を探す"
                } else {
                    "別の案を頼む"
                };
                crate::ui::widgets::overlay_content(ui, title, false, |ui| a.form(d, ui))
            });
        a.open &= open;
        if !a.open {
            a.picture.close();
            a.notes.clear();
        }
    }
    if !a.open {
        if a.job.is_none() && a.contour.active && !a.contour.arrived {
            a.contour.active = false;
            a.picture = Default::default();
        }
        a.research.release_images();
        a.camera = None;
        a.input_focused = false;
    }
    if a.open {
        a.unsent.tick(ui.ctx());
    } else {
        a.unsent.flush();
    }
    d.state.compare.ask = a;
}
impl Ask {
    fn next_request(&mut self) {
        self.open = true;
        self.input_focused = false;
        self.follow_up = true;
        if std::mem::take(&mut self.widened) {
            self.whole = false;
        }
    }
    #[cfg(all(feature = "replay", not(test)))]
    pub(in crate::ui) fn replay_state(&self) -> (bool, &str) {
        (self.job.is_some(), &self.message)
    }
    #[cfg(test)]
    pub(in crate::ui) fn stopped_with(&self, message: &str) -> bool {
        self.job.is_none() && self.pending.is_none() && self.message == message
    }
    #[cfg(all(feature = "replay", not(test)))]
    pub(in crate::ui) fn steps_ready(&self) -> bool {
        self.job.is_none() && self.steps.is_some()
    }
    #[cfg(any(test, feature = "replay"))]
    pub(in crate::ui) fn confirmed_picture(&self) -> Option<bool> {
        self.picture.confirmed()
    }

    #[cfg(any(test, feature = "replay"))]
    pub(in crate::ui) fn history_thumbnail_ready(&self) -> bool {
        self.latest
            .as_ref()
            .is_some_and(|path| self.thumbnails.contains_key(path))
    }

    pub(in crate::ui) fn save_drafts(&self, layout: &mut serde_json::Value) {
        if !self.words.is_empty() {
            layout["askWords"] = self.words.clone().into();
        }
        if let Some(p) = &self.pending
            && self.job.is_none()
            && !self.answer.is_empty()
            && let Some(stamp) = p.archive.file_stem().and_then(|s| s.to_str())
        {
            layout["askPaste"] = serde_json::json!((stamp, &self.answer));
        } else if let Some((stamp, text)) = &self.paste_draft {
            layout["askPaste"] = serde_json::json!((stamp.to_string(), text));
        }
    }
    pub(in crate::ui) fn load_drafts(&mut self, layout: &serde_json::Value) {
        self.words = layout["askWords"].as_str().unwrap_or_default().into();
        if let Ok((stamp, text)) =
            serde_json::from_value::<(String, String)>(layout["askPaste"].clone())
            && let Ok(stamp) = stamp.parse()
        {
            self.paste_draft = Some((stamp, text));
        }
    }
    fn resume_paste(&mut self, project: &Project) {
        if let Some((stamp, text)) = self.paste_draft.take() {
            let archive = self.folder.join(format!("{stamp}.reply"));
            let sent = fs::read(archive.with_extension("sent"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Sent>(&bytes).ok());
            if let Some(request) = sent.and_then(|s| s.request(project)) {
                self.pending = Some(Pending {
                    request: Arc::new(request),
                    automatic: false,
                    archive,
                });
                self.answer = text;
            } else {
                self.paste_draft = Some((stamp, text));
            }
        }
    }
    fn restore(&mut self, path: &Path) {
        match ai::reopen(path) {
            Ok(answer) => {
                self.latest = Some(path.to_owned());
                self.target.clear();
                self.thread = answer.thread;
                self.checked = None;
                self.choices.clear();
                self.mode = 0;
                self.answer = answer.text;
                self.message.clear();
                self.saved = fs::read(path.with_extension("sent"))
                    .ok()
                    .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                    .map(|sent| (sent, path.to_owned()));
                self.report = Default::default();
                self.pending = None;
                self.steps = None;
                self.asking_steps = false;
                self.contour.reset_reply();
                if let Some((sent, _)) = &self.saved
                    && let Some(key) = sent.contour
                {
                    self.contour.restore(key, &self.answer, path);
                    if self.contour.available() {
                        self.contour.words.clone_from(&sent.words);
                    }
                    self.saved = None;
                } else if self.saved.as_ref().is_some_and(|(sent, _)| sent.steps) {
                    self.read_steps(None);
                }
            }
            Err(e) => self.message = e.message().into(),
        }
    }
    fn begin(&mut self, r: ai::Request, stage: Object) -> bool {
        #[cfg(feature = "replay")]
        crate::ui::replay::reject_ime_action("依頼の送信");
        let archive = self.folder.join(format!(
            "{}.reply",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let ids: BTreeSet<_> = r.marks().values().copied().collect();
        let sent = Sent {
            contour: if self.contour.active {
                self.contour.key
            } else {
                None
            },
            steps: self.picture.steps,
            limits: r.limits().cloned(),
            notes: self.notes.clone(),
            stage,
            words: if self.contour.active {
                self.contour.words.clone()
            } else {
                self.picture.request_words(&self.words)
            },
            hidden: self
                .hidden
                .iter()
                .filter(|a| ids.contains(&a.0))
                .cloned()
                .collect(),
            ids,
            prompt: r.prompt().into(),
        };
        if fs::create_dir_all(&self.folder)
            .and_then(|_| {
                Self::write_new(&archive.with_extension("sent"), &serde_json::to_vec(&sent)?)
            })
            .is_err()
        {
            self.message = ai::Failure::Storage.message().into();
            return false;
        }
        if !self.contour.active {
            self.contour.reset_reply();
        }
        self.steps = None;
        self.asking_steps = sent.steps;
        self.follow_up = false;
        self.notes.clear();
        self.options = false;
        self.manual_fallback = false;
        self.latest = None;
        self.message.clear();
        self.report = Default::default();
        self.choices.clear();
        self.answer.clear();
        self.saved = None;
        self.picture.close();
        self.pending = Some(Pending {
            request: Arc::new(r),
            automatic: self.automatic && !self.asking_steps && !self.contour.active,
            archive,
        });
        true
    }
    fn load_words(&mut self) {
        if let Some(words) = self.unsent.load(&self.folder) {
            self.words = words;
        }
    }

    /// 控えは返事が届くまで消さない。待つ間に落ちても、送った文から続けられる。
    fn take_sent(&mut self) -> String {
        if self.contour.active {
            return self.contour.words.clone();
        }
        self.unsent.changed(&self.words);
        self.unsent.flush();
        std::mem::take(&mut self.words)
    }

    fn keep_words(&mut self) {
        let waiting = self
            .job
            .as_ref()
            .filter(|j| !j.cancel.load(Ordering::Acquire))
            .map_or("", |j| &j.sent);
        self.unsent.changed(&join_words(waiting, &self.words));
    }

    fn answered(&mut self) {
        self.unsent.changed(&self.words);
        self.unsent.flush();
    }

    /// 返事が来なかった文を欄に戻す。待つ間に書いた次の文も残す。
    fn put_back(&mut self, sent: String) {
        if self.contour.active {
            return;
        }
        self.words = join_words(&sent, &self.words);
        self.answered();
    }

    fn send(&mut self, provider: Box<dyn Provider + Send>) {
        let pending = self.pending.as_ref().unwrap();
        let path = pending.archive.clone();
        let request = pending.request.clone();
        let (send, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            progress: None,
            sent: self.take_sent(),
            events,
            cancel: cancel.clone(),
            arrived: 0,
        });
        std::thread::spawn(move || {
            let result = fs::create_dir_all(path.parent().unwrap())
                .map_err(ai::Failure::from)
                .and_then(|_| {
                    provider.run(&request, &path, &cancel, &mut |p| {
                        let _ = send.send(Event::Progress(p));
                    })
                });
            let _ = send.send(Event::Done(result));
        });
    }
    fn progress(&mut self, ui: &mut Ui) {
        if let Some(j) = &self.job {
            ui.spinner();
            if let Some((activity, elapsed)) = j.progress {
                ui.label(format!("{activity}　{}秒", elapsed.as_secs()));
            }
            let stopping = j.cancel.load(Ordering::Acquire);
            if j.arrived > 0 {
                ui.label(if self.asking_steps {
                    format!("{}段", j.arrived)
                } else {
                    format!("変更{}つ", j.arrived)
                });
            }
            if ui
                .add_enabled(
                    !stopping,
                    Button::new(if stopping {
                        "中止中"
                    } else {
                        "依頼をやめる"
                    }),
                )
                .clicked()
            {
                j.cancel.store(true, Ordering::Release);
                let sent = j.sent.clone();
                self.put_back(sent);
            }
        }
    }
    fn poll(&mut self, d: &mut Doc, ctx: &Context) {
        let Some(j) = &mut self.job else { return };
        if d.painting || d.previewing() || d.state.owner.is_some() || d.state.compare.drag.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(120));
        loop {
            match j.events.try_recv() {
                Ok(Event::Progress(p)) => {
                    j.progress = Some((p.activity, p.elapsed));
                    if let Some(t) = p.received.or(p.part)
                        && t != self.answer
                    {
                        if !self.contour.active {
                            j.arrived = ai::arrived(&t).map_or(0, |(n, _)| n);
                        }
                        self.answer = t;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                done => {
                    let cancelled = j.cancel.load(Ordering::Acquire);
                    let sent = self.job.take().unwrap().sent;
                    let path = self.pending.as_ref().unwrap().archive.clone();
                    if ai::has_reply(&path) {
                        self.history.push(path);
                    }
                    if self.contour.active {
                        let pending = self.pending.take().unwrap();
                        self.message = match done {
                            Ok(Event::Done(Ok(answer))) if !cancelled => {
                                self.answer = answer.text;
                                self.contour.receive(&self.answer, &pending.archive)
                            }
                            Ok(Event::Done(Err(e))) if !cancelled => contours::failure(&e),
                            _ => ai::Failure::Cancelled.message().into(),
                        };
                        d.status = self.message.clone();
                        return;
                    }
                    match done {
                        Ok(Event::Done(Ok(a))) if !cancelled => {
                            self.answered();
                            self.picture = Default::default();
                            if self.mode != 0 && a.thread.is_some() {
                                self.thread = a.thread;
                                self.checked = None;
                                self.mode = 2;
                            }
                            self.answer = a.text;
                            self.review(d);
                        }
                        _ => {
                            if !cancelled {
                                self.put_back(sent);
                            }
                            let e = match done {
                                Ok(Event::Done(Err(e))) => e,
                                _ => ai::Failure::Cancelled,
                            };
                            self.manual_fallback = !self.asking_steps;
                            self.message = trouble(&e);
                            if self.asking_steps && e == ai::Failure::Malformed {
                                self.pending = None;
                                self.asking_steps = false;
                                self.message = "工程を読めません。もう一度頼んでください。".into();
                                d.status = self.message.clone();
                                return;
                            }
                            if let Some((n, whole)) = ai::arrived(&self.answer)
                                && e != ai::Failure::Malformed
                            {
                                // 途中まででも、書き終わった変更は比べて選べる案にする。
                                let why = trouble(&e);
                                self.answer = whole;
                                self.pending.as_mut().unwrap().automatic = false;
                                self.review(d);
                                if self.report.variant.is_some() {
                                    self.message =
                                        format!("{why}　届いた変更{n}つを「案を比べる」に保存");
                                }
                            } else if self.answer.is_empty() || e != ai::Failure::Malformed {
                                // 書き終わった変更がない途中の文は、控えにだけ残す。
                                self.answer.clear();
                                self.pending = None;
                            } else {
                                self.pending.as_mut().unwrap().automatic = false;
                            }
                        }
                    }
                    d.status = self.message.clone();
                    return;
                }
            }
        }
    }
    fn review(&mut self, d: &mut Doc) {
        if self.asking_steps {
            self.asking_steps = false;
            if let Some(p) = self.pending.take() {
                self.latest = Some(p.archive);
                self.read_steps(Some(p.request));
            }
            return;
        }
        let Some(p) = &self.pending else { return };
        if self.reviewed != d.revision {
            self.choices.clear();
        }
        self.reviewed = d.revision;
        self.report = Default::default();
        let result = if let Some(list) = &self.steps {
            list.propose(&mut d.editor)
        } else {
            ai::parse(&self.answer)
                .and_then(|reply| p.request.propose(&mut d.editor, &reply, &self.choices))
        };
        match result {
            Err(e) => {
                self.message = e.split(['。', '\n']).next().unwrap_or_default().to_owned();
                return;
            }
            Ok(r) => self.report = r,
        }
        if !self.report.conflicts.is_empty() {
            self.message = "待つ間に変えた所があります。どちらを採用しますか？".into();
            return;
        }
        if let Some(id) = self.report.variant {
            let path = p.archive.clone();
            self.follow_up = false;
            self.latest = Some(path.clone());
            if let Ok(variant) = d.editor.project().variant(id)
                && let Ok(project) = variant.overlay()
            {
                self.pending_image = Some(form::save_thumbnail(project, path));
            }
            d.changed();
            d.state.compare.active = Some(id);
            d.state.compare.picks.clear();
            d.state.compare.focus = None;
            self.message.clear();
            if p.automatic {
                let selected = self.report.usable.iter().map(|i| *i as u64 + 1).collect();
                match d.adopt(&BTreeMap::from([(id, selected)])) {
                    Ok(()) => {
                        d.changed();
                        self.message = "自動で現在の作品に反映".into();
                    }
                    Err(e) => self.message = e.to_string(),
                }
            }
        } else if p.request.limits().is_some()
            && self.report.review.is_empty()
            && self
                .report
                .rejected
                .iter()
                .all(|(_, why)| *why == ai::OUTSIDE)
        {
            self.message =
                "指定範囲に収まる変更がありません。「Codex に頼む」で頼み直してください。".into();
            self.report.rejected.clear();
        } else if let Some((_, why)) = self.report.rejected.first() {
            self.message = format!(
                "返事を読めません\n{}",
                why.split(['。', '\n']).next().unwrap_or_default()
            );
            self.report.rejected.clear();
        } else {
            self.message = "案にできる変更が見つかりません。".into();
        }
        self.pending = None;
    }
    fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = fs::File::create_new(path)?;
        file.write_all(bytes)?;
        file.sync_data()
    }
    fn save_paste(&mut self) -> bool {
        let pending = self.pending.as_mut().unwrap();
        pending.automatic = false;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = if pending.archive.try_exists().unwrap_or(true) {
            self.folder.join(format!("{stamp}.reply"))
        } else {
            pending.archive.clone()
        };
        let data = serde_json::json!({"thread":null,"text":self.answer});
        let save = || -> std::io::Result<()> {
            if path != pending.archive {
                let sent = fs::read(pending.archive.with_extension("sent"))?;
                Self::write_new(&path.with_extension("sent"), &sent)?;
            }
            Self::write_new(&path, data.to_string().as_bytes())
        };
        if save().is_err() {
            self.message = ai::Failure::Storage.message().into();
            return false;
        }
        pending.archive = path.clone();
        self.history.push(path);
        true
    }
}
