use super::*;
use crate::ui::widgets::Choices as _;
use incoming::{Input, Receiver, Target};
use std::{collections::VecDeque, path::Path, thread};
use theo_core::{Id as KeyId, Item, Kind as K, Op, Value as V, fields::references::CATEGORIES};
mod board;
mod external;
mod find;
mod media;
mod net;
pub(super) mod research;
mod song;
pub(super) fn receive_song(d: &mut Doc, input: Input, pos: Pos2) {
    media::receive(d, input, pos);
}
mod study;
mod thumbnails;
#[cfg(test)]
pub(super) use media::matching_path;

pub(super) fn poll(d: &mut Doc, ui: &Ui) {
    song::draw_bar(d, ui);
    let s = &mut d.state.references;
    if let Some(clip) = s.net.poll(ui.ctx()) {
        // 入れる前から読んでいた並びは使わず、読み直す。
        s.listing = None;
        s.checked = f64::NEG_INFINITY;
        let mut s = std::mem::take(&mut d.state.references);
        use_shelf(d, &mut s, clip);
        d.state.references = s;
    } else if !s.busy() {
        s.net.putting = None;
    }
    if d.state.references.busy() && !d.previewing() && !d.painting && d.state.owner.is_none() {
        media::poll(d, ui)
    }
}
pub(super) fn tab() -> doc::Tab {
    doc::Tab::Extra("references".into())
}
pub(super) fn register(r: &mut Registry) {
    r.pane(tab(), "資料", side);
    for (id, name, run) in [
        (
            "references.folder",
            "フォルダから選ぶ",
            (|d: &mut Doc| media::pick(&mut d.state.references, 1)) as fn(&mut Doc),
        ),
        (
            "references.sequence",
            "連番画像を選ぶ",
            |d: &mut Doc| media::pick(&mut d.state.references, 2),
        ),
    ] {
        r.command(registry::Command {
            id,
            name,
            screen: Some("references"),
            key: None,
            run,
        });
    }
    r.screen("references", "資料一覧", full);
    r.command(registry::Command {
        id: "references.find",
        name: "資料を探す",
        screen: Some("references"),
        key: None,
        run: |d| d.state.references.search.focus = true,
    });
    r.command(registry::Command {
        id: "references.filter",
        name: "色・明るさ・好みで絞る",
        screen: Some("references"),
        key: None,
        run: |d| d.state.references.search.filter_requested = true,
    });
    macro_rules! action {
        ($id:literal,$name:literal,$run:expr) => {
            r.command(registry::Command {
                id: concat!("references.", $id),
                name: $name,
                screen: Some("references"),
                key: None,
                run: |d| ($run)(&mut d.state.references),
            });
        };
    }
    action!("words", "メモを書く", |s: &mut State| {
        s.writing = !s.writing;
        s.begin_words = s.writing;
    });
    action!("box", "四角で囲む", |s: &mut State| s.free = false);
    action!("free", "自由に囲む", |s: &mut State| s.free = true);
    action!("original", "元の絵", |s: &mut State| s.study.view(0));
    action!("gray", "白黒", |s: &mut State| s.study.view(1));
    action!("blur", "大きな形", |s: &mut State| s.study.view(2));
    action!("colors", "色だけ", |s: &mut State| s.study.view(3));
    action!("steps", "三段階", |s: &mut State| s.study.view(6));
    action!("mirror", "左右反転", |s: &mut State| s.study.view(7));
    action!("measure", "資料を測る", |s: &mut State| s
        .study
        .view(5));
    action!("all", "すべての資料に戻る", |s: &mut State| s
        .search =
        Default::default());
    action!("similar", "似た資料", |s: &mut State| {
        if let Some(id) = s.draft.source.or(s.current) {
            s.find_like(id, false);
        }
    });
    action!("opposite", "対照的な資料", |s: &mut State| {
        if let Some(id) = s.draft.source.or(s.current) {
            s.find_like(id, true);
        }
    });
    action!("solo", "資料だけ", |s: &mut State| s.compare = 0);
    action!("pair", "左右に並べる", |s: &mut State| s.compare = 1);
    action!("overlay", "作品に重ねる", |s: &mut State| s.compare =
        2);
    action!("reload", "資料棚を読み直す", |s: &mut State| {
        s.shelf = None;
        s.listing = None;
    });
    if storage::clips::can_choose_shelf() {
        action!("shelf", "資料棚の場所を選び直す", choose_shelf);
    }
    for kind in [
        incoming::Kind::Image,
        incoming::Kind::Video,
        incoming::Kind::Folder,
        incoming::Kind::Text,
    ] {
        for target in [Target::Pane(tab()), Target::Screen("references")] {
            r.receiver(Receiver {
                kind,
                target,
                run: media::receive,
            });
        }
    }
    r.command(registry::Command {
        id: "references.add",
        name: "資料を追加",
        screen: Some("references"),
        key: None,
        run: |d| {
            d.state.references.pending.push_back(thread::spawn(|| {
                Ok(rfd::FileDialog::new()
                    .pick_files()
                    .map_or(media::Loaded::None, media::Loaded::Paths))
            }))
        },
    });
    r.command(registry::Command {
        id: "references.rename",
        name: "資料の名前を変更",
        screen: Some("references"),
        key: Some(KeyboardShortcut::new(Modifiers::NONE, Key::F2)),
        run: |d| {
            let s = &mut d.state.references;
            if s.can_rename(d.editor.project())
                && let Some(id) = s.current
                && let Ok(i) = d.editor.project().item(id)
                && !storage::clips::missing(i)
            {
                s.rename = Some((id, text(i, "name").to_owned(), true));
            }
        },
    });
    r.command(registry::Command {
        id: "references.toggle",
        name: "資料を開く・閉じる",
        screen: None,
        key: Some(KeyboardShortcut::new(Modifiers::NONE, Key::Num2)),
        run: toggle,
    });
}
impl State {
    pub(super) fn can_rename(&self, p: &Project) -> bool {
        self.reading.is_none()
            && !self.net.viewing()
            && self.rename.is_none()
            && !self.search.comparing()
            && self
                .current
                .is_some_and(|id| p.item(id).is_ok_and(|i| !storage::clips::missing(i)))
    }
    fn visibility(&mut self, id: String, show: bool) {
        self.pending.push_back(media::visibility(id, show));
    }
}
const HIDE: &str = "棚から隠す";
const RESTORE: &str = "棚に戻す";
pub(super) fn available(d: &Doc, id: &str) -> bool {
    let s = &d.state.references;
    match id {
        "references.similar" | "references.opposite" => {
            s.draft.source.is_some() || s.current.is_some() && s.frame.is_some()
        }
        "references.words"
        | "references.box"
        | "references.free"
        | "references.original"
        | "references.gray"
        | "references.blur"
        | "references.colors"
        | "references.steps"
        | "references.mirror"
        | "references.measure"
        | "references.solo"
        | "references.pair"
        | "references.overlay" => {
            s.reading.is_none()
                && !s.net.viewing()
                && s.frame.is_some()
                && s.current.is_some_and(|id| {
                    d.editor
                        .project()
                        .item(id)
                        .is_ok_and(|i| !storage::clips::missing(i))
                })
        }
        _ => true,
    }
}
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    if d.screen_id() != "references" {
        return;
    }
    let s = &d.state.references;
    find::search_choices(out);
    if let Some(Ok(list)) = &s.shelf {
        for item in list.items.iter().filter(|item| {
            s.reading
                .as_ref()
                .is_some_and(|reading| reading.id == item.id)
        }) {
            let title = item
                .title
                .as_deref()
                .filter(|v| !v.is_empty())
                .unwrap_or("名前のない資料");
            let show = item.removed;
            let id = item.id.clone();
            out.run(
                &format!("{}　{}", if show { RESTORE } else { HIDE }, title),
                "資料 shelf",
                move |d| d.state.references.visibility(id, show),
            );
        }
    }
    if s.reading.is_none() && !s.net.viewing() && s.current.is_some() && s.frame.is_some() {
        if let Some(i) = s.current.and_then(|id| d.editor.project().item(id).ok()) {
            if storage::clips::missing(i) {
                return;
            }
            board::search_choices(s, i, out);
            if let Some(color) = s.draft.color {
                out.selected("描画色に", "資料 色", move |d| {
                    board::drawing_color(d, color)
                });
                if d.editor.project().items(K::Material).next().is_some() {
                    out.edit("材質の色に", "資料 色", move |d, ui, _| {
                        board::swatch(d, ui, color)
                    });
                }
            }
            let id = i.id;
            out.edit(
                "資料の情報",
                "出所と今回の使い方 作品名 作者 版 好み 見やすさ",
                move |d, ui, _| {
                    with_reference(d, id, |d, _, i| source(d, i, ui));
                },
            );
            if s.unfinished.get(&id).is_some_and(|v| !v.is_empty()) {
                out.selected("書きかけに戻る", "資料 記録", move |d| {
                    d.state.references.resume(d.editor.project(), id)
                });
            }
            if s.composing.is_none() && s.drag.is_none() {
                if let Some(note) = s
                    .draft
                    .source
                    .and_then(|id| d.editor.project().item(id).ok())
                    .filter(|n| n.link("reference") == Some(id))
                {
                    let target = note.id;
                    out.selected(link_label(s, target), "資料 記録", move |d| {
                        toggle_link(&mut d.state.references, target)
                    });
                    if let Some(first) = s
                        .link
                        .filter(|first| *first != target)
                        .and_then(|id| d.editor.project().item(id).ok())
                    {
                        let first = first.clone();
                        out.selected("ここへ", "資料 記録 つなぐ", move |d| {
                            with_reference(d, id, |d, s, _| connect_notes(d, s, &first, target))
                        });
                    }
                    let note = note.clone();
                    out.selected("記録を削除", "資料", move |d| {
                        with_reference(d, id, |d, s, _| remove_note(d, s, &note))
                    });
                }
                if let Some(label) = board::record_label(d, s) {
                    out.selected(label, "資料 記録 ここを残す", move |d| {
                        with_reference(d, id, board::record_note);
                    });
                }
                out.edit(
                    "記録の言葉",
                    "資料 メモを書く メモ",
                    move |d, ui, _| {
                        with_reference(d, id, |d, s, i| {
                            s.writing = true;
                            notes(d, s, i, ui)
                        });
                    },
                );
                for (j, label) in CATEGORIES.iter().enumerate() {
                    out.selected(&format!("記録の分類　{label}"), "資料", move |d| {
                        with_reference(d, id, |d, s, i| {
                            if s.draft.category != j {
                                s.draft.category = j;
                                if s.draft.source.is_some() {
                                    save(d, s, i, false);
                                }
                            }
                        });
                    });
                }
                if !s.draft.points.is_empty() {
                    out.selected("囲みを外す", "資料 範囲", move |d| {
                        with_reference(d, id, |d, s, i| {
                            clear_outline(s);
                            save(d, s, i, false);
                        })
                    });
                }
            }
        }
        study::search_choices(s, out);
    }
}
fn with_reference(d: &mut Doc, id: theo_core::Id, run: impl FnOnce(&mut Doc, &mut State, &Item)) {
    if d.state.references.current != Some(id) {
        return;
    }
    let Ok(item) = d.editor.project().item(id).cloned() else {
        return;
    };
    let mut state = std::mem::take(&mut d.state.references);
    run(d, &mut state, &item);
    d.state.references = state;
}
fn clear_outline(s: &mut State) {
    s.draft.points.clear();
    s.draft.color = None;
}
pub(super) fn escape(d: &mut Doc) {
    let s = &mut d.state.references;
    if s.song.cancel_drag() {
        return;
    }
    if s.rename.is_some() || s.moving.is_some() {
        s.rename = None;
        s.moving = None;
        return;
    }
    if let Some(a) = s.drag.take() {
        d.state.references.draft = a
    } else {
        toggle(d)
    }
}
fn toggle(d: &mut Doc) {
    d.visit(if d.screen_id() == "references" {
        "canvas"
    } else {
        "references"
    });
}
impl State {
    pub(super) fn preview_pixels(&self, p: &Project) -> Option<&std::sync::Arc<image::RgbaImage>> {
        (self.reading.is_none() && !self.net.viewing()).then_some(())?;
        p.item(self.current?).ok()?;
        let frame = self.frame.as_ref()?;
        (self.request.is_none() && frame.time == self.at && !self.play).then_some(&frame.pixels)
    }

