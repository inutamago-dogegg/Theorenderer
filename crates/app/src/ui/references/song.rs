use super::*;
mod bar;
pub(super) use bar::{Background, draw_bar};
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
            return format!("曲 {n:.2} 秒");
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
        self.memo.clone_from(draft);
        self.range = draft.start.zip(draft.end);
        self.category = draft.song_category;
        self.writing = true;
        self.stop();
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
            && let Err(e) = p.send(c)
        {
            self.error = e.message().into();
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
        self.send(Command::Repeat(
            self.range
                .filter(|(a, b)| a < b)
                .map(|(a, b)| frame(a)..frame(b)),
        ));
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
                self.error="棚の曲が見つからないか、写しを作れません。記録は残っています。棚の原本と空き容量を確認してください".into();
            }
        }
        if self.launching.as_ref().is_some_and(|j| j.is_finished())
            && !matches!(self.launching.take().unwrap().join(), Ok(Ok(())))
        {
            self.error =
                "曲を開けません。既定のアプリを確認してください。記録は残っています".into();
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
        let (rect, hit) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                (ui.available_height() * 0.43).clamp(88., 280.),
            ),
            Sense::click_and_drag(),
        );
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, "曲の波形"));
        let x = |t: f64| rect.left() + rect.width() * (t / len).clamp(0., 1.) as f32;
        let time = |p: Pos2| {
            (((p.x - rect.left()) / rect.width()).clamp(0., 1.) as f64 * len * rate).round() / rate
        };
        let anchor = |p: Pos2| match self.range {
            Some((a, b))
                if (x(a) - p.x).abs() <= 7. && (x(a) - p.x).abs() <= (x(b) - p.x).abs() =>
            {
                Some(b)
            }
            Some((a, b)) if (x(b) - p.x).abs() <= 7. => Some(a),
            _ => None,
        };
        if hit.hover_pos().and_then(anchor).is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if hit.drag_started_by(PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.before = self.range;
            self.anchor = Some(anchor(p).unwrap_or_else(|| time(p)));
        }
        if let Some(p) = hit.interact_pointer_pos() {
            if hit.clicked() {
                self.range = None;
                self.play(time(p));
            } else if let Some(a) = self.anchor {
                let b = time(p);
                if a != b {
                    self.range = Some((a.min(b), a.max(b)));
                }
            }
        }
        if hit.drag_stopped()
            && self.anchor.take().is_some()
            && let Some((a, _)) = self.range
        {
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
            for t in [a, b] {
                painter.line_segment(
                    [pos2(x(t), rect.top()), pos2(x(t), rect.bottom())],
                    Stroke::new(2., Color32::WHITE),
                );
                painter.rect_filled(
                    Rect::from_center_size(pos2(x(t), mid), vec2(7., 26.)),
                    3.,
                    Color32::WHITE,
                );
            }
        }
        painter.line_segment(
            [pos2(x(at), rect.top()), pos2(x(at), rect.bottom())],
            Stroke::new(2., Color32::from_rgb(255, 191, 96)),
        );
        ui.label("押した所から再生　ドラッグした範囲を繰り返す");
    }

    fn controls(&mut self, ui: &mut Ui) -> f64 {
        let Some(track) = &self.track else {
            if self.loading.is_some() {
                ui.label("曲を開いています…");
                if ui.button("中止").clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                    self.loading = None;
                    self.error = "曲を開くのをやめました。記録は残っています".into();
                }
            }
            return 0.;
        };
        let rate = track.rate as f64;
        let at = self.status.position as f64 / rate.max(1.);
        let length = track.length;
        let playable = track.player.is_some();
        if let Some(e) = self.status.error.or(track.problem) {
            match e {
                Error::Unsupported { format, .. } => {
                    ui.label(format!(
                        "{format} はここで再生できません。秒数で範囲を残せます"
                    ));
                }
                _ => {
                    ui.label(e.message());
                }
            }
            if matches!(
                e,
                Error::Unsupported { .. }
                    | Error::Protected { .. }
                    | Error::NoDevice
                    | Error::Disconnected
                    | Error::Output
            ) && ui
                .add_enabled(
                    self.launching.is_none(),
                    Button::new("いつものアプリで聴く"),
                )
                .clicked()
            {
                let file = track.file.clone();
                self.launching = Some(thread::spawn(move || {
                    external::audio::launch(&file.0)?;
                    file.1.store(true, Ordering::Relaxed);
                    Ok(())
                }));
            }
        }
        if playable && let Some(len) = length.filter(|n| *n > 0.) {
            self.waveform(ui, len, rate, at);
        }
        ui.horizontal_wrapped(|ui| {
            if playable {
                if ui
                    .button(if self.status.playing {
                        "止める"
                    } else if at > 0. {
                        "続ける"
                    } else {
                        "再生"
                    })
                    .clicked()
                {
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
                if ui.button("はじめから").clicked() {
                    self.play(self.range.map_or(0., |v| v.0));
                }
                ui.label(format!("{at:.3} 秒"));
                if ui.button("ここから").clicked() {
                    self.range = Some((at, at));
                    self.send(Command::Repeat(None));
                }
                if ui.button("ここまで").clicked() {
                    let a = self.range.map_or(0., |r| r.0);
                    if a != at {
                        self.range = Some((a.min(at), a.max(at)));
                        self.play(a.min(at));
                    }
                }
            }
            if let Some(n) = length {
                ui.label(format!("長さ　{n:.2} 秒"));
            }
        });
        if !playable || length.is_none() || self.range.is_some() {
            let (mut a, mut b) = self.range.unwrap_or((at, at));
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                for (label, value) in [("始まり", &mut a), ("終わり", &mut b)] {
                    ui.label(label);
                    let field = ui.add(
                        DragValue::new(value)
                            .speed(0.01)
                            .range(0.0..=length.unwrap_or(f64::MAX))
                            .fixed_decimals(3)
                            .suffix(" 秒"),
                    );
                    ui.ctx().accesskit_node_builder(field.id, |n| {
                        n.set_label(format!("{label}の秒数"))
                    });
                    changed |= field.changed();
                }
            });
            if changed {
                self.range = Some((a, b));
                if playable {
                    self.send(Command::Repeat(
                        (a < b).then(|| (a * rate).round() as u64..(b * rate).round() as u64),
                    ));
                }
            }
        }
        at
    }
}

