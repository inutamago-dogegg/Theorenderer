use super::*;
mod bar;
mod icons;
pub(super) use bar::{Background, draw_bar};
pub(super) use icons::clock;
use icons::*;
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use storage::clips::song as clips;
use theo_song::{Command, Error, Peak, Player, Waveform};

// 棚の読み込み中も編集できるように、増えた資料と記録だけを一度で適用する。
pub(super) struct Addition {
    pub item: Box<Item>,
    pub ops: Vec<Op>,
    pub restored: bool,
}
impl Addition {
    pub fn fits(&self, p: &Project) -> bool {
        if self.ops.is_empty() {
            return p
                .item(self.item.id)
                .is_ok_and(|i| clips::clip(i) == clips::clip(&self.item));
        }
        self.ops
            .iter()
            .all(|op| matches!(op,Op::Create(i) if p.item(i.id).is_err()))
    }
}
pub(super) fn prepare(
    p: Project,
    load: impl FnOnce(&mut theo_core::Editor) -> io::Result<(KeyId, bool)>,
) -> io::Result<Addition> {
    let mut editor = theo_core::Editor::new(p.clone());
    let (id, restored) = load(&mut editor)?;
    let after = editor.project();
    let item = after.item(id).map_err(io::Error::other)?.clone();
    let ops = [K::Reference, K::Note]
        .into_iter()
        .flat_map(|k| after.items(k))
        .filter(|i| p.item(i.id).is_err())
        .cloned()
        .map(Op::Create)
        .collect();
    Ok(Addition {
        item: Box::new(item),
        ops,
        restored,
    })
}