    pub(super) fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
    }
    pub(super) fn leave(&mut self) {
        self.cancel_composition();
        self.song.cancel_drag();
        self.rename = None;
        self.moving = None;
        self.play = false;
        self.study.cancel();
    }
}
#[derive(Default)]
pub(super) struct State {
    song: song::Listening,
    background: Option<song::Background>,
    opening: Option<std::time::Instant>,
    /// 落とした物を読めるか、まだ調べている。
    checking: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// 右の欄で曲を開いている最後のコマ。
    beside: Option<u64>,
    song_lengths: std::collections::BTreeMap<String, f64>,
    shelf_drafts: std::collections::BTreeMap<String, Draft>,
    rename: Option<(KeyId, String, bool)>,
    moving: Option<KeyId>,
    column_width: f32,
    thumbs: thumbnails::Thumbnails,
    shelf: Option<std::io::Result<storage::clips::Listing>>,
    choosing: Option<thread::JoinHandle<std::io::Result<bool>>>,
    listing: Option<thread::JoinHandle<std::io::Result<external::Catalog>>>,
    other: external::Entries,
    /// 棚の物を、作者やメモの言葉でも探すための文。
    texts: external::Texts,
    reading: Option<external::Reading>,
    net: net::Net,
    checked: f64,
    study: study::Study,
    opacity: Option<u8>,
    hide_overlay: bool,
    composing: Option<String>,
    typing: Option<(KeyId, u64)>,
    word_session: u64,
    #[cfg(test)]
    pub(super) picture_rect: Option<Rect>,
    pub(super) side_rect: Option<Rect>,
    retry_note: bool,
    failed_notes: std::collections::BTreeSet<KeyId>,
    current: Option<KeyId>,
    queue: VecDeque<PathBuf>,
    video: Option<media::Player>,
    drafts: std::collections::BTreeMap<KeyId, (Draft, bool, f64)>,
    unfinished: std::collections::BTreeMap<KeyId, Vec<(Draft, bool, f64)>>,
    search: find::Search,
    draft: Draft,
    link: Option<KeyId>,
    free: bool,
    writing: bool,
    /// メモの欄を開いた時、そのまま書き始められるようにする。
    begin_words: bool,
    zoom: f32,
    pan: Vec2,
    compare: usize,
    play: bool,
    at: f64,
    frame: Option<media::Picture>,
    request: Option<media::Request>,
    step: i8,
    pending: VecDeque<media::Job>,
    imports: Vec<media::Progress>,
    #[cfg(test)]
    pub(super) posed_notice: Option<String>,
    message: String,
    drag: Option<Draft>,
    last: f64,
}
#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
struct Draft {
    source: Option<KeyId>,
    points: Vec<[f64; 2]>,
    color: Option<[f64; 4]>,
    memo: String,
    category: usize,
    song_category: Option<usize>,
    start: Option<f64>,
    end: Option<f64>,
}

