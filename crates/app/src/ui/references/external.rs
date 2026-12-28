use super::*;
use std::{io, sync::Arc};
use theocore::shelf::{Listing, Shelf};
pub(super) mod audio;

pub(super) type Entries = std::collections::BTreeMap<String, Arc<Entry>>;
pub(super) type Catalog = (Listing, Entries);

pub(super) fn short(s: &str) -> String {
    let mut chars = s.chars();
    let mut line: String = chars
        .by_ref()
        .take(256)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if chars.next().is_some() {
        line.push('…');
    }
    line
}

pub(super) fn display(s: &str) -> String {
    let line = short(s);
    let mut chars = line.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => "出所不明".into(),
    }
}

pub(super) struct Entry {
    pub(super) kind: String,
    pub(super) audio: bool,
    ext: String,
    shelf: Arc<Shelf>,
}

pub(super) fn catalog() -> io::Result<Catalog> {
    static CLEAN: std::sync::Once = std::sync::Once::new();
    CLEAN.call_once(audio::cleanup);
    let shelf = storage::clips::open_shelf()?;
    Ok(classify(shelf, storage::clips::list()?))
}

fn classify(shelf: Shelf, list: Listing) -> Catalog {
    let shelf = Arc::new(shelf);
    let mut entries = Entries::new();
    for item in list.items.iter().filter(|i| !i.removed) {
        let v = shelf.info(&item.id).unwrap_or_default();
        let ext = v["ext"].as_str().unwrap_or("");
        if !item.structure_clip
            && matches!(
                ext,
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "mp4" | "webm" | "mov"
            )
        {
            continue;
        }
        let audio = !item.structure_clip && matches!(ext, "wav" | "mp3" | "ogg" | "flac" | "m4a");
        let kind = if audio {
            v["durationMs"]
                .as_f64()
                .map(|n| n / 1000.)
                .or_else(|| v["duration"].as_f64())
                .or_else(|| audio::duration(&shelf, &item.id, ext))
                .map_or_else(|| "曲".into(), |n| format!("曲 {n:.2} 秒"))
        } else {
            item.kind
                .as_deref()
                .or_else(|| v["kind"].as_str())
                .or_else(|| v["type"].as_str())
                .filter(|s| !s.trim().is_empty())
                .map(short)
                .unwrap_or_else(|| match ext {
                    "txt" | "md" => "文章".into(),
                    "" if item.structure_clip => "構造".into(),
                    "" => "種類不明".into(),
                    _ => short(ext).to_uppercase(),
                })
        };
        entries.insert(
            item.id.clone(),
            Arc::new(Entry {
                kind,
                audio,
                ext: short(ext),
                shelf: shelf.clone(),
            }),
        );
    }
    (list, entries)
}

type Job = thread::JoinHandle<Result<PathBuf, &'static str>>;
pub(super) struct Reading {
    pub(super) id: String,
    entry: Arc<Entry>,
    loading: Option<thread::JoinHandle<Content>>,
    title: String,
    duration: Option<String>,
    pages: Vec<String>,
    index: usize,
    opening: Option<Job>,
    error: Option<&'static str>,
    #[cfg(test)]
    opened: Option<PathBuf>,
}

type Content = (String, Option<String>, Vec<String>);
fn pages(entry: &Entry, id: &str) -> Content {
    let Ok(v) = entry.shelf.info(id) else {
        return (
            "資料の情報を読めません。棚から選び直してください。".into(),
            None,
            vec![],
        );
    };
    let mut body = String::new();
    let mut append = |s: &str| {
        if !s.trim().is_empty() {
            if !body.is_empty() {
                body.push_str("\n\n");
            }
            body.push_str(s);
        }
    };
    let title = v["title"]
        .as_str()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or("名前のない資料")
        .to_owned();
    let mut duration = None;
    if entry.audio {
        let seconds = v["durationMs"]
            .as_f64()
            .map(|ms| ms / 1000.)
            .or_else(|| v["duration"].as_f64())
            .filter(|n| n.is_finite() && *n > 0. && *n < 1e10)
            .or_else(|| audio::duration(&entry.shelf, id, &entry.ext));
        if let Some(n) = seconds {
            duration = Some(format!("長さ　{n:.2} 秒"));
        }
    }
    for k in [
        "memo",
        "comment",
        "impression",
        "notes",
        "note",
        "impressions",
    ] {
        let field = &v[k];
        if let Some(s) = field.as_str() {
            append(s);
        }
        for n in field.as_array().into_iter().flatten() {
            if let Some(s) = n
                .as_str()
                .or_else(|| n["memo"].as_str())
                .or_else(|| n["text"].as_str())
            {
                append(s);
            }
        }
    }
    // 一度に組版する量を限り、最後の文字まで読めるようにする。
    let mut pages = Vec::new();
    let mut rest = body.as_str();
    while rest.len() > 3072 {
        let pos = rest.floor_char_boundary(3072);
        pages.push(rest[..pos].to_owned());
        rest = &rest[pos..];
    }
    if !rest.is_empty() {
        pages.push(rest.to_owned());
    }
    (title, duration, pages)
}

