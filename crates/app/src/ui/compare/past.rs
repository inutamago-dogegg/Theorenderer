use super::*;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use storage::past::{Entry, Past, Reason};

const READING: &str = "前の形を読んでいます…";
const BROKEN: &str = "この形を読み込めません。";
type Prepared = Result<(Box<Project>, Vec<(Object, String)>), &'static str>;
enum Work {
    List,
    Read(String, u64, Project),
    Card(String, Project),
    Prepare(Box<(Project, Project)>),
}
enum Reply {
    List(std::io::Result<Vec<Entry>>, u64),
    Read(String, u64, Option<Box<Project>>),
    Card(String, Option<ColorImage>),
    Prepare(Prepared),
}
struct Worker {
    tx: Sender<Work>,
    rx: Receiver<Reply>,
    busy: bool,
}
impl Worker {
    fn new(past: Past, ctx: Context) -> Self {
        let (tx, jobs) = channel();
        let (out, rx) = channel();
        std::thread::spawn(move || {
            theo_core::priority::background();
            let mut renderer = None;
            // 隣の形と同じ画素を使い回すため、最後に読んだ絵を持っておく。
            let mut held = None;
            for job in jobs {
                let reply = match job {
                    Work::List => Reply::List(past.list(), past.size()),
                    Work::Read(id, n, p) => {
                        let project = past.read(&id, &p).ok();
                        held.clone_from(&project);
                        Reply::Read(id, n, project.map(Box::new))
                    }
                    Work::Prepare(both) => {
                        let (now, old) = *both;
                        Reply::Prepare(
                            now.prepare_restore(old)
                                .map(|(p, left)| (Box::new(p), left)),
                        )
                    }
                    Work::Card(id, p) => {
                        let old = past.read(&id, &p).ok();
                        let image = old.as_ref().map(|p| {
                            let (w, h) = p.size();
                            let scale = (128. / w as f32).min(80. / h as f32);
                            let size = [w, h].map(|v| (v as f32 * scale).round().max(1.) as usize);
                            if p.layers_in(p.selected_stage())
                                .any(|l| l.content == theo_core::Content::Scene3D)
                                && let Ok(r) = renderer.get_or_insert_with(render::Renderer::new)
                                && let Some(im) = preview::scene_card(r, p, size)
                            {
                                return im;
                            }
                            preview::thumbnail(p, size)
                        });
                        if old.is_some() {
                            held = old;
                        }
                        Reply::Card(id, image)
                    }
                };
                if out.send(reply).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            tx,
            rx,
            busy: false,
        }
    }
}
// 戻せない物を先に調べ、直前の形を残してから戻す。
enum Restore {
    Ready(u64),
    Preparing(u64),
    Prepared(u64, Prepared),
    Keeping(u64, storage::Receipt, Prepared),
    Apply(u64, Prepared),
}
#[derive(Default)]
pub(in crate::ui) struct History {
    pub(in crate::ui) refresh: bool,
    seen: u64,
    worker: Option<Worker>,
    entries: Option<Vec<Entry>>,
    pub(in crate::ui) size: Option<u64>,
    selected: Option<String>,
    selected_date: String,
    generation: u64,
    project: Option<Project>,
    broken: bool,
    cards: BTreeMap<String, Option<TextureHandle>>,
    pictures: pictures::Pictures,
    restore: Option<Restore>,
    keeps: Vec<storage::Receipt>,
    message: String,
}
fn receipt(rx: &storage::Receipt) -> Option<std::io::Result<()>> {
    match rx.try_recv() {
        Ok(r) => Some(r),
        Err(TryRecvError::Empty) => None,
        Err(_) => Some(Err(std::io::Error::other("記録が中断されました。"))),
    }
}
impl Doc {
    pub(in crate::ui) fn adopt(
        &mut self,
        choices: &BTreeMap<Object, std::collections::BTreeSet<u64>>,
    ) -> Result<(), String> {
        let p = self.editor.project();
        let reason = if choices
            .keys()
            .any(|&id| p.variant(id).is_ok_and(|v| v.batch.origin == Origin::Ai))
        {
            Reason::BeforeAi
        } else {
            Reason::Branch
        };
        self.writer
            .keep(p, reason)
            .recv()
            .map_err(|_| "記録が中断されました。".to_owned())?
            .map_err(|e| format!("前の形を残せませんでした。{e}"))?;
        self.editor
            .accept_together(choices)
            .map_err(|e| e.to_string())
    }
    pub(in crate::ui) fn poll_past(&mut self, ctx: &Context) {
        let mut h = std::mem::take(&mut self.past);
        h.poll(self, ctx);
        self.past = h;
    }
}
impl History {
    pub(in crate::ui) fn open(&mut self) {
        self.refresh = true;
        if !self.waiting() {
            self.entries = None;
            self.selected = None;
            self.project = None;
            self.broken = false;
            self.generation += 1;
        }
    }
    pub(in crate::ui) fn fit(&mut self) {
        self.pictures.zoom = 1.;
        self.pictures.pan = Vec2::ZERO;
    }
    pub(in crate::ui) fn zoom(&self) -> f32 {
        if self.pictures.zoom == 0. {
            1.
        } else {
            self.pictures.zoom
        }
    }
    pub(in crate::ui) fn waiting(&self) -> bool {
        self.restore.is_some()
    }
    /// 戻す途中なら取りやめる。残し終えた直前の形はそのまま残る。
    pub(in crate::ui) fn cancel(&mut self) -> bool {
        self.restore.take().is_some()
    }
    pub(in crate::ui) fn keeping(&self) -> bool {
        !self.keeps.is_empty()
    }
    fn start(&mut self, d: &Doc) {
        self.message.clear();
        self.restore = Some(Restore::Ready(d.revision));
    }
    fn send(&mut self, d: &Doc, ctx: &Context, job: Work) {
        let w = self
            .worker
            .get_or_insert_with(|| Worker::new(d.writer.past(), ctx.clone()));
        w.busy = w.tx.send(job).is_ok();
        if !w.busy {
            self.failure();
        }
    }
    fn failure(&mut self) {
        self.worker = None;
        self.restore = None;
        self.broken = true;
        self.message.clear();
    }
    fn poll(&mut self, d: &mut Doc, ctx: &Context) {
        let n = d.writer.past().revision();
        if self.seen != n {
            self.seen = n;
            self.refresh = true;
        }
        self.keeps.retain(|rx| {
            let Some(result) = receipt(rx) else {
                return true;
            };
            if let Err(e) = result {
                d.error = format!("前の形を残せませんでした。{e}");
            }
            false
        });
        if let Some(w) = &mut self.worker
            && w.busy
        {
            match w.rx.try_recv() {
                Ok(reply) => {
                    w.busy = false;
                    match reply {
                        Reply::List(list, size) => {
                            self.size = Some(size);
                            self.entries = list.ok().map(|mut v| {
                                v.reverse();
                                v
                            });
                        }
                        Reply::Read(id, n, p) => {
                            if self.generation == n && self.selected.as_ref() == Some(&id) {
                                self.broken = p.is_none();
                                self.project = p.map(|p| *p);
                            }
                        }
                        Reply::Card(id, image) => {
                            self.cards.insert(
                                id,
                                image.map(|im| {
                                    ctx.load_texture("前の形", im, TextureOptions::LINEAR)
                                }),
                            );
                        }
                        Reply::Prepare(p) => {
                            if let Some(Restore::Preparing(n)) = &self.restore {
                                self.restore = Some(Restore::Prepared(*n, p));
                            }
                        }
                    }
                }
                Err(TryRecvError::Disconnected) => self.failure(),
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(Restore::Keeping(_, rx, _)) = &self.restore
            && let Some(result) = receipt(rx)
            && let Some(Restore::Keeping(n, _, prepared)) = self.restore.take()
        {
            match result {
                Ok(()) => self.restore = Some(Restore::Apply(n, prepared)),
                Err(e) => {
                    d.error = format!("戻す直前の形の保存に失敗しました。{e}");
                }
            }
        }
        if !d.can_restore_past()
            || ctx.input(|i| i.pointer.any_down())
            || self.worker.as_ref().is_some_and(|w| w.busy)
        {
            return;
        }
        match self.restore.take() {
            Some(Restore::Ready(n) | Restore::Prepared(n, _) | Restore::Apply(n, _))
                if n != d.revision =>
            {
                self.start(d)
            }
            Some(Restore::Prepared(n, Ok(prepared))) => {
                let rx = d
                    .writer
                    .keep_before_restore(d.editor.project(), &prepared.1);
                self.restore = Some(Restore::Keeping(n, rx, Ok(prepared)));
            }
            Some(Restore::Ready(n)) => {
                self.restore = Some(Restore::Preparing(n));
                self.send(
                    d,
                    ctx,
                    Work::Prepare(Box::new((
                        d.editor.project().clone(),
                        self.project.as_ref().unwrap().clone(),
                    ))),
                );
            }
            Some(Restore::Apply(_, Ok((mut p, left)))) => {
                let selected = p.workspace.selected;
                p.workspace.clone_from(&d.editor.project().workspace);
                if !p.layers().iter().any(|l| l.id == p.workspace.selected) {
                    p.workspace.selected = selected
                }
                p.name.clone_from(&d.editor.project().name);
                d.editor.restore(*p);
                d.did_restore();
                self.keeps
                    .push(d.writer.keep(d.editor.project(), Reason::Restored));
                for (variant, label) in [(true, "案"), (false, "資料やメモ、測った物")] {
                    let names: Vec<_> = left
                        .iter()
                        .filter(|(id, _)| (id.0 == Kind::Variant) == variant)
                        .map(|(_, s)| s.as_str())
                        .collect();
                    if !names.is_empty() {
                        self.message.push_str(&format!(
                            "{label}{}件　「戻す前」に保存　{} ",
                            names.len(),
                            names.join("、")
                        ));
                    }
                }
            }
            Some(Restore::Prepared(_, Err(e)) | Restore::Apply(_, Err(e))) => {
                d.error = format!("{BROKEN}{e}")
            }
            other => self.restore = other,
        }
    }
}

fn mark(reason: Option<&Reason>) -> &'static str {
    match reason {
        Some(Reason::Saved) => "保存した時",
        Some(Reason::Auto) => "自動",
        Some(Reason::Opened) => "開いた時",
        Some(Reason::BeforeRestore) => "戻す前",
        Some(Reason::Restored) => "戻した後",
        Some(Reason::Branch) => "採用前",
        Some(Reason::BeforeAi) => "AIの前",
        _ => "",
    }
}
pub(super) fn date_label([y, m, d, h, min]: [i32; 5], today: [i32; 5]) -> String {
    let [year, month, day, ..] = today;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        3 if leap => 29,
        3 => 28,
        5 | 7 | 10 | 12 => 30,
        _ => 31,
    };
    let yesterday = if day > 1 {
        (year, month, day - 1)
    } else if month == 1 {
        (year - 1, 12, 31)
    } else {
        (year, month - 1, last)
    };
    let date = if (y, m, d) == (year, month, day) {
        "今日".into()
    } else if (y, m, d) == yesterday {
        "昨日".into()
    } else if y == year {
        format!("{m}月{d}日")
    } else {
        format!("{y}年{m}月{d}日")
    };
    format!("{date} {h}時{min:02}分")
}
fn when(entry: &Entry) -> String {
    let Some(t) = entry
        .time
        .and_then(|ms| UNIX_EPOCH.checked_add(Duration::from_millis(ms)))
    else {
        return "日時不明".into();
    };
    if cfg!(test) {
        return "今日 12時00分".into();
    }
    date_label(local_parts(t).0, local_parts(SystemTime::now()).0)
}
pub(super) fn show(d: &mut Doc, ui: &mut Ui) {
    let mut h = std::mem::take(&mut d.past);
    Frame::new().inner_margin(8).show(ui, |ui| h.draw(d, ui));
    d.past = h;
}
impl History {
    fn draw(&mut self, d: &mut Doc, ui: &mut Ui) {
        let mut card = None;
        let mut chosen = None;
        let busy = self.restore.is_some();
        let idle = self.worker.as_ref().is_none_or(|w| !w.busy);
        if let Some(entries) = &self.entries {
            if let Some(latest) = entries.first() {
                if self.selected.is_none() {
                    chosen = Some((latest.id.clone(), when(latest)));
                }
                ScrollArea::horizontal().show_viewport(ui, |ui, rect| {
                    let stride = 190.;
                    ui.set_min_size(vec2(stride * entries.len() as f32, 130.));
                    let start = (rect.left() / stride).floor() as usize;
                    let end = ((rect.right() / stride).ceil() as usize).min(entries.len());
                    for (i, e) in entries.iter().enumerate().take(end).skip(start) {
                        let r = Rect::from_min_size(
                            ui.min_rect().min + vec2(i as f32 * stride, 0.),
                            vec2(stride - 6., 128.),
                        );
                        let label = when(e);
                        let response = ui.interact(r, ui.make_persistent_id(&e.id), Sense::click());
                        let title = format!("{} {}", label, mark(e.reason.as_ref()));
                        response.widget_info(|| {
                            WidgetInfo::selected(
                                Role::Button,
                                !busy,
                                self.selected.as_ref() == Some(&e.id),
                                &title,
                            )
                        });
                        if !busy && response.clicked() {
                            chosen = Some((e.id.clone(), label.clone()));
                        }
                        let paint = ui.painter();
                        let marked = self.selected.as_ref() == Some(&e.id) || response.hovered();
                        if marked {
                            paint.rect_stroke(
                                r,
                                4.,
                                Stroke::new(2., ui.visuals().text_color()),
                                StrokeKind::Inside,
                            );
                        }
                        if let Some(Some(t)) = self.cards.get(&e.id) {
                            let [w, h] = t.resolution();
                            paint.image(
                                t.id(),
                                Rect::from_center_size(
                                    r.center_top() + vec2(0., 43.),
                                    vec2(w as f32, h as f32),
                                ),
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                Color32::WHITE,
                            );
                        } else if card.is_none() && !self.cards.contains_key(&e.id) {
                            card = Some(e.id.clone());
                        }
                        for (y, text) in [(95., label.as_str()), (115., mark(e.reason.as_ref()))] {
                            paint.text(
                                r.center_top() + vec2(0., y),
                                Align2::CENTER_CENTER,
                                text,
                                FontId::proportional(13.),
                                ui.visuals().text_color(),
                            );
                        }
                    }
                });
            }
        } else if self.refresh || !idle {
            ui.label(READING);
        } else {
            ui.label("前の形の一覧を読み込めません。");
        }
        if let Some((id, label)) = chosen {
            self.selected = Some(id);
            self.selected_date = label;
            self.project = None;
            self.generation += 1;
            self.broken = false;
            self.message.clear();
        }
        if idle && !busy {
            if let Some(id) = &self.selected
                && self.project.is_none()
                && !self.broken
            {
                self.send(
                    d,
                    ui.ctx(),
                    Work::Read(id.clone(), self.generation, d.editor.project().clone()),
                );
            } else if self.refresh {
                self.refresh = false;
                self.send(d, ui.ctx(), Work::List);
            } else if let Some(id) = card {
                self.send(d, ui.ctx(), Work::Card(id, d.editor.project().clone()));
            }
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if self.broken {
            ui.label(BROKEN);
        } else if let Some(p) = &self.project {
            let now = d.editor.project();
            let label = &self.selected_date;
            // 保存の途中でも押せる。戻すのは、保存が終わってから。
            let enabled = !busy
                && d.hands_free()
                && self.pictures.drag.is_none()
                && ui.ctx().dragged_id().is_none();
            let clicked = ui
                .horizontal(|ui| {
                    ui.add_sized([ui.available_width() / 2., 24.], Label::new("今の絵"));
                    ui.label(format!("前の形　{label}"));
                    ui.add_enabled(
                        enabled,
                        Button::new(if busy {
                            "戻しています…"
                        } else {
                            "この形に戻す"
                        }),
                    )
                    .clicked()
                })
                .inner;
            let size = ui.available_size();
            ui.allocate_ui(size, |ui| {
                self.pictures.show(
                    ui,
                    (now, None),
                    p,
                    (
                        pictures::Source::Past(self.generation),
                        d.revision,
                        now.workspace.time,
                    ),
                    [String::new(), String::new()],
                    None,
                    &mut d.state.compare.view,
                );
            });
            if clicked {
                self.start(d);
                ui.ctx().request_repaint();
            }
        } else if self.selected.is_some() {
            ui.label(READING);
        }
    }
}

#[cfg(test)]
impl History {
    pub(in crate::ui) fn labels(&self) -> Option<Vec<&'static str>> {
        Some(
            self.entries
                .as_ref()?
                .iter()
                .map(|e| mark(e.reason.as_ref()))
                .collect(),
        )
    }
    pub(in crate::ui) fn paired(&self) -> bool {
        self.pictures.paired()
    }
}

#[test]
fn local_dates() {
    let today = [2026, 1, 1, 12, 0];
    assert_eq!(date_label(today, today), "今日 12時00分");
    assert_eq!(date_label([2025, 12, 31, 18, 20], today), "昨日 18時20分");
    assert_eq!(
        date_label([2025, 12, 24, 18, 20], today),
        "2025年12月24日 18時20分"
    );
    assert_eq!(
        date_label([2026, 12, 24, 18, 20], [2026, 12, 28, 0, 0]),
        "12月24日 18時20分"
    );
}