pub(super) fn show(d: &mut Doc, s: &mut State, current: Option<&Item>, ui: &mut Ui) {
    if let Some(i) = current
        && s.unfinished.get(&i.id).is_some_and(|v| !v.is_empty())
        && ui.button("書きかけに戻る").clicked()
    {
        s.resume(d.editor.project(), i.id);
        s.song.resume(&s.draft);
    }
    let l = &mut s.song;
    if let Some(job) = &l.preview {
        if !job.is_finished() {
            ui.label("棚の曲を開いています…");
            if ui.button("中止").clicked() {
                *l = Listening::default();
                s.reading = None;
                s.message = "曲を開くのをやめました。記録は残っています".into();
                ui.ctx().request_repaint();
                return;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            return;
        }
        l.addition = l.preview.take().unwrap().join().ok().and_then(Result::ok);
        if l.addition.is_none() {
            s.message = "棚の曲を確認できません。記録は残っています。原本を確認してください".into();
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
    let mut record = None;
    let mut restore = false;
    ScrollArea::vertical()
        .id_salt(("song", item.id))
        .show(ui, |ui| {
            ui.add(Label::new(RichText::new(text(&item, "name")).heading().strong()).wrap());
            let at = l.controls(ui);
            if !l.error.is_empty() {
                ui.add(Label::new(&l.error).wrap());
                if l.needs_retry() && ui.button("もう一度開く").clicked() {
                    l.retry();
                    ui.ctx().request_repaint();
                }
                if current.is_some() && l.needs_retry() {
                    restore = ui.button("同じ曲を選び直す").clicked();
                }
            }
            ui.horizontal_wrapped(|ui| {
                let changed =
                    l.range.is_some() || l.category.is_some() || l.memo != Draft::default();
                if super::record_button(ui, &mut l.writing, changed) {
                    record = Some(at);
                }
            });
            if l.writing {
                ui.horizontal_wrapped(|ui| {
                    for (i, name) in CATEGORIES.iter().enumerate() {
                        if ui.selectable_label(l.category == Some(i), *name).clicked() {
                            l.category = if l.category == Some(i) { None } else { Some(i) };
                        }
                    }
                });
                let field = ui.add(
                    TextEdit::multiline(&mut l.memo.memo)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("何に惹かれた？　言葉はあとからでも"),
                );
                ui.ctx()
                    .accesskit_node_builder(field.id, |n| n.set_label("浮かんだ画"));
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
    if restore {
        media::restore_song(d.editor.project().clone(), s, item.id);
    }
    if let Some(at) = record {
        save(d, s, &item, at);
    }
}
fn save(d: &mut Doc, s: &mut State, item: &Item, at: f64) {
    let l = &mut s.song;
    let mut ops = vec![];
    if let Some(add) = &l.addition {
        if !add.fits(d.editor.project()) {
            s.message = "資料が変わりました。入力は残っています。棚の曲を選び直してください".into();
            return;
        }
        ops.clone_from(&add.ops);
    }
    let mut preview = Editor::new(d.editor.project().clone());
    if !ops.is_empty() && preview.manual(ops.clone()).is_err() {
        s.message = "曲を追加できません。入力は残っています".into();
        return;
    }
    let p = preview.project();
    let length = l.track.as_ref().and_then(|t| t.length);
    let Some((a, b)) = l
        .range
        .map(|(a, b)| if a == b && a < at { (a, at) } else { (a, b) })
        .or_else(|| length.filter(|end| *end > at).map(|end| (at, end)))
    else {
        l.range = Some((at, at));
        s.message = "終わりの秒数を入れてください。言葉は残っています".into();
        return;
    };
    let category = l.category.map(|j| CATEGORIES[j].to_string());
    let Ok(note) = clips::note(
        p,
        item.id,
        a.into(),
        b.into(),
        l.memo.memo.clone(),
        category,
    ) else {
        s.message = "始まりより後に終わりを指定してください。言葉は残っています".into();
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
        replace_fields(&mut ops, old, note, &["category"]);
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
    s.message = "記録しました".into();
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