fn text<'a>(i: &'a Item, k: &str) -> &'a str {
    match i.values.get(k) {
        Some(V::Text(t) | V::Choice(t)) => t,
        _ => "",
    }
}
fn list(i: &Item, k: &str) -> Vec<KeyId> {
    match i.values.get(k) {
        Some(V::List(v)) => v.clone(),
        _ => vec![],
    }
}
fn order(i: &Item) -> i64 {
    match i.values.get("order") {
        Some(V::Int(n)) => *n,
        _ => i.id.1 as i64,
    }
}
fn refs(d: &Doc) -> Vec<Item> {
    let mut v: Vec<_> = d
        .editor
        .project()
        .items(K::Reference)
        .filter(|i| !storage::clips::song::hidden(i))
        .cloned()
        .collect();
    v.sort_by_key(order);
    v
}
impl State {
    pub(super) fn busy(&self) -> bool {
        !self.pending.is_empty() || !self.queue.is_empty()
    }
    pub(super) fn cancel_imports(&mut self) {
        for job in self.imports.drain(..) {
            job.cancel()
        }
        self.pending.clear();
        self.queue.clear();
    }
    pub(super) fn after_history(&mut self, project: &Project) {
        self.typing = None;
        self.word_session += 1;
        for (key, (draft, free, _)) in &mut self.drafts {
            if self.failed_notes.contains(key) {
                continue;
            }
            if let Some(id) = draft.source {
                if let Ok(note) = project.item(id) {
                    *draft = Draft::from_note(note);
                    *free = text(note, "shape") == "freehand";
                } else {
                    *draft = Draft::default();
                }
            }
        }
        if self.retry_note || self.song_open() {
            return;
        }
        self.cancel_composition();
        if let Some(id) = self.draft.source {
            if let Ok(note) = project.item(id) {
                self.draft = Draft::from_note(note);
                self.free = text(note, "shape") == "freehand";
            } else {
                self.draft = Draft::default();
            }
        }
    }
    pub(super) fn save_drafts(&self, layout: &mut serde_json::Value) {
        let mut drafts = self.drafts.clone();
        if let Some(id) = self.current {
            let mut draft = self.draft.clone();
            if let Some(words) = &self.composing {
                draft.memo.clone_from(words);
            }
            drafts.insert(id, (draft, self.free, self.at));
        }
        drafts.retain(|_, (draft, _, _)| *draft != Draft::default());
        if !drafts.is_empty() || !self.unfinished.is_empty() || !self.shelf_drafts.is_empty() {
            layout["referenceDrafts"] = serde_json::json!((
                drafts,
                &self.unfinished,
                &self.shelf_drafts,
                &self.failed_notes
            ));
        }
    }
    pub(super) fn load_drafts(&mut self, layout: &serde_json::Value) {
        if let Ok(saved) = serde_json::from_value(layout["referenceDrafts"].clone()) {
            (
                self.drafts,
                self.unfinished,
                self.shelf_drafts,
                self.failed_notes,
            ) = saved;
        }
    }
    fn cancel_composition(&mut self) {
        if let Some(memo) = self.composing.take() {
            self.draft.memo = memo;
        }
    }
    fn select(&mut self, id: KeyId) {
        self.cancel_composition();
        self.typing = None;
        if self.current != Some(id) || self.reading.is_some() {
            self.put_aside();
        }
        self.reading = None;
        self.net.close();
        if let Some(key) = self.current {
            self.drafts
                .insert(key, (std::mem::take(&mut self.draft), self.free, self.at));
        }
        self.current = Some(id);
        self.resume_selected_song(id);
        self.study = Default::default();
        self.message.clear();
        self.video = None;
        self.request = None;
        self.play = false;
        self.at = 0.;
        self.step = 0;
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
        (self.draft, self.free, self.at) = self.drafts.remove(&id).unwrap_or_default();
        self.retry_note = self.failed_notes.contains(&id);
        self.writing = self.draft != Draft::default();
        self.frame = None;
        self.drag = None;
    }
    fn recall(&mut self, p: &Project, n: &Item) {
        let Some(id) = n.link("reference") else {
            return;
        };
        self.select(id);
        self.keep_draft(p, id);
        self.word_session += 1;
        self.draft = Draft::from_note(n);
        if p.item(id)
            .is_ok_and(|i| storage::clips::song::clip(i).is_some())
        {
            self.song.recall(&self.draft);
        }
        self.writing = true;
        self.at = self.draft.start.unwrap_or_default();
        self.free = text(n, "shape") == "freehand";
    }
    /// 開いている絵は、残した瞬間と囲みの中を見て探す。
    fn find_like(&mut self, id: KeyId, opposite: bool) {
        let look = self.frame.as_ref().and_then(|f| {
            let (w, h) = f.pixels.dimensions();
            let mut area = Rect::NOTHING;
            for &[x, y] in &self.draft.points {
                area.extend_with(pos2(x as f32 * w as f32, y as f32 * h as f32));
            }
            let all = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32));
            let area = if area.is_positive() {
                area.intersect(all)
            } else {
                all
            };
            let step = (area.area() / 20000.).sqrt().max(1.);
            let pixels = (0..(area.height() / step) as u32)
                .flat_map(|y| (0..(area.width() / step) as u32).map(move |x| (x as f32, y as f32)));
            find::Look::read(pixels.map(|(x, y)| {
                let x = (area.left() + x * step) as u32;
                let y = (area.top() + y * step) as u32;
                f.pixels.get_pixel(x.min(w - 1), y.min(h - 1)).0
            }))
        });
        self.search.start(id, opposite, look);
    }
    fn keep_draft(&mut self, p: &Project, id: KeyId) {
        if self.draft == Draft::default() {
            return;
        }
        if let Some(original) = self.draft.source.and_then(|key| p.item(key).ok())
            && self.draft == Draft::from_note(original)
            && self.free == (text(original, "shape") == "freehand")
        {
            return;
        }
        self.unfinished.entry(id).or_default().push((
            std::mem::take(&mut self.draft),
            self.free,
            self.at,
        ));
    }
    fn resume(&mut self, p: &Project, id: KeyId) {
        if let Some(saved) = self.unfinished.get_mut(&id).and_then(Vec::pop) {
            self.select(id);
            self.keep_draft(p, id);
            (self.draft, self.free, self.at) = saved;
            self.writing = true;
        }
    }
}
impl Draft {
    fn from_note(n: &Item) -> Self {
        let mut draft = Self {
            source: Some(n.id),
            ..Self::default()
        };
        if let Some(V::Points(v)) = n.values.get("region") {
            draft.points = v.clone()
        }
        if let Some(V::Color(v)) = n.values.get("color") {
            draft.color = Some(*v)
        }
        if let Some(V::Time(t)) = n.values.get("start") {
            draft.start = Some(t.seconds())
        }
        if let Some(V::Time(t)) = n.values.get("end") {
            draft.end = Some(t.seconds())
        }
        draft.category = CATEGORIES
            .iter()
            .position(|v| *v == text(n, "category"))
            .unwrap_or(7);
        draft.song_category = CATEGORIES.iter().position(|v| *v == text(n, "category"));
        draft.memo = text(n, "memo").into();
        draft
    }
}
pub(super) fn has_preview(d: &Doc) -> bool {
    let s = &d.state.references;
    // 曲には見せる絵が無い。離れても下の帯で聴ける。
    s.reading.is_some()
        || s.net.viewing()
        || d.editor
            .project()
            .items(K::Reference)
            .filter(|i| !storage::clips::song::hidden(i))
            .min_by_key(|i| (Some(i.id) != s.current, order(i)))
            .is_some_and(|i| storage::clips::song::clip(i).is_none())
}

impl State {
    /// 取り込めたら、または待たせる時は、右の欄を開く。
    pub(super) fn open_beside(&mut self) {
        self.opening = Some(std::time::Instant::now());
    }
    /// 右の欄で曲を聴ける状態か。
    pub(super) fn song_beside(&self, p: &Project) -> bool {
        self.reading.is_none()
            && !self.net.viewing()
            && self
                .current
                .and_then(|id| p.item(id).ok())
                .is_some_and(|i| storage::clips::song::clip(i).is_some())
    }
}
pub(super) fn floating(d: &mut Doc, ui: &mut Ui, area: Rect) {
    let mut s = std::mem::take(&mut d.state.references);
    preview(d, &mut s, ui, area);
    d.state.references = s;
}

fn preview(d: &Doc, s: &mut State, ui: &mut Ui, area: Rect) {
    let items = d
        .editor
        .project()
        .items(K::Reference)
        .filter(|i| !storage::clips::song::hidden(i));
    if s.net.viewing()
        && let Some(texture) = s.net.shown()
    {
        draw_preview(s, ui, area, &texture);
        return;
    }
    let title = if let Some(title) = s.net.title() {
        title
    } else if let Some(reading) = &s.reading {
        reading.title()
    } else if let Some(i) = items.min_by_key(|i| (Some(i.id) != s.current, order(i))) {
        if Some(i.id) != s.current {
            s.select(i.id);
        }
        s.play = false;
        if storage::clips::song::clip(i).is_none() && text(i, "type") != "web" {
            media::update(d, s, i, ui);
            if let Some(pic) = &s.frame {
                let texture = pic.texture.clone();
                draw_preview(s, ui, area, &texture);
                return;
            }
        }
        text(i, "name")
    } else {
        return;
    };
    s.side_rect = Some(area.intersect(ui.clip_rect()));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::centered_and_justified(Direction::LeftToRight)),
        |ui| {
            ui.add(Label::new(title).truncate().sense(Sense::hover()));
        },
    );
}

fn draw_preview(s: &mut State, ui: &Ui, area: Rect, texture: &TextureHandle) {
    let size = texture.resolution_vec2();
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let rect = Rect::from_center_size(area.center(), size * scale);
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    s.side_rect = Some(rect.intersect(ui.clip_rect()));
}

