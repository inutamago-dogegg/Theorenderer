use super::*;
use std::{io, sync::Arc};
use theocore::{
    references::{Medium, link, own::Text as Words},
    shelf::{Listing, Shelf},
};
pub(super) mod audio;
mod text;

pub(super) type Entries = std::collections::BTreeMap<String, Arc<Entry>>;
pub(super) type Texts = std::collections::BTreeMap<String, Found>;
pub(super) type Catalog = (Listing, Entries, Texts);

/// 棚の一件を言葉で探し、ネットの物と同じかを確かめる。
pub(super) struct Found {
    pub(super) words: Words,
    pub(super) url: Option<String>,
    /// 作者とサイト。
    pub(super) origin: String,
}
/// ページの番地から、サイトの名前だけを読む。
pub(super) fn site_of(url: &str) -> String {
    link::read(url).map(|l| l.name).unwrap_or_default()
}
/// 中身を写さず、リンクだけを残した資料。
#[derive(Clone)]
pub(super) struct Link {
    pub(super) url: String,
    pub(super) cover: Option<String>,
    pub(super) kind: &'static str,
    pub(super) caption: String,
}
fn origin_of(v: &serde_json::Value) -> String {
    let field = |k: &str| v[k].as_str().unwrap_or("");
    let site = match field("site") {
        "" => site_of(field("url")),
        site => site.to_owned(),
    };
    net::caption("", field("author"), &site)
}
fn link_of(v: &serde_json::Value) -> Option<Link> {
    if v["ext"] != "txt" {
        return None;
    }
    let l = link::read(v["url"].as_str()?).ok()?;
    let medium: Medium = v["medium"]
        .as_str()
        .and_then(|m| m.parse().ok())
        .unwrap_or(l.medium);
    let field = |k: &str| v[k].as_str().filter(|s| !s.trim().is_empty());
    Some(Link {
        cover: field("cover").map(str::to_owned),
        kind: net::medium(medium),
        caption: net::caption(
            net::medium(medium),
            field("author").unwrap_or(""),
            field("site").unwrap_or(&l.name),
        ),
        url: l.url,
    })
}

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
    text: bool,
    pub(super) link: Option<Link>,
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
    let mut texts = Texts::new();
    for item in list.items.iter().filter(|i| !i.removed) {
        let v = shelf.info(&item.id).unwrap_or_default();
        let ext = v["ext"].as_str().unwrap_or("");
        texts.insert(
            item.id.clone(),
            Found {
                words: Words::read(&v),
                url: v["url"].as_str().map(str::to_owned),
                origin: origin_of(&v),
            },
        );
        let link = link_of(&v).filter(|_| !item.structure_clip);
        if !item.structure_clip
            && matches!(
                ext,
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "mp4" | "webm" | "mov"
            )
        {
            continue;
        }
        let audio = !item.structure_clip && matches!(ext, "wav" | "mp3" | "ogg" | "flac" | "m4a");
        let text = !item.structure_clip
            && link.is_none()
            && (ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("md"));
        let kind = if audio {
            v["durationMs"]
                .as_f64()
                .map(|n| n / 1000.)
                .or_else(|| v["duration"].as_f64())
                .or_else(|| audio::duration(&shelf, &item.id, ext))
                .map_or_else(|| "曲".into(), |n| format!("曲 {n:.2} 秒"))
        } else if let Some(link) = &link {
            link.kind.into()
        } else {
            item.kind
                .as_deref()
                .or_else(|| v["kind"].as_str())
                .or_else(|| v["type"].as_str())
                .filter(|s| !s.trim().is_empty())
                .map(short)
                .unwrap_or_else(|| match ext {
                    _ if text => "文章".into(),
                    "" if item.structure_clip && web_item(&v).is_some() => "ページ".into(),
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
                text,
                link,
                ext: short(ext),
                shelf: shelf.clone(),
            }),
        );
    }
    (list, entries, texts)
}

type Job = thread::JoinHandle<Result<PathBuf, &'static str>>;
pub(super) struct Reading {
    pub(super) id: String,
    entry: Arc<Entry>,
    loading: Option<thread::JoinHandle<Content>>,
    content: Content,
    index: usize,
    opening: Option<Job>,
    error: Option<&'static str>,
    #[cfg(test)]
    opened: Option<PathBuf>,
}

#[derive(Default)]
struct Content {
    web: Option<Item>,
    title: String,
    duration: Option<String>,
    pages: Vec<String>,
    hidden: bool,
    text: Option<text::Text>,
}

fn web_item(v: &serde_json::Value) -> Option<Item> {
    v["theorenderer"]["items"]
        .as_array()?
        .iter()
        .find_map(|pair| {
            let i = serde_json::from_value::<Item>(pair[0].clone()).ok()?;
            (i.id.0 == K::Reference && text(&i, "type") == "web").then_some(i)
        })
}