struct CopyFile(PathBuf, AtomicBool);
impl Drop for CopyFile {
    fn drop(&mut self) {
        // 外部アプリが開く写しは次の起動時の掃除に任せる。
        if !self.1.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&self.0);
        }
    }
}
struct Track {
    player: Option<Arc<Player>>,
    wave: Option<Waveform>,
    file: Arc<CopyFile>,
    rate: u32,
    length: Option<f64>,
    problem: Option<Error>,
}
fn open(item: Item, cancel: Arc<AtomicBool>) -> io::Result<Track> {
    let mut source = clips::source(&item)?;
    let shelf = storage::clips::open_shelf()?;
    let info = shelf
        .info(clips::clip(&item).unwrap())
        .map_err(|_| io::Error::other("棚の曲を読めません"))?;
    let Some(ext @ ("wav" | "mp3" | "ogg" | "flac" | "m4a")) = info["ext"].as_str() else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let dir = storage::clips::staging()?;
    theocore::shelf::safe(&dir).map_err(|_| io::Error::other("保存先を確認してください"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = dir.join(format!("listen-{}-{stamp}.{ext}", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut out = options.open(&path)?;
    let file = Arc::new(CopyFile(path, AtomicBool::new(false)));
    use io::{Read, Write};
    let mut buf = vec![0; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = source.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
    }
    drop(out);
    let mut track = Track {
        player: None,
        wave: None,
        file,
        rate: 0,
        length: None,
        problem: None,
    };
    let path = &track.file.0;
    match theo_song::inspect(path) {
        Ok(info) => {
            track.rate = info.rate;
            track.length = info.duration().map(|d| d.as_secs_f64());
            #[cfg(any(test, feature = "replay"))]
            let player = Player::silent(path.clone());
            #[cfg(not(any(test, feature = "replay")))]
            let player = Player::open(path.clone());
            match player {
                Ok(p) => track.player = Some(Arc::new(p)),
                Err(e) => track.problem = Some(e),
            }
            if let Some(n) = info.frames.filter(|n| *n > 0) {
                match Waveform::start(path.clone(), 0..n, n.div_ceil(1600)) {
                    Ok(w) => track.wave = Some(w),
                    Err(e) => track.problem = Some(e),
                }
            }
        }
        Err(e) => {
            track.problem = Some(e);
            if let Error::Unsupported { duration, .. } | Error::Protected { duration, .. } = e {
                track.length = duration.map(|d| d.as_secs_f64());
            }
        }
    }
    Ok(track)
}

#[derive(Default)]
pub(super) struct Listening {
    preview: Option<thread::JoinHandle<io::Result<Addition>>>,
    addition: Option<Addition>,
    key: String,
    title: String,
    active: bool,
    watch: Option<bar::Watch>,
    loading: Option<thread::JoinHandle<io::Result<Track>>>,
    cancel: Arc<AtomicBool>,
    track: Option<Track>,
    peaks: Vec<Peak>,
    status: theo_song::Status,
    range: Option<(f64, f64)>,
    anchor: Option<f64>,
    before: Option<(f64, f64)>,
    replay: bool,
    repeating: bool,
    edge: Option<bool>,
    toggle: bool,
    edit: Option<(KeyId, String)>,
    memo: Draft,
    writing: bool,
    category: Option<usize>,
    error: String,
    launching: Option<thread::JoinHandle<io::Result<()>>>,
}
impl Drop for Listening {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.stop();
        if let Some(track) = self.track.take() {
            thread::spawn(move || drop(track));
        }
    }
}
impl Listening {
    pub(super) fn preview(&mut self, p: &Project, id: String) {
        let p = p.clone();
        self.preview = Some(thread::spawn(move || {
            prepare(p, |editor| clips::take(editor, &id).map(|id| (id, false)))
        }));
    }
    pub(super) fn previewing(&self) -> bool {
        self.preview.is_some() || self.addition.is_some()
    }
    pub(super) fn caption(&self, id: &str, base: &str) -> String {
        if self.key == id
            && let Some(n) = self.track.as_ref().and_then(|t| t.length)
        {
            return clock(n);
        }
        base.into()
    }
    pub(super) fn cancel_drag(&mut self) -> bool {
        if self.anchor.take().is_some() {
            self.range = self.before;
            true
        } else {
            false
        }
    }
    pub(super) fn stop(&mut self) {
        self.replay = false;
        self.cancel_drag();
        self.send(Command::Stop);
    }
    pub(super) fn recall(&mut self, draft: &Draft) {
        self.resume(draft);
        self.replay = true;
    }
    fn resume(&mut self, draft: &Draft) {
        self.stop();
        self.edge = None;
        self.memo.clone_from(draft);
        self.range = draft.start.zip(draft.end);
        self.category = draft.song_category;
        self.writing = true;
        self.repeating = self.range.is_some();
    }

    pub(super) fn needs_retry(&self) -> bool {
        self.track.is_none() && self.loading.is_none() && !self.key.is_empty()
    }
    pub(super) fn retry(&mut self) {
        self.stop();
        self.cancel.store(true, Ordering::Relaxed);
        self.key.clear();
        self.active = false;
        self.watch = None;
        self.error.clear();
        self.cancel = Arc::default();
        self.status = Default::default();
        self.peaks.clear();
        if let Some(track) = self.track.take() {
            thread::spawn(move || drop(track));
        }
    }

    fn send(&mut self, c: Command) {
        if let Some(p) = self.track.as_ref().and_then(|t| t.player.as_ref())
            && p.send(c).is_err()
        {
            self.error = "曲を再生できません".into();
        }
    }
    fn play(&mut self, at: f64) {
        let Some(rate) = self
            .track
            .as_ref()
            .filter(|t| t.player.is_some())
            .map(|t| t.rate)
            .filter(|r| *r > 0)
        else {
            return;
        };
        let frame = |t: f64| (t * rate as f64).round() as u64;
        self.sync_repeat();
        self.send(Command::Seek(frame(at)));
        self.active = true;
        self.send(Command::Play);
    }
    fn update(&mut self, ui: &Ui, item: &Item) {
        if self.key.is_empty() {
            self.key = clips::clip(item).unwrap().into();
            let item = item.clone();
            let flag = self.cancel.clone();
            self.loading = Some(thread::spawn(move || open(item, flag)));
        }
        if self.loading.as_ref().is_some_and(|j| j.is_finished()) {
            self.track = self
                .loading
                .take()
                .unwrap()
                .join()
                .ok()
                .and_then(Result::ok);
            if self.track.is_none() {
                self.error = "原本を読み込めません".into();
            }
        }
        if self.launching.as_ref().is_some_and(|j| j.is_finished())
            && !matches!(self.launching.take().unwrap().join(), Ok(Ok(())))
        {
            self.error = "曲を開けません".into();
        }
        if let Some(t) = &mut self.track {
            if let Some(w) = &t.wave {
                let mut done = false;
                loop {
                    match w.batches().try_recv() {
                        Ok(Ok(batch)) => self.peaks.extend(batch),
                        Ok(Err(e)) => {
                            t.problem = Some(e);
                            done = true;
                            break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(_) => {
                            done = true;
                            break;
                        }
                    }
                }
                if done {
                    t.wave = None;
                }
            }
            if let Some(status) = t.player.as_deref().and_then(Player::try_status) {
                self.status = status;
            }
            if self.replay && t.player.is_some() {
                self.replay = false;
                self.play(self.range.map_or(0., |r| r.0));
            }
        }
        if self.loading.is_some()
            || self.launching.is_some()
            || self
                .track
                .as_ref()
                .is_some_and(|t| t.player.is_some() || t.wave.is_some())
        {
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if self.status.playing {
                    33
                } else {
                    100
                }));
        }
    }

    fn waveform(&mut self, ui: &mut Ui, len: f64, rate: f64, at: f64) {
        let beside = ui.available_width() < 300.;
        let (rect, hit) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                if beside {
                    // 残した言葉の行も見えるよう、波形を低くする。
                    (ui.available_height() * 0.3).clamp(48., 110.)
                } else {
                    (ui.available_height() * 0.43).clamp(88., 280.)
                },
            ),
            Sense::click_and_drag(),
        );
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, "曲の波形"));
        let x = |t: f64| rect.left() + rect.width() * (t / len).clamp(0., 1.) as f32;
        let time = |p: Pos2| {
            (((p.x - rect.left()) / rect.width()).clamp(0., 1.) as f64 * len * rate).round() / rate
        };
        let range = self.range;
        let anchor = |p: Pos2| match range {
            Some((a, b))
                if (x(a) - p.x).abs() <= 7. && (x(a) - p.x).abs() <= (x(b) - p.x).abs() =>
            {
                Some(b)
            }
            Some((a, b)) if (x(b) - p.x).abs() <= 7. => Some(a),
            _ => None,
        };
        let hit = hit.on_hover_cursor(CursorIcon::Crosshair);
        if hit.hover_pos().and_then(anchor).is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if hit.drag_started_by(PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.before = self.range;
            self.edge = anchor(p).map(|fixed| range.is_some_and(|(a, _)| fixed == a));
            self.anchor = Some(anchor(p).unwrap_or_else(|| time(p)));
        }
        if let Some(p) = hit.interact_pointer_pos() {
            if hit.clicked() {
                self.edge = anchor(p).map(|fixed| range.is_some_and(|(a, _)| fixed == a));
                if self.edge.is_none() {
                    self.repeating = false;
                    self.play(time(p));
                }
            } else if let Some(a) = self.anchor {
                let b = time(p);
                if a != b {
                    self.range = Some((a.min(b), a.max(b)));
                    if self.edge.is_some() {
                        self.edge = Some(b > a);
                    }
                }
            }
        }
        if hit.drag_stopped()
            && self.anchor.take().is_some()
            && let Some((a, _)) = self.range
        {
            self.repeating = true;
            self.play(a);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6., Color32::from_rgb(28, 39, 49));
        let mid = rect.center().y;
        let amp = rect.height() * 0.42;
        let ink = Color32::from_rgb(124, 211, 217);
        if let Some((a, b)) = self.range {
            painter.rect_filled(
                Rect::from_min_max(pos2(x(a), rect.top()), pos2(x(b), rect.bottom())),
                0.,
                Color32::from_rgb(43, 85, 105),
            );
        }
        painter.line_segment(
            [rect.left_center(), rect.right_center()],
            Stroke::new(1., Color32::from_gray(110)),
        );
        for peak in &self.peaks {
            let left = x(peak.start as f64 / rate);
            let right = x((peak.start + peak.frames) as f64 / rate);
            let y = |v: f32| mid - amp * v.clamp(-1., 1.);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(left, y(peak.max) - 0.5),
                    pos2(right.max(left + 1.), y(peak.min) + 0.5),
                ),
                0.,
                ink,
            );
        }
        if let Some((a, b)) = self.range {
            for (right, t) in [(false, a), (true, b)] {
                let selected = self.edge == Some(right);
                let handle = ui.interact(
                    Rect::from_center_size(pos2(x(t), mid), vec2(12., 32.)).intersect(rect),
                    hit.id.with(right),
                    Sense::hover(),
                );
                handle.widget_info(|| {
                    WidgetInfo::labeled(Role::Button, true, if right { "終わり" } else { "始まり" })
                });
                painter.line_segment(
                    [pos2(x(t), rect.top()), pos2(x(t), rect.bottom())],
                    Stroke::new(2., Color32::WHITE),
                );
                painter.rect_filled(
                    Rect::from_center_size(pos2(x(t), mid), vec2(9., 32.)),
                    3.,
                    if selected {
                        Color32::from_rgb(255, 191, 96)
                    } else {
                        Color32::WHITE
                    },
                );
                if selected && self.anchor.is_some() {
                    let cx =
                        x(t).clamp(rect.left() + 36., rect.right().max(rect.left() + 72.) - 36.);
                    let c = pos2(cx, rect.top() + 17.);
                    painter.rect_filled(
                        Rect::from_center_size(c, vec2(72., 24.)),
                        4.,
                        Color32::BLACK,
                    );
                    painter.text(
                        c,
                        Align2::CENTER_CENTER,
                        format!("{}:{:06.3}", (t / 60.) as u64, t % 60.),
                        FontId::proportional(13.),
                        Color32::WHITE,
                    );
                }
            }
        }
        painter.line_segment(
            [pos2(x(at), rect.top()), pos2(x(at), rect.bottom())],
            Stroke::new(2., Color32::from_rgb(255, 191, 96)),
        );
        if self.peaks.is_empty() {
            for i in 0..=40 {
                let px = x(len * i as f64 / 40.);
                let dy = if i % 5 == 0 { 12. } else { 5. };
                painter.line_segment(
                    [pos2(px, mid - dy), pos2(px, mid + dy)],
                    Stroke::new(1., ink),
                );
            }
        }
    }

    fn sync_repeat(&mut self) {
        let Some(t) = &self.track else { return };
        let rate = t.rate as f64;
        let span = self.range.or_else(|| t.length.map(|n| (0., n)));
        let frames = span
            .filter(|_| self.repeating)
            .map(|(a, b)| (a * rate).round() as u64..(b * rate).round() as u64)
            .filter(|r| !r.is_empty());
        self.send(Command::Repeat(frames));
    }
    fn controls(&mut self, ui: &mut Ui, notes: &[Item], recall: &mut Option<KeyId>) {
        let Some(track) = &self.track else {
            if self.loading.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    if icon(ui, Icon::Close, "中止", false).clicked() {
                        self.cancel.store(true, Ordering::Relaxed);
                        self.loading = None;
                        self.error = "読み込み中止".into();
                    }
                });
            }
            return;
        };
        let rate = if track.rate == 0 {
            1000.
        } else {
            track.rate as f64
        };
        let at = self.status.position as f64 / rate;
        let length = track.length.filter(|n| *n > 0.);
        let error = self.status.error.or(track.problem);
        let playable = track.player.is_some() && self.status.error.is_none();
        let file = track.file.clone();
        if let Some(len) = length {
            let mut ends = Vec::<f32>::new();
            let mut markers = Vec::new();
            let w = ui.available_width().max(24.);
            for n in notes {
                let Some(V::Time(t)) = n.values.get("start") else {
                    continue;
                };
                let x = (w * (t.seconds() / len) as f32).clamp(10., w - 10.);
                let row = ends
                    .iter()
                    .position(|end| *end <= x - 10.)
                    .unwrap_or(ends.len());
                if row == ends.len() {
                    ends.push(0.);
                }
                ends[row] = x + 10.;
                markers.push((row, x, n, t.seconds()));
            }
            if !markers.is_empty() {
                let (strip, _) =
                    ui.allocate_exact_size(vec2(w, ends.len() as f32 * 21.), Sense::hover());
                for (row, x, n, t) in markers {
                    let c = strip.min + vec2(x, row as f32 * 21. + 10.);
                    let r = ui.interact(
                        Rect::from_center_size(c, vec2(19., 20.)),
                        ui.scope_id().with(("mark", n.id)),
                        Sense::click(),
                    );
                    let name = format!("{}　{}", clock(t), text(n, "memo"));
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                    let ink = if r.hovered() || self.memo.source == Some(n.id) {
                        RED
                    } else {
                        Color32::from_rgb(30, 104, 115)
                    };
                    ui.painter().add(Shape::convex_polygon(
                        vec![
                            c + vec2(-6., -6.),
                            c + vec2(6., -6.),
                            c + vec2(6., 2.),
                            c + vec2(0., 8.),
                            c + vec2(-6., 2.),
                        ],
                        ink,
                        Stroke::NONE,
                    ));
                    if r.on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(name)
                        .clicked()
                    {
                        *recall = Some(n.id);
                    }
                }
            }
            self.waveform(ui, len, rate, at);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if playable {
                if icon(ui, Icon::Start, "曲をはじめから", false).clicked() {
                    self.play(if self.repeating {
                        self.range.map_or(0., |v| v.0)
                    } else {
                        0.
                    });
                }
                if transport(ui, self.status.playing, at > 0.).clicked() || self.toggle {
                    if self.status.playing {
                        self.stop()
                    } else {
                        self.play(if length.is_some_and(|n| at >= n) {
                            0.
                        } else {
                            at
                        })
                    }
                }
                if icon(ui, Icon::Loop, "繰り返し", self.repeating).clicked() {
                    self.repeating = !self.repeating;
                    self.sync_repeat();
                }
            } else if ui
                .add_enabled(
                    self.launching.is_none(),
                    Button::new("いつものアプリで聴く"),
                )
                .clicked()
            {
                self.launching = Some(thread::spawn(move || {
                    external::audio::launch(&file.0)?;
                    file.1.store(true, Ordering::Relaxed);
                    Ok(())
                }));
            }
            if let Some(n) = length {
                ui.label(format!("{} / {}", clock(at), clock(n)));
            } else if playable {
                ui.label(clock(at));
            }
        });
        self.toggle = false;
        match error {
            Some(Error::Disconnected | Error::NoDevice | Error::Output) => {
                ui.label("再生機器がありません");
            }
            Some(Error::Unsupported { .. } | Error::Protected { .. }) | None => {}
            _ => {
                ui.label("曲を再生できません");
            }
        }
    }
}