fn side(d: &mut Doc, ui: &mut Ui) {
    let has_preview = has_preview(d);
    let mut s = std::mem::take(&mut d.state.references);
    Frame::new().inner_margin(6).show(ui, |ui| {
        let song = s
            .current
            .filter(|_| s.reading.is_none() && !s.net.viewing())
            .and_then(|id| d.editor.project().item(id).ok())
            .filter(|i| storage::clips::song::clip(i).is_some())
            .cloned();
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 24.),
            Layout::right_to_left(Align::Center),
            |ui| {
                if ui.button("大きく見る").clicked() {
                    d.visit("references")
                }
                let name = song.as_ref().map(|i| text(i, "name")).or(s.net.title());
                if let Some(name) = name {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(RichText::new(name).strong()).truncate())
                    });
                } else {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        media::add(d, &mut s, ui)
                    });
                }
            },
        );
        if let Some(item) = song {
            // 曲の操作と言葉を先に見せ、残りの高さを一覧に使う。
            let high = (ui.available_height() - 64.).max(96.);
            ui.allocate_ui(vec2(ui.available_width(), high), |ui| {
                song::show(d, &mut s, Some(&item), ui)
            });
            s.beside = Some(ui.ctx().cumulative_frame_nr());
            ui.separator();
            media::add(d, &mut s, ui);
        } else if has_preview {
            let (area, hit) = ui.allocate_exact_size(
                vec2(
                    ui.available_width(),
                    (ui.available_height() - 36.)
                        .clamp(36., if s.net.viewing() { 96. } else { 124. }),
                ),
                Sense::click(),
            );
            preview(d, &mut s, ui, area);
            if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                d.visit("references");
            }
            net::card(d, &mut s, ui, false);
        }
        ScrollArea::vertical().show(ui, |ui| {
            library(d, &mut s, ui, false, true);
        });
    });
    d.state.references = s;
}
fn full(d: &mut Doc, ui: &mut Ui) {
    let mut s = std::mem::take(&mut d.state.references);

    Frame::new().inner_margin(8).show(ui, |ui| {
        let width = ui.available_width();
        if width <= 650. && !s.message.is_empty() {
            ui.label(&s.message);
        }
        if s.link.is_some() && !s.song_open() {
            ui.strong("つなぎ先");
        }
        if width > 650. {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(
                        s.column_width.clamp(244., width * 0.46),
                        ui.available_height(),
                    ),
                    Layout::top_down(Align::Min),
                    |ui| library(d, &mut s, ui, true, true),
                );
                let divider = ui.separator();
                let grip = ui
                    .interact(
                        divider.rect.expand2(vec2(3., 0.)),
                        divider.id.with("width"),
                        Sense::drag(),
                    )
                    .on_hover_cursor(CursorIcon::ResizeHorizontal);
                grip.widget_info(|| WidgetInfo::labeled(Role::Button, true, "資料欄の幅"));
                if grip.dragged() {
                    s.column_width = (s.column_width.clamp(244., width * 0.46)
                        + grip.drag_delta().x)
                        .clamp(244., width * 0.46);
                }
                ui.vertical(|ui| detail(d, &mut s, ui));
            });
        } else {
            media::add(d, &mut s, ui);
            CollapsingHeader::new("資料と記録を探す")
                .open(
                    (s.rename.is_some() || s.search.focus || s.search.filter_requested)
                        .then_some(true),
                )
                .show(ui, |ui| library(d, &mut s, ui, true, false));
            detail(d, &mut s, ui);
        }
    });
    // 表示中は実際の再生と計測の状態を s に移している。
    if d.screen_id() != "references" {
        s.leave();
    }
    d.state.references = s;
}
fn detail(d: &mut Doc, s: &mut State, ui: &mut Ui) {
    if s.net.viewing() {
        net::detail(d, s, ui);
        return;
    }
    if net::showing(s) {
        net::grid(s, ui);
        return;
    }
    if s.reading.as_mut().is_some_and(|r| !r.visible(ui)) {
        return;
    }
    if s.reading.is_some() {
        if s.song.previewing() {
            song::show(d, s, None, ui);
        } else if let Some(reading) = &mut s.reading {
            let link = reading.link().cloned();
            let cover = link.and_then(|l| s.net.large(l.cover.as_deref(), &l.url));
            if reading.show(ui, cover) {
                let clip = reading.id.clone();
                use_shelf(d, s, clip);
            }
        }
        return;
    }
    let items = refs(d);
    let Some(i) = items
        .iter()
        .find(|i| Some(i.id) == s.current)
        .or(items.first())
    else {
        s.put_aside();

        return;
    };
    if Some(i.id) != s.current {
        s.select(i.id)
    }
    if storage::clips::song::clip(i).is_some() {
        song::show(d, s, Some(i), ui);
        return;
    }
    if storage::clips::missing(i) {
        ui.label("この資料はこのパソコンにありません");

        return;
    }
    ScrollArea::vertical().id_salt("detail").show(ui, |ui| {
        if text(i, "type") == "web" {
            let link = storage::clips::clip_id(d.editor.project(), i)
                .and_then(|id| s.other.get(&id)?.link.clone());
            let cover = link.and_then(|l| s.net.large(l.cover.as_deref(), &l.url));
            if let Some(texture) = cover {
                net::draw(ui, &texture);
            }
            research::detail(ui, i);
            return;
        }
        if s.unfinished.get(&i.id).is_some_and(|v| !v.is_empty())
            && ui.button("書きかけに戻る").clicked()
        {
            s.resume(d.editor.project(), i.id);
        }
        let notice = storage::clips::frame_notice(d.editor.project(), i);
        #[cfg(test)]
        let notice = notice.or_else(|| s.posed_notice.clone());
        if let Some(message) = notice {
            ScrollArea::vertical()
                .id_salt("missing-frames")
                .max_height(64.)
                .show(ui, |ui| {
                    ui.add(Label::new(message).wrap());
                });
        }
        let show_notes = s.writing
            || s.study.showing_results()
            || d.editor
                .project()
                .items(K::Note)
                .any(|n| n.link("reference") == Some(i.id));
        if !show_notes {
            board::show(d, s, i, ui, false);
        } else if ui.available_width() >= 610. {
            ui.horizontal_top(|ui| {
                let size = vec2(ui.available_width() - 262., ui.available_height());
                ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                    board::show(d, s, i, ui, false)
                });
                ui.separator();
                ui.vertical(|ui| notes(d, s, i, ui));
            });
        } else {
            board::show(d, s, i, ui, true);
            notes(d, s, i, ui);
        }
    });
}
fn notes(d: &mut Doc, s: &mut State, i: &Item, ui: &mut Ui) {
    ui.vertical(|ui| {
        if !s.writing {
            s.typing = None;
            s.cancel_composition();
            study::results(d, s, ui);
            return;
        }
        let before = (
            s.composing.clone().unwrap_or_else(|| s.draft.memo.clone()),
            s.draft.category,
            s.draft.points.len(),
        );
        ui.horizontal_wrapped(|ui| {
            for (j, c) in CATEGORIES.iter().enumerate() {
                ui.choose(&mut s.draft.category, j, *c);
            }
        });
        ScrollArea::vertical()
            .id_salt(("memo", i.id))
            .max_height(74.)
            .show(ui, |ui| {
                let field = ui.add(
                    TextEdit::multiline(&mut s.draft.memo)
                        .id_salt(("words", i.id, s.word_session))
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("言葉（任意）"),
                );
                if std::mem::take(&mut s.begin_words) {
                    field.request_focus();
                }
                #[cfg(feature = "replay")]
                crate::ui::replay::field("資料の言葉", &field, &s.draft.memo);
                if field.has_focus() || field.lost_focus() {
                    let ime = ui.input(|input| {
                        input.events.iter().rev().find_map(|e| match e {
                            Event::Ime(ImeEvent::Preedit { text, .. }) => {
                                Some(Some(text.is_empty()))
                            }
                            Event::Ime(ImeEvent::Commit(_)) => Some(None),
                            _ => None,
                        })
                    });
                    match ime {
                        Some(Some(true)) => s.cancel_composition(),
                        Some(Some(false)) => {
                            s.composing.get_or_insert_with(|| before.0.clone());
                        }
                        Some(None) => s.composing = None,
                        None => (),
                    }
                    // 組み立て中の文字を別の記録に持ち越さない。

                    if field.lost_focus() {
                        s.cancel_composition();
                    }
                }
                if !field.has_focus() {
                    s.typing = None;
                }
            });
        ui.horizontal_wrapped(|ui| {
            if !s.draft.points.is_empty() && ui.button("囲みを外す").clicked() {
                clear_outline(s);
            }
            if let Some(color) = s.draft.color {
                board::swatch(d, ui, color)
            }
        });
        if s.composing.is_none() && s.drag.is_none() {
            if before.2 != s.draft.points.len()
                || (before.1 != s.draft.category && s.draft.source.is_some())
            {
                save(d, s, i, false);
            } else if before.0 != s.draft.memo {
                if let Some(id) = s.draft.source
                    && d.editor
                        .project()
                        .item(id)
                        .is_ok_and(|n| n.link("reference") == Some(i.id))
                {
                    let continuing = s.typing == Some((id, d.revision));
                    match d.editor.write_note(id, s.draft.memo.clone(), continuing) {
                        Ok(()) => {
                            d.changed();
                            s.typing = Some((id, d.revision));
                            s.study.note_changed(d.revision);
                            s.retry_note = false;
                            s.failed_notes.remove(&i.id);
                        }
                        Err(error) => {
                            d.error = error.into();
                            s.retry_note = true;
                            s.failed_notes.insert(i.id);
                        }
                    }
                } else {
                    save(d, s, i, false);
                    s.typing = s.draft.source.map(|id| (id, d.revision));
                }
            }
        }
        study::results(d, s, ui);
    });
    related(ui, s, s.draft.source.unwrap_or(i.id));
}
fn related(ui: &mut Ui, s: &mut State, id: KeyId) {
    ui.horizontal_wrapped(|ui| {
        for (label, opposite) in [("似た資料", false), ("対照的な資料", true)] {
            let button = ui.button(label);
            #[cfg(feature = "replay")]
            replay::mark(label, &button);
            if button.clicked() {
                s.find_like(id, opposite);
            }
        }
    });
}
fn source(d: &mut Doc, i: &Item, ui: &mut Ui) {
    ui.collapsing("出所と今回の使い方", |ui| {
        for (k, label) in [
            ("name", "作品名"),
            ("source", "出所"),
            ("author", "作者"),
            ("version", "版"),
            ("preference", "好み"),
            ("fit", "今回使うか"),
            ("readability", "見やすさ"),
        ] {
            edit(d, ui, i, k, label);
            if k == "preference" {
                ui.horizontal_wrapped(|ui| {
                    for value in ["好き", "苦手"] {
                        if ui.choice(text(i, k) == value, value).clicked() && text(i, k) != value {
                            d.apply_ops(vec![Op::Set(i.id.at(k), V::Text(value.into()))]);
                        }
                    }
                });
            }
        }
    });
}
fn edit(d: &mut Doc, ui: &mut Ui, i: &Item, k: &str, label: &str) {
    ui.horizontal(|ui| {
        let caption = ui.label(label);
        let mut v = text(i, k).to_owned();
        if ui
            .add(
                TextEdit::singleline(&mut v)
                    .id_salt((i.id, k))
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(caption.id)
            .changed()
        {
            d.apply_ops(vec![Op::Set(i.id.at(k), V::Text(v))])
        }
    });
}
fn replace_fields(ops: &mut Vec<Op>, old: &Item, new: Item, optional: &[&str]) {
    for &key in optional {
        if old.values.contains_key(key) && !new.values.contains_key(key) {
            ops.push(Op::Clear(old.id.at(key)))
        }
    }
    for (key, value) in new.values {
        if old.values.get(&key) != Some(&value) {
            ops.push(Op::Set(old.id.at(&key), value))
        }
    }
}
fn save(d: &mut Doc, s: &mut State, i: &Item, measured: bool) {
    s.typing = None;
    let a = &s.draft;
    let original = a
        .source
        .filter(|_| s.link.is_none())
        .and_then(|id| d.editor.project().item(id).ok())
        .filter(|n| n.link("reference") == Some(i.id));
    let id = original.map_or_else(|| d.editor.project().next_id(K::Note), |n| n.id);
    let mut n = Item::new(id, None)
        .with("reference", V::Ref(Some(i.id)))
        .with("version", V::Text(text(i, "version").into()))
        .with("category", V::Text(CATEGORIES[a.category].into()))
        .with("memo", V::Text(a.memo.clone()))
        .with(
            "shape",
            V::Choice(if s.free { "freehand" } else { "rectangle" }.into()),
        )
        .with("region", V::Points(a.points.clone()));
    if let Some(c) = a.color {
        n = n.with("color", V::Color(c))
    }
    if text(i, "type") != "image" {
        let t = s.frame.as_ref().map_or(s.at, |f| f.time);
        let x = a.start.unwrap_or(t);
        let y = a.end.unwrap_or(t);
        n = n
            .with("start", V::Time(x.min(y).into()))
            .with("end", V::Time(x.max(y).into()));
    }
    let mut ops = vec![];
    if let Some(old) = original {
        replace_fields(&mut ops, old, n, &["color"]);
    } else {
        ops.push(Op::Create(n));
    }
    if measured
        && let Some(Op::Create(measured)) = s.study.measurement(d.editor.project(), i, id, a)
    {
        if let Some(old) =
            d.editor.project().items(K::Measurement).find(|m| {
                m.link("note") == Some(id) && text(m, "method") == text(&measured, "method")
            })
        {
            replace_fields(
                &mut ops,
                old,
                measured,
                &["start", "end", "shape", "region"],
            );
        } else {
            ops.push(Op::Create(measured));
        }
    }
    if let Some(old) = s.link.and_then(|k| d.editor.project().item(k).ok()) {
        let mut v = list(old, "related");
        v.push(id);
        ops.push(Op::Set(old.id.at("related"), V::List(v)));
    }
    if !ops.is_empty() {
        let revision = d.editor.project().revision;
        d.apply_ops(ops);
        if d.editor.project().revision == revision {
            s.retry_note = true;
            s.failed_notes.insert(i.id);
            return;
        }
    }
    if let Ok(saved) = d.editor.project().item(id) {
        s.draft = Draft::from_note(saved);
        s.retry_note = false;
        s.failed_notes.remove(&i.id);
        s.link = None;
        s.study.note_changed(d.revision);
    }
}
fn library(d: &mut Doc, s: &mut State, ui: &mut Ui, expanded: bool, add: bool) {
    s.thumbs.compact = !add;
    s.thumbs.poll(ui);
    refresh_shelf(s, ui);
    if expanded {
        ui.spacing_mut().item_spacing.y = 8.;
        ui.spacing_mut().button_padding = vec2(7., 5.);
    }
    // 横の列では、上の段に置いてある。
    if add && expanded {
        media::add(d, s, ui)
    }
    if add && !s.message.is_empty() {
        ui.label(&s.message);
    }
    if s.busy() {
        ui.label("取り込み中…");
    }
    let items = refs(d);

    let p = d.editor.project();
    let shelf = s.shelf.as_ref().and_then(|v| v.as_ref().ok());
    s.search.tools(ui, shelf);
    s.search.words(ui);
    net::bar(s, ui);
    let gap = ui.spacing().item_spacing.y;
    let three_rows = 3. * thumbnails::row_height(ui.available_width(), !add) + 2. * gap;
    // 狭い窓では一覧の下に道具と絵も並ぶ。長い条件だけを欄内で送る。
    let list_height = if s.search.comparing() { 260. } else { 216. };
    let reserved = if add {
        three_rows
    } else {
        list_height + three_rows
    };
    let filters = ScrollArea::vertical()
        .id_salt("reference-filters")
        .max_height((ui.available_height() - reserved - gap).max(0.))
        .show(ui, |ui| s.search.controls(ui, p));
    if let Some(id) = filters.inner
        && let Ok(n) = p.item(id)
    {
        if n.id.0 == K::Reference {
            s.select(n.id);
        } else {
            s.recall(p, n);
        }
        d.visit("references");
    }
    let mut list = ScrollArea::vertical()
        .id_salt("shelf")
        .min_scrolled_height(three_rows);
    if !add {
        list = list.max_height(list_height);
    }
    let list = list.show(ui, |ui| library_rows(d, s, ui, expanded, &items));
    if !expanded {
        s.net.touched |= list.state.clamped_offset().y > 1.;
    }
}

fn library_rows(d: &mut Doc, s: &mut State, ui: &mut Ui, expanded: bool, items: &[Item]) {
    super::calculations::rows(d, ui, |name| s.search.shelf_match(name, false));
    let p = d.editor.project();
    let notes: Vec<_> = p
        .items(K::Note)
        .filter(|i| !storage::clips::song::hidden(i))
        .cloned()
        .collect();

    let mut groups = std::collections::BTreeMap::new();
    let mut measurements = std::collections::BTreeMap::new();
    for m in p.items(K::Measurement) {
        if let Some(id) = m.link("note")
            && let Some(V::Number(value)) = m.values.get("result")
        {
            measurements
                .entry(id)
                .or_insert_with(Vec::new)
                .push(format!(
                    "{}　{value:.2} {}",
                    text(m, "method"),
                    text(m, "unit")
                ));
        }
    }
    for (n, reason) in s.search.results(p, &notes) {
        if let Some(id) = n.link("reference") {
            groups.entry(id).or_insert_with(Vec::new).push((n, reason));
        }
    }
    let mut by_reference = std::collections::BTreeMap::new();
    for note in &notes {
        if let Some(id) = note.link("reference") {
            by_reference.entry(id).or_insert_with(Vec::new).push(note);
        }
    }
    let visible_clips: std::collections::BTreeMap<_, _> = s
        .shelf
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .into_iter()
        .flat_map(|list| &list.items)
        .filter(|item| !item.removed)
        .map(|item| (item.id.clone(), item.tool.as_deref().map(external::short)))
        .collect();
    let mut shown = std::collections::BTreeSet::new();
    let mut above = std::collections::BTreeSet::new();
    let mut found = false;
    let mut rows = Vec::new();
    let mut name_visible = false;
    let mut ranked: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(idx, i)| {
            let file = i.link("asset").and_then(|k| p.asset_file(k).ok());
            let look = file.and_then(|f| s.thumbs.looks.get(f.sha256()));
            let near = look.and_then(|look| s.search.look(p, i, look));
            let bare = look.is_some() && s.search.matches(i, None, look);
            if s.search.needs_looks()
                && look.is_none()
                && let Some(f) = file.filter(|f| !f.path().as_os_str().is_empty())
            {
                s.thumbs
                    .request(f.sha256(), thumbnails::Source::File(f.path()), ui);
            }
            (idx, i, near, bare)
        })
        .collect();
    if s.search.comparing() {
        // 記録どうしの一致を先に、その後を絵の近い順にする。
        let score = |i: &Item, near: &Option<(f32, String)>| {
            f32::from(groups.contains_key(&i.id)) * 10. + near.as_ref().map_or(0., |n| n.0)
        };
        ranked.sort_by(|a, b| score(b.1, &b.2).total_cmp(&score(a.1, &a.2)));
    }
    let queries = s.search.queries(&s.net);
    for (idx, i, near, bare) in ranked {
        let clip = storage::clips::clip_id(d.editor.project(), i);
        let origin = clip
            .as_deref()
            .and_then(|id| visible_clips.get(id).and_then(Option::as_deref))
            .unwrap_or(storage::clips::TOOL);
        let clip = clip.filter(|id| visible_clips.contains_key(id.as_str()));
        // 作品に入れた物が絞り込みで隠れても、棚の側に二つ目として出さない。
        shown.extend(clip.clone());
        if !s.search.accepts(origin) {
            continue;
        }
        let told = clip.as_ref().is_some_and(|id| {
            let told = s.texts.get(id);
            told.is_some_and(|t| queries.iter().any(|q| q.rank(&t.words).is_some()))
        });
        let group = groups.remove(&i.id).unwrap_or_default();
        if group.is_empty() && near.is_none() && !bare && !told && !s.search.matches(i, None, None)
        {
            continue;
        }
        found = true;
        above.extend(clip.clone());
        let selected = s.reading.is_none() && !s.net.viewing() && s.current == Some(i.id);
        let title = if storage::clips::missing(i) {
            "この資料はこのパソコンにありません"
        } else {
            text(i, "name")
        };
        let title = if title.trim().is_empty() {
            "名前のない資料"
        } else {
            title
        };
        let caption = storage::clips::caption(
            text(i, "type"),
            by_reference.remove(&i.id).unwrap_or_default().into_iter(),
        );
        let site = external::site_of(text(i, "source"));
        let caption = net::caption(&caption, text(i, "author"), &site);
        let caption = match near {
            Some((_, why)) if group.is_empty() && !why.is_empty() => why,
            _ => caption,
        };
        let project = d.editor.project();
        let source = i
            .link("asset")
            .and_then(|k| project.asset_file(k).ok())
            .filter(|f| !f.path().as_os_str().is_empty())
            .map(|f| (f.sha256(), thumbnails::Source::File(f.path())));
        let thumbnail = source
            .as_ref()
            .and_then(|(key, _)| s.thumbs.ready.get(*key)?.clone());
        let source_key = source.as_ref().map(|(key, _)| (*key).to_owned());
        let song = storage::clips::song::clip(i);
        // リンクだけの資料は、残した時の絵の番地から出す。
        let link = clip
            .as_ref()
            .and_then(|id| s.other.get(id)?.link.clone())
            .filter(|_| source.is_none() && text(i, "type") == "web");
        let caption = link.as_ref().map_or(caption, |l| l.caption.clone());
        let cover = link
            .as_ref()
            .map(|l| (l.kind, s.net.cover(l.cover.as_deref(), &l.url)));
        let source = cover
            .map(|(kind, cover)| ("", thumbnails::Source::Net(cover, kind)))
            .or(source);
        let source = song
            .map(|id| (id, thumbnails::Source::Other(true)))
            .or(source);
        let caption = song
            .map(|id| {
                s.song_lengths
                    .get(id)
                    .map(|n| song::clock(*n))
                    .unwrap_or_else(|| {
                        s.other
                            .get(id)
                            .map(|v| v.kind.clone())
                            .unwrap_or_else(|| "曲".into())
                    })
            })
            .unwrap_or(caption);
        let hit = s.thumbs.row(ui, title, &caption, selected, source);
        let name_rect = thumbnails::name_rect(hit.rect, s.thumbs.compact);
        let editable = !storage::clips::missing(i) && !s.search.comparing();
        if editable {
            rows.push((idx, hit.rect));
            if hit.drag_started_by(PointerButton::Primary) {
                s.moving = Some(i.id);
            }
            if hit.double_clicked()
                && hit
                    .interact_pointer_pos()
                    .is_some_and(|p| name_rect.contains(p))
            {
                s.rename = Some((i.id, text(i, "name").to_owned(), true));
            }
        }
        if hit.clicked() {
            if !selected {
                s.select(i.id);
            }
            // 右の欄では選んだ資料がその場に出る。絵の画面は変えない。
            if expanded || selected {
                d.visit("references")
            }
        }
        let look = source_key.and_then(|key| s.thumbs.looks.get(&key).cloned());
        if clip.is_some() || look.is_some() {
            hit.context_menu(|ui| {
                if let Some(look) = look {
                    for (label, opposite) in [("似た資料", false), ("対照的な資料", true)]
                    {
                        if ui.button(label).clicked() {
                            s.search.start(i.id, opposite, Some(look.clone()));
                            ui.close();
                        }
                    }
                }
                if let Some(id) = clip
                    && ui.button(HIDE).clicked()
                {
                    s.pending.push_back(media::visibility(id, false));
                    ui.close();
                }
            });
        }
        if storage::clips::missing(i) {
            continue;
        }
        if let Some((id, value, focus)) = &mut s.rename
            && *id == i.id
        {
            name_visible = true;
            let field = ui.place(
                name_rect,
                TextEdit::singleline(value)
                    .id_salt(("reference-name", i.id))
                    .desired_width(name_rect.width()),
            );
            ui.ctx()
                .accesskit_node_builder(field.id, |n| n.set_label("名前"));
            if *focus {
                creation::select(&field, value.chars().count());
                hit.scroll_to_me(None);
                *focus = false;
            } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                s.rename = None;
            } else if field.lost_focus() || field.clicked_elsewhere() {
                if *value != text(i, "name") {
                    d.apply_ops(vec![Op::Set(i.id.at("name"), V::Text(value.clone()))]);
                }
                s.rename = None;
            }
        }
        for (n, reason) in group {
            if song.is_some()
                && selected
                && !s.search.comparing()
                && s.reading.is_none()
                && !s.net.viewing()
                && d.screen_id() == "references"
            {
                continue;
            }
            ui.push_id(n.id, |ui| {
                let open = ui
                    .horizontal_wrapped(|ui| {
                        if expanded
                            && text(i, "type") == "image"
                            && let Some(V::Points(points)) = n.values.get("region")
                            && !points.is_empty()
                            && points.iter().flatten().all(|v| (0.0..=1.0).contains(v))
                        {
                            let mut crop = Rect::NOTHING;
                            for &[x, y] in points {
                                crop.extend_with(pos2(x as f32, y as f32));
                            }
                            let uv = crop
                                .expand(0.055)
                                .intersect(Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)));
                            let (area, hit) = ui.allocate_exact_size(
                                vec2(ui.available_width().min(128.), 78.),
                                Sense::click(),
                            );
                            let texture = s
                                .frame
                                .as_ref()
                                .filter(|_| selected)
                                .map(|pic| &pic.texture)
                                .or(thumbnail.as_ref());
                            if let Some(texture) = texture {
                                let size = uv.size() * texture.resolution_vec2();
                                let scale = (area.width() / size.x).min(area.height() / size.y);
                                ui.painter().image(
                                    texture.id(),
                                    Rect::from_center_size(area.center(), size * scale),
                                    uv,
                                    Color32::WHITE,
                                );
                            }
                            if hit.clicked() {
                                s.recall(d.editor.project(), n);
                            }
                            if ui.available_width() < 200. {
                                ui.end_row();
                            }
                        }
                        let mut label = if song.is_some() {
                            String::new()
                        } else {
                            text(n, "category").to_owned()
                        };
                        if let Some(V::Time(t)) = n.values.get("start") {
                            label.push_str(&format!("　{:.3} 秒", t.seconds()));
                        }
                        // 言葉のない記録は、残した範囲と測ったかどうかで見分ける。
                        if song.is_none() && text(n, "memo").is_empty() {
                            let whole = !matches!(
                                n.values.get("region"),
                                Some(V::Points(points)) if !points.is_empty()
                            );
                            if whole && !n.values.contains_key("start") {
                                label.push_str("　画面全体");
                            }
                            if measurements.contains_key(&n.id) {
                                label.push_str("　測った値");
                            }
                        }
                        let editing = expanded
                            && s.writing
                            && s.draft.source == Some(n.id)
                            && !s.search.comparing()
                            && song.is_none()
                            && s.draft.memo == text(n, "memo");
                        if !editing && !text(n, "memo").is_empty() {
                            label.push('　');
                            label.push_str(text(n, "memo"));
                        }
                        if let Some(V::Color(c)) = n.values.get("color") {
                            let [r, g, b, _] = c.map(|x| (x * 255.).round() as u8);
                            ui.colored_label(Color32::from_rgb(r, g, b), "■");
                        }
                        let spoken = editing.then(|| format!("選択中　{label}"));
                        let record = ui.add(
                            Button::new(label)
                                .selected(s.draft.source == Some(n.id))
                                .wrap(),
                        );
                        if let Some(name) = spoken {
                            ui.ctx()
                                .accesskit_node_builder(record.id, |n| n.set_label(name));
                        }
                        record
                    })
                    .inner;
                #[cfg(feature = "replay")]
                replay::mark("記録を開く", &open);
                if !expanded || song.is_some() {
                    open.context_menu(|ui| related(ui, s, n.id));
                }
                if open.clicked() {
                    s.recall(d.editor.project(), n);
                    if expanded || song.is_none() {
                        d.visit("references")
                    }
                }
                if !reason.is_empty() {
                    ui.label(reason.as_str());
                }

                ui.horizontal_wrapped(|ui| {
                    if ui.button(link_label(s, n.id)).clicked() {
                        toggle_link(s, n.id);
                    }
                    if let Some(first) = s
                        .link
                        .filter(|k| *k != n.id)
                        .and_then(|k| notes.iter().find(|a| a.id == k))
                        && ui.button("ここへ").clicked()
                    {
                        connect_notes(d, s, first, n.id);
                    }
                    ui.menu_button("…", |ui| {
                        if song.is_some() {
                            edit(d, ui, n, "memo", "言葉");
                        } else if ui.button("メモを書く").clicked() {
                            s.recall(d.editor.project(), n);
                            d.visit("references");
                            ui.close();
                        }
                        if ui.button("記録を削除").clicked() {
                            remove_note(d, s, n);
                            ui.close();
                        }
                    });
                });
                if let Some(values) = measurements.get(&n.id) {
                    ui.collapsing("測った値を見る", |ui| {
                        for value in values {
                            ui.label(value.as_str());
                        }
                    });
                }
                for k in list(n, "related") {
                    if let Some(a) = notes.iter().find(|a| a.id == k)
                        && ui
                            .link(format!("→ {} {}", text(a, "category"), text(a, "memo")))
                            .clicked()
                    {
                        s.recall(d.editor.project(), a);
                        d.visit("references")
                    }
                }
            });
        }
    }
    // 絞り込みで見えない行に F2 の入力待ちを残さない。
    if !name_visible {
        s.rename = None;
    }
    if let Some(id) = s.moving {
        let (pointer, release, cancel) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_released(),
                !i.focused || i.key_pressed(Key::Escape),
            )
        });
        let clip = ui.clip_rect();
        if !cancel
            && !release
            && let Some(p) = pointer.filter(|p| clip.contains(*p))
        {
            let speed = (clip.top() + 22. - p.y).max(0.) - (p.y - clip.bottom() + 22.).max(0.);
            if speed != 0. {
                ui.scroll_with_delta(vec2(0., speed));
                ui.ctx().request_repaint();
            }
        }
        if !cancel
            && let Some(p) = pointer.filter(|p| ui.clip_rect().contains(*p))
            && let Some((idx, rect)) = rows.iter().find(|(_, r)| {
                r.expand2(vec2(0., ui.spacing().item_spacing.y / 2.))
                    .contains(p)
            })
            && let Some(from) = items.iter().position(|item| item.id == id)
        {
            let after = p.y >= rect.center().y;
            let slot = *idx + usize::from(after);
            let to = slot - usize::from(slot > from);
            let gap = ui.spacing().item_spacing.y / 2.;
            let y = if after {
                rect.bottom() + gap
            } else {
                rect.top() - gap
            };
            let y = y.clamp(clip.top(), clip.bottom().max(clip.top()));
            ui.painter().hline(rect.x_range(), y, Stroke::new(3., RED));
            if release && from != to {
                // 移動区間の資料も一緒に動かし、一回の取り消しで全て戻す。
                let range = from.min(to)..=from.max(to);
                let mut ids: Vec<_> = items[range.clone()].iter().map(|item| item.id).collect();
                if from < to {
                    ids.rotate_left(1);
                } else {
                    ids.rotate_right(1);
                }
                d.apply_ops(
                    ids.into_iter()
                        .zip(&items[range])
                        .map(|(id, item)| Op::Set(id.at("order"), V::Int(order(item))))
                        .collect(),
                );
            }
        }
        if cancel || release || !ui.input(|i| i.pointer.primary_down()) {
            s.moving = None;
        }
    }
    found |= shared(d, s, ui, &shown, &mut above);
    // 広い所に並べている間は、左にも同じ物を並べない。
    found |= expanded && net::showing(s) || net::rows(s, ui, &above);
    if !found
        && s.shelf
            .as_ref()
            .is_some_and(|l| l.as_ref().is_ok_and(|l| !l.items.is_empty()))
    {
        ui.label(if notes.is_empty() && !s.search.needs_looks() {
            "記録はまだありません"
        } else {
            "一致する資料や記録はありません"
        });
    } else if !found && !items.is_empty() {
        ui.label("一致する資料や記録はありません");
    }
}