fn pages(entry: &Entry, id: &str) -> Content {
    let Ok(v) = entry.shelf.info(id) else {
        return Content::default();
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
    for m in v["moments"].as_array().into_iter().flatten() {
        if let Some(at) = m["at"].as_f64().filter(|at| at.is_finite()) {
            let at = at as u64;
            let words = m["words"].as_str().unwrap_or("");
            append(format!("{}:{:02}　{words}", at / 60, at % 60).trim_end());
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
    Content {
        web: web_item(&v),
        title,
        duration,
        pages,
        hidden: ["spoiler", "permission", "answer", "snapshot"]
            .iter()
            .any(|&key| v.get(key).is_some()),
        text: if entry.text {
            text::read(&entry.shelf, id)
        } else {
            None
        },
    }
}

impl Reading {
    pub(super) fn title(&self) -> &str {
        &self.content.title
    }
    pub(super) fn new(id: &str, entry: Arc<Entry>) -> Self {
        let key = id.to_owned();
        let source = entry.clone();
        Self {
            id: id.into(),
            entry,
            loading: Some(thread::spawn(move || pages(&source, &key))),
            content: Content::default(),
            index: 0,
            opening: None,
            error: None,
            #[cfg(test)]
            opened: None,
        }
    }
    pub(super) fn visible(&mut self, ui: &mut Ui) -> bool {
        if self.loading.as_ref().is_some_and(|j| j.is_finished()) {
            self.content = self.loading.take().unwrap().join().unwrap_or_default();
        }
        if self.loading.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            ui.label("資料を読んでいます…");
            return false;
        }
        if self.content.title.is_empty() {
            ui.label("読めません");
            return false;
        }
        if self.content.hidden {
            ui.add(Label::new(RichText::new(&self.content.title).heading().strong()).wrap());
            if ui.button("中身を見る").clicked() {
                self.content.hidden = false;
                ui.ctx().request_repaint();
            }
            return false;
        }
        true
    }
    pub(super) fn impressions(&mut self, ui: &mut Ui) {
        for page in &self.content.pages {
            ui.add(Label::new(page).wrap());
        }
    }
    pub(super) fn link(&self) -> Option<&Link> {
        self.entry.link.as_ref()
    }
    /// 「この作品でも使う」を押した時はtrue。
    pub(super) fn show(&mut self, ui: &mut Ui, cover: Option<TextureHandle>) -> bool {
        let mut used = false;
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
        ScrollArea::vertical()
            .id_salt((&self.id, self.index))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(640.));
                ui.add(Label::new(RichText::new(&self.content.title).heading().strong()).wrap());
                if let Some(i) = &self.content.web {
                    ui.label(text(i, "author"));
                    ui.add(Label::new(text(i, "insight")).wrap());
                    research::page(ui, text(i, "source"));
                }
                if let Some(link) = &self.entry.link {
                    if let Some(texture) = cover {
                        net::draw(ui, &texture);
                    }
                    ui.label(&link.caption);
                    ui.horizontal_wrapped(|ui| {
                        used = ui.button(net::USE).clicked();
                        research::open(ui, &link.url, "ページを開く");
                    });
                }
                if let Some(duration) = &self.content.duration {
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
                if self.content.pages.len() > 1 {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(self.index > 0, Button::new("前へ"))
                            .clicked()
                        {
                            self.index -= 1;
                        }
                        ui.label(format!("{} / {}", self.index + 1, self.content.pages.len()));
                        if ui
                            .add_enabled(
                                self.index + 1 < self.content.pages.len(),
                                Button::new("次へ"),
                            )
                            .clicked()
                        {
                            self.index += 1;
                        }
                    });
                }
                if let Some(page) = self.content.pages.get(self.index) {
                    ui.add(Label::new(RichText::new(page).size(15.)).wrap());
                }
                if let Some(text) = &mut self.content.text {
                    text.show(ui);
                } else if self.entry.text {
                    ui.label("読めません");
                } else if !self.entry.audio && self.entry.link.is_none() {
                    ui.add(Label::new(format!("{}　ここでは開けません", self.entry.kind)).wrap());
                }
            });
        used
    }
}

#[cfg(test)]
impl State {
    pub(in crate::ui) fn mixed_shelf(&mut self, shelf: Shelf) {
        let list = shelf.list().unwrap();
        let (mut list, entries, texts) = classify(shelf, list);
        list.items.sort_by(|a, b| a.id.cmp(&b.id));
        self.pose_shelf(Ok(list));
        self.other = entries;
        self.texts = texts;
    }
    pub(in crate::ui) fn reading_ready(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.loading.is_none())
    }
    pub(in crate::ui) fn opened_audio(&self) -> Option<&Path> {
        self.reading.as_ref()?.opened.as_deref()
    }
}