impl Reading {
    pub(super) fn new(id: &str, entry: Arc<Entry>) -> Self {
        let key = id.to_owned();
        let source = entry.clone();
        Self {
            id: id.into(),
            entry,
            loading: Some(thread::spawn(move || pages(&source, &key))),
            title: String::new(),
            duration: None,
            pages: vec![],
            index: 0,
            opening: None,
            error: None,
            #[cfg(test)]
            opened: None,
        }
    }
    pub(super) fn impressions(&mut self, ui: &mut Ui) {
        if self.loading.as_ref().is_some_and(|j| j.is_finished()) {
            (self.title, self.duration, self.pages) =
                self.loading.take().unwrap().join().unwrap_or_default();
        }
        if self.loading.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        for page in &self.pages {
            ui.add(Label::new(page).wrap());
        }
    }
    pub(super) fn show(&mut self, ui: &mut Ui) {
        if self.loading.as_ref().is_some_and(|j| j.is_finished()) {
            (self.title, self.duration, self.pages) = self
                .loading
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| ("資料を選び直してください。".into(), None, vec![]));
        }
        if self.opening.as_ref().is_some_and(|j| j.is_finished()) {
            match self
                .opening
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err(audio::OPEN))
            {
                Ok(_path) => {
                    #[cfg(test)]
                    {
                        self.opened = Some(_path);
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
        if self.loading.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
            ui.label("資料を読んでいます…");
            return;
        }
        ScrollArea::vertical()
            .id_salt((&self.id, self.index))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(640.));
                ui.add(Label::new(RichText::new(&self.title).heading().strong()).wrap());
                if let Some(duration) = &self.duration {
                    ui.label(duration);
                }
                if self.entry.audio {
                    let listen = ui.horizontal_wrapped(|ui| {
                        ui.add_enabled(
                            self.opening.is_none(),
                            Button::new(RichText::new("いつものアプリで聴く").strong()),
                        )
                        .clicked()
                    });
                    if listen.inner {
                        let entry = self.entry.clone();
                        let id = self.id.clone();
                        self.error = None;
                        self.opening = Some(thread::spawn(move || {
                            audio::listen(&entry.shelf, &id, &entry.ext)
                        }));
                    }
                    if self.opening.is_some() {
                        ui.label("音を開いています…");
                    }
                    if let Some(message) = self.error {
                        ui.add(Label::new(message).wrap());
                    }
                }
                if self.opening.is_some() {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                }
                if self.pages.len() > 1 {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(self.index > 0, Button::new("前へ"))
                            .clicked()
                        {
                            self.index -= 1;
                        }
                        ui.label(format!("{} / {}", self.index + 1, self.pages.len()));
                        if ui
                            .add_enabled(self.index + 1 < self.pages.len(), Button::new("次へ"))
                            .clicked()
                        {
                            self.index += 1;
                        }
                    });
                }
                if let Some(page) = self.pages.get(self.index) {
                    ui.add(Label::new(RichText::new(page).size(15.)).wrap());
                }
                if self.entry.audio {
                    ui.label("音は作品には置けません");
                } else {
                    ui.add(Label::new(format!("{}　ここでは開けません", self.entry.kind)).wrap());
                }
            });
    }
}

#[cfg(test)]
impl State {
    pub(in crate::ui) fn mixed_shelf(&mut self, shelf: Shelf) {
        let list = shelf.list().unwrap();
        let (mut list, entries) = classify(shelf, list);
        list.items.sort_by(|a, b| a.id.cmp(&b.id));
        self.pose_shelf(Ok(list));
        self.other = entries;
    }
    pub(in crate::ui) fn reading_ready(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.loading.is_none())
    }
    pub(in crate::ui) fn opened_audio(&self) -> Option<&Path> {
        self.reading.as_ref()?.opened.as_deref()
    }
}