#[cfg(feature = "replay")]
impl State {
    pub(super) fn picture_ready(&self) -> bool {
        self.frame.is_some()
    }
    pub(super) fn opened_example(&self) -> bool {
        self.search.comparing() && self.draft.source.is_some() && self.picture_ready()
    }
}

#[cfg(test)]
#[test]
fn references_resume_before_recall() {
    let p = Project::new("波".into(), 128, 128).unwrap();
    let id = KeyId(K::Reference, 1);
    let note = Item::new(KeyId(K::Note, 1), None)
        .with("reference", V::Ref(Some(id)))
        .with("memo", V::Text("夕日".into()));
    let mut state = State::default();
    state.select(id);
    state.draft.memo = "波の反射".into();
    state.draft.points = vec![[0.1, 0.2], [0.4, 0.6]];
    state.at = 0.3;
    state.free = true;
    state.recall(&p, &note);
    assert_eq!(state.draft.memo, "夕日");
    state.resume(&p, id);
    assert_eq!(state.draft.memo, "波の反射");
    assert_eq!(state.draft.points, [[0.1, 0.2], [0.4, 0.6]]);
    assert!(state.free);
    assert_eq!(state.at, 0.3);
}

#[cfg(test)]
impl State {
    pub(super) fn revise(&mut self, p: &Project, n: &Item) {
        self.recall(p, n);
        self.draft.memo = "二度目".into();
        self.draft.points = vec![[0.2, 0.1], [0.8, 0.9]];
    }
    pub(super) fn seconds(&self) -> Option<f64> {
        self.frame.as_ref().map(|f| f.time)
    }
    pub(super) fn loaded(&self) -> bool {
        self.frame.is_some()
    }
    pub(super) fn has_shelf_image(&self, title: &str, tool: &str) -> bool {
        let Some(Ok(list)) = &self.shelf else {
            return false;
        };
        list.items.iter().any(|item| {
            !item.removed
                && !item.structure_clip
                && item.title.as_deref() == Some(title)
                && item.tool.as_deref() == Some(tool)
        })
    }
    pub(super) fn thumbnail_ready(&self, id: KeyId, project: &Project) -> bool {
        let asset = project.item(id).unwrap().link("asset").unwrap();
        self.thumbs
            .ready
            .get(project.asset_file(asset).unwrap().sha256())
            .is_some_and(Option::is_some)
    }
    pub(super) fn thumbnail_id(&self, id: KeyId, project: &Project) -> TextureId {
        let asset = project.item(id).unwrap().link("asset").unwrap();
        self.thumbs.ready[project.asset_file(asset).unwrap().sha256()]
            .as_ref()
            .unwrap()
            .id()
    }
    pub(super) fn thumbnails_idle(&self) -> bool {
        self.thumbs.loading.is_none()
    }
    pub(super) fn showing(&self, id: KeyId) -> bool {
        self.current == Some(id) && self.loaded()
    }
    pub(super) fn pose_zoom(&mut self) {
        self.zoom = 2.;
        self.pan = vec2(20., 10.);
    }
    pub(super) fn pose_import(&mut self) {
        media::Progress::start(&mut self.imports).step(3720, 10000);
    }
    pub(super) fn pose_shelf(&mut self, shelf: std::io::Result<storage::clips::Listing>) {
        self.listing = None;
        self.shelf = Some(shelf);
        self.checked = f64::INFINITY;
    }
}