pub(super) fn show(d: &mut Doc, s: &mut State, current: Option<&Item>, ui: &mut Ui) {
    if let Some(i) = current
        && s.unfinished.get(&i.id).is_some_and(|v| !v.is_empty())
        && icon(ui, Icon::Draft, "書きかけに戻る", false).clicked()
    {
        s.resume(d.editor.project(), i.id);
        s.song.resume(&s.draft);
    }
    let l = &mut s.song;
    if let Some(job) = &l.preview {
        if !job.is_finished() {
            ui.spinner();
            if icon(ui, Icon::Close, "中止", false).clicked() {
                *l = Listening::default();
                s.reading = None;
                s.message = "読み込み中止".into();
                ui.ctx().request_repaint();
                return;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            return;
        }
        l.addition = l.preview.take().unwrap().join().ok().and_then(Result::ok);
        if l.addition.is_none() {
            s.message = "原本を読み込めません".into();
            ui.ctx().request_repaint();
            return;
        }
    }
    let Some(item) = current
        .cloned()
        .or_else(|| l.addition.as_ref().map(|a| (*a.item).clone()))
    else {
        return;
    };
    if !l.key.is_empty() && Some(l.key.as_str()) != clips::clip(&item) {
        *l = Listening::default();
    }
    if l.key.is_empty() && !l.replay {
        if current.is_some() && s.writing {
            l.resume(&s.draft);
        } else if current.is_none()
            && let Some(draft) = s.reading.as_ref().and_then(|r| s.shelf_drafts.get(&r.id))
        {
            l.resume(draft);
        }
    }
    text(&item, "name").clone_into(&mut l.title);
    l.update(ui, &item);
    if let Some(n) = l.track.as_ref().and_then(|t| t.length) {
        s.song_lengths.insert(l.key.clone(), n);
    }
    let mut notes: Vec<_> = d
        .editor
        .project()
        .items(K::Note)
        .filter(|n| current.is_some() && !clips::hidden(n) && n.link("reference") == Some(item.id))
        .cloned()
        .collect();
    let start = |n: &Item| match n.values.get("start") {
        Some(V::Time(t)) => t.seconds(),
        _ => -1.,
    };
    notes.sort_by(|a, b| start(a).total_cmp(&start(b)));
    let mut recall = None;
    let mut remove = None;
    let mut link = s.link;
    let mut search = None;
    let mut record = false;
    let mut restore = false;
    ScrollArea::vertical()
        .id_salt(("song", item.id))
        .show(ui, |ui| {
            // 右の欄では、題を上の行に出している。
            if d.screen_id() == "references" {
                ui.add(
                    Label::new(RichText::new(text(&item, "name")).heading().strong()).truncate(),
                );
            }
            l.controls(ui, &notes, &mut recall);
            if !l.error.is_empty() {
                ui.add(Label::new(&l.error).wrap());
                if l.needs_retry() && icon(ui, Icon::Retry, "もう一度開く", false).clicked() {
                    l.retry();
                    ui.ctx().request_repaint();
                }
                if current.is_some() && l.needs_retry() {
                    restore = icon(ui, Icon::Restore, "同じ曲を選び直す", false).clicked();
                }
            }

            let unknown = l.track.as_ref().is_some_and(|t| t.length.is_none());
            l.writing = l.range.is_some() || unknown;
            if l.writing {
                ui.horizontal(|ui| {
                    let field = ui.add(
                        TextEdit::singleline(&mut l.memo.memo)
                            .id_salt(("song-memo", item.id, l.memo.source))
                            .desired_width((ui.available_width() - 65.).max(1.)),
                    );
                    ui.ctx()
                        .accesskit_node_builder(field.id, |n| n.set_label("浮かんだ画"));
                    let enter = field.lost_focus()
                        && !d.composing
                        && ui.input(|i| i.key_pressed(Key::Enter));
                    let valid = l.range.is_some() || !l.memo.memo.trim().is_empty();
                    record = ui.add_enabled(valid, Button::new("残す")).clicked() || enter && valid;
                });
            }
            for n in &notes {
                ui.push_id(("song-row", n.id), |ui| {
                    ui.horizontal(|ui| {
                        let draft = Draft::from_note(n);
                        let times = draft
                            .start
                            .zip(draft.end)
                            .map(|(a, b)| format!("{} – {}", clock(a), clock(b)))
                            .unwrap_or_default();
                        let label = format!("{}　{}", times, draft.memo.replace(['\r', '\n'], " "));
                        ui.spacing_mut().item_spacing.x = 5.;
                        let w = (ui.available_width() - 110.).max(1.);
                        if let Some((_, words)) = l.edit.as_mut().filter(|(id, _)| *id == n.id) {
                            let f = ui.add(TextEdit::singleline(words).desired_width(w));
                            ui.ctx()
                                .accesskit_node_builder(f.id, |node| node.set_label("記録の言葉"));
                            if f.lost_focus() && !d.composing {
                                if !ui.input(|i| i.key_pressed(Key::Escape)) && *words != draft.memo
                                {
                                    d.apply_ops(vec![Op::Set(
                                        n.id.at("memo"),
                                        V::Text(words.clone()),
                                    )]);
                                    if l.memo.source == Some(n.id) && l.memo.memo == draft.memo {
                                        l.memo.memo.clone_from(words);
                                    }
                                }
                                l.edit = None;
                            } else if !f.has_focus() {
                                f.request_focus();
                            }
                        } else if ui
                            .add_sized(
                                vec2(w, 26.),
                                Button::new((label, eframe::egui::Atom::grow()))
                                    .frame_when_inactive(false)
                                    .truncate(),
                            )
                            .clicked()
                        {
                            recall = Some(n.id);
                        }
                        if icon(ui, Icon::Draft, "言葉を直す", false).clicked() {
                            l.edit = Some((n.id, draft.memo));
                        }

                        let more = icon(ui, Icon::More, "関連する記録", link == Some(n.id));
                        Popup::menu(&more).show(|ui| {
                            for (name, opposite) in [("似た例", false), ("反対の例", true)] {
                                if icon(
                                    ui,
                                    if opposite {
                                        Icon::Opposite
                                    } else {
                                        Icon::Similar
                                    },
                                    name,
                                    false,
                                )
                                .clicked()
                                {
                                    search = Some((n.id, opposite));
                                    ui.close();
                                }
                            }
                            if icon(
                                ui,
                                Icon::Link,
                                if link == Some(n.id) {
                                    "つなぐのをやめる"
                                } else {
                                    "別のメモとつなぐ"
                                },
                                link == Some(n.id),
                            )
                            .clicked()
                            {
                                link = if link == Some(n.id) { None } else { Some(n.id) };
                                ui.close();
                            }
                            if let Some(first) = link
                                .filter(|id| *id != n.id)
                                .and_then(|id| d.editor.project().item(id).ok())
                                && icon(ui, Icon::Join, "ここへ", false).clicked()
                            {
                                let mut ids = list(first, "related");
                                if !ids.contains(&n.id) {
                                    ids.push(n.id);
                                    d.apply_ops(vec![Op::Set(
                                        first.id.at("related"),
                                        V::List(ids),
                                    )]);
                                }
                                link = None;
                                ui.close();
                            }
                            for id in list(n, "related") {
                                if let Ok(other) = d.editor.project().item(id)
                                    && ui
                                        .link(if text(other, "memo").is_empty() {
                                            clock(Draft::from_note(other).start.unwrap_or_default())
                                        } else {
                                            text(other, "memo").to_owned()
                                        })
                                        .clicked()
                                {
                                    recall = Some(id);
                                    ui.close();
                                }
                            }
                        });
                        if icon(ui, Icon::Trash, "記録を削除", false).clicked() {
                            remove = Some(n.id);
                        }
                    })
                });
            }
            if let Some(r) = &mut s.reading {
                r.impressions(ui);
            }
        });
    if l.writing
        || !l.memo.memo.is_empty()
        || l.memo.source.is_some()
        || (current.is_none() && l.range.is_some())
        || l.category.is_some()
        || l.memo.start.is_some()
    {
        l.memo.song_category = l.category;
        l.memo.start = l.range.map(|v| v.0);
        l.memo.end = l.range.map(|v| v.1);
        if current.is_some() {
            s.draft.clone_from(&l.memo);
            s.writing = l.writing;
        } else if let Some(reading) = &s.reading {
            s.shelf_drafts
                .entry(reading.id.clone())
                .or_default()
                .clone_from(&l.memo);
        }
    }
    if l.active {
        if l.watch.is_none() {
            ui.ctx().request_repaint();
        }
        s.background = None;
    }
    s.link = link;
    if let Some((id, opposite)) = search {
        s.search.start(id, opposite, None);
    }
    if restore {
        media::restore_song(d.editor.project().clone(), s, item.id);
    }
    if let Some(n) = notes.iter().find(|n| Some(n.id) == remove) {
        remove_note(d, s, n);
    } else if let Some(n) = recall.and_then(|id| d.editor.project().item(id).ok()) {
        s.recall(d.editor.project(), n);
    } else if record {
        save(d, s, &item);
    }
}
fn save(d: &mut Doc, s: &mut State, item: &Item) {
    let l = &mut s.song;
    let mut ops = vec![];
    if let Some(add) = &l.addition {
        if !add.fits(d.editor.project()) {
            s.message = "資料が変わりました".into();
            return;
        }
        ops.clone_from(&add.ops);
    }
    let mut preview = Editor::new(d.editor.project().clone());
    if !ops.is_empty() && preview.manual(ops.clone()).is_err() {
        s.message = "曲を追加できません".into();
        return;
    }
    let p = preview.project();

    let note = if let Some((a, b)) = l.range {
        let Ok(note) = clips::note(p, item.id, a.into(), b.into(), l.memo.memo.clone(), None)
        else {
            l.error = "範囲が短すぎます".into();
            return;
        };
        note
    } else if l.track.as_ref().is_some_and(|t| t.length.is_none()) && !l.memo.memo.trim().is_empty()
    {
        Item::new(p.next_id(K::Note), None)
            .with("reference", V::Ref(Some(item.id)))
            .with("memo", V::Text(l.memo.memo.clone()))
    } else {
        return;
    };
    let mut id = note.id;
    if let Some(old) = l
        .memo
        .source
        .filter(|_| s.link.is_none())
        .and_then(|id| p.item(id).ok())
        .filter(|n| n.link("reference") == Some(item.id))
    {
        id = old.id;
        replace_fields(&mut ops, old, note, &[]);
    } else {
        ops.push(Op::Create(note));
    }
    if let Some(old) = s.link.and_then(|k| p.item(k).ok()) {
        let mut v = list(old, "related");
        v.push(id);
        ops.push(Op::Set(old.id.at("related"), V::List(v)));
    }
    if !ops.is_empty() {
        let rev = d.editor.project().revision;
        d.apply_ops(ops);
        if rev == d.editor.project().revision {
            return;
        }
    }
    if let Some(reading) = &s.reading {
        s.shelf_drafts.remove(&reading.id);
        let mut listening = std::mem::take(&mut s.song);
        listening.addition = None;
        s.select(item.id);
        s.song = listening;
    }
    s.song.memo = Draft::default();
    s.song.writing = false;
    s.song.category = None;
    s.draft = Draft::default();
    s.writing = false;
    s.link = None;
    s.message.clear();
}

#[cfg(test)]
impl State {
    pub(in crate::ui) fn song_ready(&self) -> bool {
        self.song.track.as_ref().is_some_and(|t| t.wave.is_none()) && !self.busy()
    }
    pub(in crate::ui) fn shelf_song_ready(&self, clip: &str) -> bool {
        self.song.key == clip && self.song_ready()
    }
    pub(in crate::ui) fn song_output(&self) -> Arc<Player> {
        self.song.track.as_ref().unwrap().player.clone().unwrap()
    }
    pub(in crate::ui) fn song_playing(&self) -> bool {
        self.song
            .track
            .as_ref()
            .and_then(|t| t.player.as_ref())
            .is_some_and(|p| p.status().playing)
    }
    pub(in crate::ui) fn song_loop(&self) -> Option<std::ops::Range<u64>> {
        let p = self.song.track.as_ref()?.player.as_ref()?;
        let range = p.repeat_range()?;
        let status = p.status();
        (status.playing && status.position == range.start).then_some(range)
    }
}

impl State {
    pub(in crate::ui) fn song_open(&self) -> bool {
        self.song.track.is_some()
    }
    pub(in crate::ui) fn song_key(&mut self, id: &str) {
        let l = &mut self.song;
        let Some(track) = &l.track else { return };
        if id == "song-play" {
            l.toggle = true;
            return;
        }
        let Some(len) = track.length else { return };
        let position = track
            .player
            .as_ref()
            .and_then(|p| p.try_status())
            .map_or(l.status.position, |s| s.position);
        let at = position as f64 / track.rate.max(1) as f64;
        let (a, b) = l.range.unwrap_or((0., len));
        let step = if id.ends_with("-large") { 0.1 } else { 0.001 };
        let delta = if id.starts_with("song-left") {
            -step
        } else {
            step
        };
        let (a, b, right) = match id {
            "song-in" if track.player.is_some() => (at, if at < b { b } else { len }, false),
            "song-out" if track.player.is_some() => (if a < at { a } else { 0. }, at, true),
            "song-in" | "song-out" => return,
            _ => match l.edge {
                Some(true) => (a, (b + delta).min(len), true),
                Some(false) => ((a + delta).max(0.), b, false),
                None => return,
            },
        };
        if a < b {
            l.range = Some((a, b));
            l.edge = Some(right);
            l.repeating = true;
            l.sync_repeat();
        }
    }
}