#[cfg(test)]
pub(super) fn check_opposite(p: &Project, notes: &[Item]) {
    let mut search = find::Search::default();
    assert!(
        search
            .results(p, notes)
            .iter()
            .all(|(_, why)| why.is_empty())
    );
    search.start(notes[0].id, true, None);
    let results = search.results(p, notes);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0.id, notes[1].id);
    assert!(results[0].1.contains("色が近い"));
}
fn choose_shelf(s: &mut State) {
    if s.choosing.is_none() && storage::clips::can_choose_shelf() {
        s.choosing = Some(thread::spawn(|| {
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return Ok(false);
            };
            storage::clips::choose_shelf(&dir)?;
            Ok(true)
        }));
    }
}
fn refresh_shelf(s: &mut State, ui: &Ui) {
    if let Some(job) = &s.choosing {
        if !job.is_finished() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        match s.choosing.take().unwrap().join() {
            Ok(Ok(false)) => (),
            Ok(Ok(true)) => {
                s.listing = None;
                s.shelf = None;
                s.other = Default::default();
                s.thumbs = Default::default();
                s.reading = None;
            }
            _ => s.shelf = Some(Err(std::io::Error::other("資料棚を開けません"))),
        }
    }
    let now = ui.input(|i| i.time);
    if s.listing.as_ref().is_some_and(|job| job.is_finished()) {
        let job = s.listing.take().unwrap();
        s.shelf = Some(
            job.join()
                .unwrap_or_else(|_| Err(std::io::Error::other("資料棚を開けません")))
                .map(|(list, other, texts)| {
                    s.net.kept = texts
                        .iter()
                        .filter_map(|(id, t)| Some((t.url.clone()?, id.clone())))
                        .collect();
                    s.texts = texts;
                    s.other = other;
                    list
                }),
        );
        s.checked = now;
        // 棚や素材が戻ったら、前に開けなかった縮小図だけを読み直す。
        s.thumbs.ready.retain(|_, texture| texture.is_some());
    }
    if s.listing.is_none() && (s.shelf.is_none() || now - s.checked > 5.) {
        s.listing = Some(thread::spawn(external::catalog));
    }
    if s.listing.is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
}

fn shared(
    d: &mut Doc,
    s: &mut State,
    ui: &mut Ui,
    shown: &std::collections::BTreeSet<String>,
    above: &mut std::collections::BTreeSet<String>,
) -> bool {
    let mut found = false;
    if s.shelf.is_none() {
        ui.label("資料を探しています…");
        return true;
    }
    let Some(Ok(list)) = &s.shelf else {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(RED, "資料棚を開けません");
            if storage::clips::can_choose_shelf() && ui.button("資料棚の場所を選び直す").clicked()
            {
                choose_shelf(s);
            }
            if ui.button("読み直す").clicked() {
                s.shelf = None;
                s.listing = None;
                ui.ctx().request_repaint();
            }
        });
        return true;
    };
    if !list.unreadable.is_empty() {
        ui.label(format!("読めない資料が{}件あります", list.unreadable.len()));
    }

    // 題とツール名に入れた言葉が全部ある物を先に、作者やメモに一部がある物を合う順で後に出す。
    let queries = s.search.queries(&s.net);
    let mut rows = vec![];
    for item in &list.items {
        if !item.removed && shown.contains(&item.id) {
            continue;
        }
        let raw = item.tool.as_deref().unwrap_or("出所不明");
        if !s.search.accepts(raw) {
            continue;
        }
        let title = item.title.as_deref().filter(|v| !v.is_empty());
        let title = external::short(title.unwrap_or("名前のない資料"));
        if s.search.shelf_match(
            &format!("{title}　{}", external::display(raw)),
            item.removed,
        ) {
            rows.push((None, item));
        } else if !item.removed
            && let Some(rank) = s
                .texts
                .get(&item.id)
                .and_then(|t| queries.iter().filter_map(|q| q.rank(&t.words)).min())
        {
            rows.push((Some(rank), item));
        }
    }
    rows.sort_by_key(|r| r.0);
    above.extend(rows.iter().map(|r| r.1.id.clone()));

    let (mut open, mut chosen) = (None, None);
    for (_, item) in rows {
        let raw = item.tool.as_deref().unwrap_or("出所不明");
        let tool = external::display(raw);
        let about = s.texts.get(&item.id).map_or("", |t| t.origin.as_str());
        let entry = s.other.get(&item.id);
        let selected = s.reading.as_ref().is_some_and(|r| r.id == item.id);
        let title = item
            .title
            .as_deref()
            .filter(|v| !v.is_empty())
            .unwrap_or("名前のない資料");
        let short = external::short(title);
        let title = short.as_str();
        let row = format!("{title}　{tool}");
        found = true;
        let link = entry
            .filter(|_| !item.removed)
            .and_then(|e| e.link.as_ref());
        let cover = link.map(|l| s.net.cover(l.cover.as_deref(), &l.url));
        let response = ui
            .push_id(&item.id, |ui| {
                let label = if item.removed {
                    format!("棚に戻す　{row}")
                } else {
                    row
                };
                if let (Some(link), Some(cover)) = (link, cover) {
                    s.thumbs.row(
                        ui,
                        title,
                        &link.caption,
                        selected,
                        Some((&item.id, thumbnails::Source::Net(cover, link.kind))),
                    )
                } else if !item.removed
                    && let Some(entry) = entry
                {
                    s.thumbs.row(
                        ui,
                        title,
                        &net::caption(&s.song.caption(&item.id, &entry.kind), about, ""),
                        selected,
                        Some((&item.id, thumbnails::Source::Other(entry.audio))),
                    )
                } else if item.removed || item.structure_clip {
                    ui.button(label)
                } else {
                    s.thumbs.row(
                        ui,
                        title,
                        about,
                        false,
                        Some((&item.id, thumbnails::Source::Shelf(&item.id))),
                    )
                }
            })
            .inner;
        if !item.removed
            && let Some(entry) = entry
            && (response.clicked() || response.drag_started())
        {
            open = Some((item.id.clone(), entry.clone()));
        } else if response.clicked() {
            if item.removed {
                s.pending
                    .push_back(media::visibility(item.id.clone(), true));
            } else {
                chosen = Some(item.id.clone());
            }
        }
        response.context_menu(|ui| {
            if ui
                .button(if item.removed { RESTORE } else { HIDE })
                .clicked()
            {
                s.pending
                    .push_back(media::visibility(item.id.clone(), item.removed));
                ui.close();
            }
        });
    }

    if let Some(clip) = chosen {
        use_shelf(d, s, clip);
    }
    if let Some((id, entry)) = open {
        s.play = false;
        s.study.cancel();
        s.message.clear();
        if !entry.audio || !s.resume_shelf_song(&id) {
            s.put_aside();
            if entry.audio {
                s.song.preview(d.editor.project(), id.clone());
            }
            s.net.close();
            s.reading = Some(external::Reading::new(&id, entry));
        }
        d.visit("references");
    }
    found
}

/// 棚の一件を作品へ入れる。
fn use_shelf(d: &Doc, s: &mut State, clip: String) {
    let p = d.editor.project().clone();
    let progress = media::Progress::start(&mut s.imports);
    s.pending
        .push_back(thread::spawn(move || media::take(&p, &clip, progress)));
}

fn link_label(s: &State, id: KeyId) -> &'static str {
    if s.link == Some(id) {
        "つなぐのをやめる"
    } else {
        "別のメモとつなぐ"
    }
}
fn toggle_link(s: &mut State, id: KeyId) {
    s.link = (s.link != Some(id)).then_some(id);
}
fn connect_notes(d: &mut Doc, s: &mut State, first: &Item, target: KeyId) {
    let mut ids = list(first, "related");
    if !ids.contains(&target) {
        ids.push(target);
        d.apply_ops(vec![Op::Set(first.id.at("related"), V::List(ids))]);
    }
    s.link = None;
}
fn remove_note(d: &mut Doc, s: &mut State, n: &Item) {
    if s.link == Some(n.id) {
        s.link = None;
    }
    let mut ops = vec![];
    for a in d.editor.project().items(K::Note) {
        let mut v = list(a, "related");
        if v.contains(&n.id) {
            v.retain(|k| *k != n.id);
            ops.push(Op::Set(a.id.at("related"), V::List(v)))
        }
    }
    ops.extend(
        d.editor
            .project()
            .items(K::Measurement)
            .filter(|m| m.link("note") == Some(n.id))
            .map(|m| Op::Remove(m.id)),
    );
    ops.push(Op::Remove(n.id));
    d.apply_ops(ops);
    if s.draft.source == Some(n.id) && d.editor.project().item(n.id).is_err() {
        s.draft = Draft::default();
        s.typing = None;
        s.writing = false;
        s.composing = None;
    }
}

#[test]
fn unfinished_outline_and_words_reopen_on_their_own_reference() {
    let mut state = State::default();
    let id = KeyId(K::Reference, 1);
    state.select(id);
    state.draft.memo = "左の光".into();
    state.draft.points = vec![[0.1, 0.2], [0.4, 0.6]];
    state.select(KeyId(K::Reference, 2));
    state.draft.memo = "波".into();
    let mut layout = serde_json::json!({});
    state.save_drafts(&mut layout);
    let mut reopened = State::default();
    reopened.load_drafts(&layout);
    reopened.select(id);
    assert_eq!(reopened.draft.memo, "左の光");
    assert_eq!(reopened.draft.points, [[0.1, 0.2], [0.4, 0.6]]);
    reopened.select(KeyId(K::Reference, 2));
    assert_eq!(reopened.draft.memo, "波");
}
