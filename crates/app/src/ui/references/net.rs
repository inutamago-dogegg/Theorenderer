//! 資料の欄に入れた言葉で、ネットの資料も探す。見るだけでは、棚にも作品にも入れない。
use super::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Instant,
};
use theocore::{
    assist,
    references::{
        self, Body, Candidate, Found, Medium, Reference,
        ask::{Like, Past, Seeker},
        find::{self, Find, Problem},
        link,
    },
};

/// 絵の番地、元のページ、大きさの上限から、拡張子と中身を返す。
pub(in crate::ui) type Fetch =
    Arc<dyn Fn(&str, Option<&str>, usize) -> Option<(String, Vec<u8>)> + Send + Sync>;
/// 読んだ絵か、読めなかった時刻。
type Read = Result<TextureHandle, Instant>;
type Picture = thread::JoinHandle<Option<ColorImage>>;

const SMALL: u32 = 176;
/// 並べて見比べる時の絵。
const MIDDLE: u32 = 480;
const LARGE: u32 = 1600;
/// 小さな絵を同時に読む数。
const AT_ONCE: usize = 4;
/// 読めなかった絵を、もう一度読むまで。
const AGAIN: Duration = Duration::from_secs(60);
/// 読んだ絵を持っておく量。超えたら、長く見ていない絵から手放す。
const ROOM: usize = 256 * 1024 * 1024;
/// 使わない間も、AIとの接続を残しておく長さ。
const IDLE: Duration = Duration::from_secs(600);
/// Openverseの利用規約(第4条)で求められている表示。
const CREDIT: &str = "画像の検索にOpenverseを使用。Openverseによる推奨や保証はない";
/// 棚にはあり、この作品の資料にはまだ無い物を足すボタン。
pub(super) const USE: &str = "この作品でも使う";
/// 前に探した物を残しておく数。
const PAST: usize = 30;

/// 試験は外へつながない。本物の窓での確かめだけ、REPLAY_NET=1でつなぐ。
fn outside() -> bool {
    #[cfg(any(test, feature = "replay"))]
    let on = !cfg!(test) && std::env::var_os("REPLAY_NET").is_some();
    #[cfg(not(any(test, feature = "replay")))]
    let on = true;
    on
}
fn fetch(url: &str, page: Option<&str>, limit: usize) -> Option<(String, Vec<u8>)> {
    if !outside() {
        return None;
    }
    let (ext, bytes) = references::picture(url, page, limit, &|| false).ok()?;
    Some((ext.into(), bytes))
}
fn decode(bytes: &[u8], side: u32) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    let full = reader.decode().ok()?;
    let small = if full.width().max(full.height()) > side {
        full.thumbnail(side, side)
    } else {
        full
    }
    .into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [small.width() as usize, small.height() as usize],
        &small,
    ))
}

pub(super) fn medium(m: Medium) -> &'static str {
    match m {
        Medium::Song => "曲",
        Medium::Video => "動画",
        Medium::Picture => "画像",
        Medium::Comic => "漫画",
        Medium::Page => "ページ",
        Medium::Audio => "音",
    }
}
/// 種類、作者、サイトを一行にする。
pub(super) fn caption(kind: &str, author: &str, site: &str) -> String {
    [kind, author.trim(), site.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(external::short)
        .collect::<Vec<_>>()
        .join("・")
}
fn describe(c: &Candidate) -> String {
    let r = &c.reference;
    caption(
        medium(find::medium(c)),
        r.author.as_deref().unwrap_or(""),
        r.site.as_deref().unwrap_or(&c.link.name),
    )
}
fn near(c: &Candidate) -> &str {
    let found = c.reference.found.as_ref();
    found.and_then(|f| f.near.as_deref()).unwrap_or("")
}

/// 一回分の結果。閉じても、前に探した物として開き直せる。
#[derive(Default)]
struct Results {
    id: String,
    text: String,
    rows: Vec<Candidate>,
    fit: Vec<Candidate>,
    /// 合う物のうち、上に並べた数。
    lifted: usize,
    past: Past,
    spoken: Vec<String>,
    problem: Option<Problem>,
}
fn pack(c: &Candidate) -> Value {
    let r = &c.reference;
    json!({"url":c.link.url,"title":r.title,"author":r.author,"site":r.site,"cover":r.cover,"picture":r.picture,
        "length":r.length,"medium":r.medium.map(Medium::as_str),"near":near(c)})
}
fn unpack(v: &Value) -> Option<Candidate> {
    let field = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let link = link::read(v["url"].as_str()?).ok()?;
    Some(Candidate {
        reference: Reference {
            url: Some(link.url.clone()),
            medium: v["medium"].as_str().and_then(|m| m.parse().ok()),
            title: field("title"),
            author: field("author"),
            site: field("site"),
            cover: field("cover"),
            picture: field("picture"),
            length: v["length"].as_f64(),
            found: field("near").map(|near| Found {
                words: None,
                near: Some(near),
            }),
            ..Default::default()
        },
        link,
    })
}
impl Results {
    fn pack(&self) -> Value {
        json!({"id":self.id,"text":self.text,
            "rows":self.rows.iter().map(pack).collect::<Vec<_>>(),
            "fit":self.fit.iter().map(pack).collect::<Vec<_>>(),
            "spoken":self.spoken,"conversation":self.past.conversation,
            "words":self.past.words,"shown":self.past.shown})
    }
    fn unpack(v: &Value) -> Option<Self> {
        let list = |k: &str| v[k].as_array().into_iter().flatten();
        let strings = |k: &str| {
            list(k)
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        };
        let fit: Vec<_> = list("fit").filter_map(unpack).collect();
        Some(Self {
            id: v["id"].as_str()?.into(),
            text: v["text"].as_str().filter(|s| !s.is_empty())?.into(),
            rows: list("rows").filter_map(unpack).collect(),
            lifted: fit.len(),
            fit,
            past: Past {
                conversation: v["conversation"].as_str().map(str::to_owned),
                words: strings("words"),
                shown: v["shown"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                    .collect(),
            },
            spoken: strings("spoken"),
            problem: None,
        })
    }
    /// 上げた合う物を先に、残りを届いた順に並べる。
    fn order(&self) -> Vec<&Candidate> {
        let mut seen = BTreeSet::new();
        self.fit[..self.lifted]
            .iter()
            .chain(&self.rows)
            .filter(|c| seen.insert(c.link.url.as_str()))
            .collect()
    }
    /// 届いた分を写す。増えた時はtrue。
    fn take(&mut self, find: &mut Find) -> bool {
        let before = (self.rows.len(), self.fit.len());
        for at in std::mem::take(&mut find.changed) {
            if let Some(row) = self.rows.get_mut(at) {
                row.clone_from(&find.rows[at]);
            }
        }
        self.rows.extend_from_slice(&find.rows[before.0..]);
        self.fit.extend_from_slice(&find.fit[before.1..]);
        self.past = find.past.clone();
        self.spoken.clone_from(&find.spoken);
        before != (self.rows.len(), self.fit.len())
    }
}

fn file() -> Option<PathBuf> {
    Some(
        storage::clips::staging()
            .ok()?
            .with_file_name("reference-searches.json"),
    )
}
fn load() -> Vec<Value> {
    let Some(bytes) = file().and_then(|p| fs::read(p).ok()) else {
        return vec![];
    };
    let mut list: Vec<Value> = serde_json::from_slice(&bytes).unwrap_or_default();
    list.retain(|v| Results::unpack(v).is_some());
    list
}
/// ほかの窓で探した分を消さないよう、読み直してから足す。
fn save(v: Value) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = file() else { return };
    let mut list = load();
    list.retain(|old| old["id"] != v["id"] && old["text"] != v["text"]);
    list.insert(0, v);
    list.truncate(PAST);
    let part = path.with_extension(format!("part-{}", std::process::id()));
    if let Ok(bytes) = serde_json::to_vec(&list)
        && fs::write(&part, bytes).is_ok()
        && fs::rename(&part, &path).is_err()
    {
        let _ = fs::remove_file(&part);
    }
}

#[derive(Default)]
pub(super) struct Net {
    seeker: Option<Seeker>,
    used: Option<Instant>,
    find: Option<Find>,
    results: Results,
    unsaved: Option<Instant>,
    history: Option<Vec<Value>>,
    /// 押して見ている一件。
    view: Option<Candidate>,
    /// 絵と、最後に使った時刻。
    pictures: BTreeMap<(String, u32), (Read, Instant)>,
    loading: Vec<((String, u32), Picture)>,
    keeping: Option<(String, thread::JoinHandle<std::io::Result<String>>)>,
    /// 棚に入れた後、作品へ足している一件の、番地と棚での番号。
    pub(super) putting: Option<(String, String)>,
    /// 探した後、まだ一件も選んでいない。広い画面では絵を並べる。
    browsing: bool,
    /// 並びを送ったか、一件を選んだ。この後は、押すまで並びを動かさない。
    pub(super) touched: bool,
    /// 棚にある物の番地と、棚での番号。
    pub(super) kept: BTreeMap<String, String>,
    failed: Option<(String, String)>,
    pub(in crate::ui) fetch: Option<Fetch>,
    #[cfg(test)]
    pub(in crate::ui) fake: Option<Arc<dyn assist::Provider>>,
}
impl Drop for Net {
    fn drop(&mut self) {
        self.stop();
        if self.unsaved.is_some() {
            save(self.results.pack());
        }
    }
}
impl Net {
    fn connect(&mut self) -> Seeker {
        self.used = Some(Instant::now());
        let new = || {
            #[cfg(test)]
            if let Some(provider) = self.fake.clone() {
                return Seeker::new(provider, vec![]);
            }
            if !outside() {
                return Seeker::new(Arc::new(assist::Script::default()), vec![]);
            }
            // 作画の依頼が残す会話と混ざらない名前にする。ここで消すのは探した会話だけ。
            Seeker::codex(assist::Settings::new(
                "theorenderer-references".into(),
                std::env::temp_dir(),
            ))
        };
        self.seeker
            .get_or_insert_with(|| new().with_order(vec![Medium::Picture, Medium::Video]))
            .clone()
    }
    /// 言葉を入れ始めた時に、先につないでおく。
    pub(super) fn prepare(&mut self) {
        if self.seeker.is_none() {
            self.connect().prepare();
        }
    }
    fn stop(&mut self) {
        if let Some(mut find) = self.find.take() {
            find.stop();
            self.results.take(&mut find);
        }
    }
    fn begin(&mut self, find: Find) {
        self.stop();
        if self.unsaved.take().is_some() {
            save(self.results.pack());
        }
        self.history = None;
        self.results = Results {
            id: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
                .to_string(),
            text: find.text.clone(),
            past: find.past.clone(),
            ..Default::default()
        };
        self.unsaved = Some(Instant::now());
        self.find = Some(find);
        self.view = None;
        self.browsing = true;
        self.touched = false;
    }
    pub(super) fn search(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let seeker = self.connect();
        self.stop();
        let past = self.results.past.clone();
        let net = outside();
        self.begin(Find::start(&seeker, text, past, net));
    }
    fn like(&mut self, c: &Candidate) -> String {
        let text = format!("「{}」に似た物", find::title(c));
        let r = &c.reference;
        let cover = r
            .cover
            .clone()
            .filter(|_| find::medium(c) == Medium::Picture);
        let get = self.getter();
        let url = c.link.url.clone();
        let like = Like {
            medium: Some(find::medium(c)),
            title: find::title(c).into(),
            author: r.author.clone().unwrap_or_default(),
            site: r.site.clone().unwrap_or_default(),
            memo: near(c).into(),
            picture: cover.map(|cover| {
                let page = url.clone();
                Arc::new(move || find::sample(&get(&cover, Some(&page), 8 * 1024 * 1024)?.1))
                    as Arc<dyn Fn() -> Option<assist::Image> + Send + Sync>
            }),
        };
        let seeker = self.connect();
        let net = outside();
        self.begin(Find::like(&seeker, &text, &url, like, net));
        text
    }
    fn getter(&self) -> Fetch {
        self.fetch.clone().unwrap_or_else(|| Arc::new(fetch))
    }
    /// 棚に入れ終わった時は、棚での番号を返す。
    pub(super) fn poll(&mut self, ctx: &eframe::egui::Context) -> Option<String> {
        let mut kept = None;
        let mut waiting = false;
        if let Some(find) = &mut self.find {
            find.poll(self.seeker.as_ref());
            self.used = Some(Instant::now());
            if self.results.take(find) {
                self.unsaved.get_or_insert_with(Instant::now);
            }
            if find.done() {
                self.results.problem = find.problem.take();
                self.find = None;
                // 最後の言葉と会話も残す。
                self.unsaved = Some(Instant::now());
            }
            waiting = true;
        } else if self.used.is_some_and(|at| at.elapsed() > IDLE) {
            self.seeker = None;
            self.used = None;
        }
        // 途中で落ちても残るよう、届いている間も時々書く。
        if self
            .unsaved
            .is_some_and(|at| self.find.is_none() || at.elapsed() > Duration::from_secs(5))
        {
            self.unsaved = None;
            self.history = None;
            let v = self.results.pack();
            thread::spawn(move || save(v));
        }
        for (key, job) in std::mem::take(&mut self.loading) {
            if job.is_finished() {
                let picture = job.join().ok().flatten().map_or_else(
                    || Err(Instant::now()),
                    |p| Ok(ctx.load_texture("ネットの絵", p, TextureOptions::LINEAR)),
                );
                self.pictures.insert(key, (picture, Instant::now()));
                self.release(ROOM);
                ctx.request_repaint();
            } else {
                self.loading.push((key, job));
            }
        }
        if self.keeping.as_ref().is_some_and(|k| k.1.is_finished()) {
            let (url, job) = self.keeping.take().unwrap();
            match job
                .join()
                .unwrap_or_else(|_| Err(std::io::Error::other("資料棚を開けません")))
            {
                Ok(id) => {
                    self.kept.insert(url.clone(), id.clone());
                    self.putting = Some((url, id.clone()));
                    kept = Some(id);
                }
                Err(e) => self.failed = Some((url, format!("残せませんでした。{e}"))),
            }
            ctx.request_repaint();
        }
        if waiting || !self.loading.is_empty() || self.keeping.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        kept
    }
    /// 今出している絵は残す。手放した絵は、また見る時に読み直す。
    fn release(&mut self, room: usize) {
        let mut list: Vec<_> = self
            .pictures
            .iter()
            .filter_map(|(key, (p, used))| Some((*used, p.as_ref().ok()?.byte_size(), key.clone())))
            .collect();
        let mut total: usize = list.iter().map(|p| p.1).sum();
        list.sort();
        for (used, size, key) in list {
            if total <= room || used.elapsed() < Duration::from_secs(2) {
                break;
            }
            self.pictures.remove(&key);
            total -= size;
        }
    }
    /// 読めた絵を返す。まだなら読み始める。
    fn picture(&mut self, url: &str, page: &str, side: u32) -> Option<TextureHandle> {
        let key = (url.to_owned(), side);
        match self.pictures.get_mut(&key) {
            Some((Ok(texture), used)) => {
                *used = Instant::now();
                return Some(texture.clone());
            }
            Some((Err(at), _)) if at.elapsed() < AGAIN => return None,
            _ => (),
        }
        if self.loading.iter().any(|(k, _)| *k == key)
            || self.loading.len() >= AT_ONCE + usize::from(side == LARGE)
            || theo_core::priority::drawing_here()
        {
            return None;
        }
        let (get, url, page) = (self.getter(), url.to_owned(), page.to_owned());
        let job = thread::spawn(move || {
            theo_core::priority::background();
            let limit = if side == LARGE { 45 } else { 8 } * 1024 * 1024;
            decode(&get(&url, Some(&page), limit)?.1, side)
        });
        self.loading.push((key, job));
        None
    }
    /// 一覧の小さな絵。Noneは、絵が無いか読めない物。
    pub(super) fn cover(&mut self, url: Option<&str>, page: &str) -> Option<thumbnails::Cover> {
        self.sized(url, page, SMALL)
    }
    fn sized(&mut self, url: Option<&str>, page: &str, side: u32) -> Option<thumbnails::Cover> {
        let url = url.filter(|u| u.starts_with("https://"))?;
        let ready = self.picture(url, page, side);
        let failed = matches!(
            self.pictures.get(&(url.to_owned(), side)),
            Some((Err(_), _))
        );
        (!failed).then_some(ready)
    }
    /// 見ている一件の絵。大きい絵が届くまでは、一覧の絵を出す。
    pub(super) fn shown(&mut self) -> Option<TextureHandle> {
        let c = self.view.clone()?;
        let (r, page) = (&c.reference, &c.link.url);
        let Some(whole) = r.picture.as_deref() else {
            return self.large(r.cover.as_deref(), page);
        };
        if let Some(texture) = self.picture(whole, page, LARGE) {
            return Some(texture);
        }
        let key = (whole.to_owned(), LARGE);
        // 元の絵が読めない時だけ、一覧の絵を大きく読み直す。
        if matches!(self.pictures.get(&key), Some((Err(_), _))) {
            self.large(r.cover.as_deref(), page)
        } else {
            self.small(r.cover.as_deref()?, page)
        }
    }
    pub(super) fn large(&mut self, url: Option<&str>, page: &str) -> Option<TextureHandle> {
        let url = url.filter(|u| u.starts_with("https://"))?;
        self.picture(url, page, LARGE)
            .or_else(|| self.small(url, page))
    }
    /// 一覧に出ている絵。
    fn small(&mut self, url: &str, page: &str) -> Option<TextureHandle> {
        let middle = self.pictures.get(&(url.to_owned(), MIDDLE));
        middle
            .and_then(|m| m.0.as_ref().ok().cloned())
            .or_else(|| self.picture(url, page, SMALL))
    }
    pub(super) fn title(&self) -> Option<&str> {
        self.view.as_ref().map(find::title)
    }
    pub(super) fn viewing(&self) -> bool {
        self.view.is_some()
    }
    pub(super) fn close(&mut self) {
        self.view = None;
        self.browsing = false;
    }
    /// 見つかった物の並びへ戻る。
    fn back(&mut self) {
        self.view = None;
        self.browsing = true;
    }
    fn saving(&self, url: &str) -> bool {
        self.keeping.as_ref().is_some_and(|k| k.0 == url)
            || self.putting.as_ref().is_some_and(|k| k.0 == url)
    }
    /// 自分の棚を探し直すための、AIが直した言葉。
    pub(super) fn spoken(&self, words: &str) -> &[String] {
        if words.trim() == self.results.text {
            &self.results.spoken
        } else {
            &[]
        }
    }
    pub(super) fn has_rows(&self) -> bool {
        self.find.is_some() || !self.results.rows.is_empty() || !self.results.fit.is_empty()
    }
}

fn store(c: &Candidate, words: &str, get: &Fetch) -> std::io::Result<String> {
    let mut r = c.reference.clone();
    r.url = Some(c.link.url.clone());
    r.title.get_or_insert_with(|| find::title(c).into());
    r.medium = Some(find::medium(c));
    r.site.get_or_insert_with(|| c.link.name.clone());
    r.found.get_or_insert_default().words = Some(words.to_owned()).filter(|w| !w.is_empty());
    if let Some(at) = c.link.start.filter(|at| *at > 0.) {
        r.moments.push(references::Moment {
            at,
            ..Default::default()
        });
    }
    // 絵そのものを残す。読めなければ一覧の絵、それも読ませないサイトでは題とリンクだけにする。
    let picture = [&r.picture, &r.cover]
        .into_iter()
        .flatten()
        .filter(|_| r.medium == Some(Medium::Picture))
        .find_map(|url| get(url, r.url.as_deref(), 45 * 1024 * 1024));
    let body = match &picture {
        Some((ext, bytes)) => Body::Bytes { ext, bytes },
        None => Body::Link,
    };
    let shelf = storage::clips::open_shelf()?;
    let kept = references::keep(&shelf, &r, body);
    kept.map(|k| k.id)
        .map_err(|_| std::io::Error::other("資料棚に書き込めません"))
}

/// 探す欄のすぐ下。探す前は頼む所、探している間は進み具合、終わったら件数を出す。
pub(super) fn bar(s: &mut State, ui: &mut Ui) {
    if s.search.net_words().is_none() {
        return;
    }
    if std::mem::take(&mut s.search.began) {
        s.net.prepare();
    }
    let words = s.search.net_words().unwrap_or_default().trim().to_owned();
    let mut ask = std::mem::take(&mut s.search.submit);
    let net = &mut s.net;
    let same = !words.is_empty() && words == net.results.text;
    if !net.touched {
        net.results.lifted = net.results.fit.len();
    }
    // 出す物が無い時は、行の高さも取らない。
    let quiet = net.find.is_none()
        && net.results.problem.is_none()
        && net.results.lifted == net.results.fit.len()
        && !(net.results.rows.is_empty() && net.results.fit.is_empty());
    let empty = words.is_empty() && net.history.get_or_insert_with(load).is_empty();
    if !ask && (same && quiet || empty) {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if words.is_empty() {
            let history = net.history.get_or_insert_with(load);
            if history.is_empty() {
                return;
            }
            let mut open = None;
            ui.menu_button("前に探した言葉", |ui| {
                ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                    for v in history.iter() {
                        let text = external::short(v["text"].as_str().unwrap_or_default());
                        if ui.button(text).clicked() {
                            open = Results::unpack(v);
                            ui.close();
                        }
                    }
                });
            });
            if let Some(results) = open {
                net.stop();
                if net.unsaved.take().is_some() {
                    save(net.results.pack());
                }
                s.search.fill(&results.text);
                net.results = results;
                net.back();
            }
            return;
        }
        if !same {
            ask |= ui.button("ネットで探す").clicked();
        }
        if let Some(find) = &net.find {
            if !same {
                return;
            }
            if ui.button("やめる").clicked() {
                net.stop();
                net.unsaved = Some(Instant::now());
                return;
            }
            ui.label(format!("探しています　{} 秒", find.elapsed().as_secs()));
        } else if same {
            match &net.results.problem {
                Some(problem) => {
                    let said = match problem {
                        Problem::Busy => "混んでいて届かない絵があります".to_owned(),
                        Problem::Ai(e) => e.words(None).what.trim_end_matches('。').to_owned(),
                    };
                    ui.label(said);
                    ask |= ui.button("もう一度").clicked();
                }
                None if net.results.rows.is_empty() && net.results.fit.is_empty() => {
                    ui.label("ネットでは見つかりませんでした");
                    ask |= ui.button("もう一度").clicked();
                }
                None => (),
            }
        }
        let left = net.results.fit.len() - net.results.lifted;
        if same && left > 0 && ui.button(format!("合う物{left}件を上へ")).clicked() {
            net.results.lifted = net.results.fit.len();
        }
    });
    if ask {
        s.net.search(&words);
    }
}

/// 見つかった物を、広い所に絵で並べている。
pub(super) fn showing(s: &State) -> bool {
    s.net.browsing && !s.net.viewing() && s.reading.is_none() && has_results(s)
}
fn has_results(s: &State) -> bool {
    s.search.net_words().is_some_and(|w| !w.trim().is_empty()) && s.net.has_rows()
}
/// 作品にある物の、棚での番号。
fn in_work(p: &Project) -> BTreeSet<String> {
    p.items(K::Reference)
        .filter_map(|i| storage::clips::clip_id(p, i))
        .collect()
}
fn about(s: &State, c: &Candidate) -> String {
    if s.net.kept.contains_key(&c.link.url) {
        format!("資料にあります・{}", describe(c))
    } else {
        describe(c)
    }
}
fn tip(hit: Response, c: &Candidate) -> Response {
    if near(c).is_empty() {
        hit
    } else {
        hit.on_hover_text(near(c))
    }
}

/// 手元の資料の下に続ける一覧。上に出ている物は、二つ目として出さない。
pub(super) fn rows(s: &mut State, ui: &mut Ui, above: &BTreeSet<String>) -> bool {
    if !has_results(s) {
        return false;
    }
    let mut list: Vec<Candidate> = s.net.results.order().into_iter().cloned().collect();
    list.retain(|c| {
        let kept = s.net.kept.get(&c.link.url);
        kept.is_none_or(|id| !above.contains(id))
    });
    if list.is_empty() {
        return true;
    }
    ui.strong("ネット");
    for c in list {
        let url = c.link.url.as_str();
        let selected = s.net.view.as_ref().is_some_and(|v| v.link.url == url);
        let title = external::short(find::title(&c));
        let about = about(s, &c);
        let width = ui.available_width();
        let next = Rect::from_min_size(
            ui.cursor().min,
            vec2(width, thumbnails::row_height(width, s.thumbs.compact)),
        );
        let cover = if ui.is_rect_visible(next) {
            s.net.cover(c.reference.cover.as_deref(), url)
        } else {
            Some(None)
        };
        let kind = medium(find::medium(&c));
        let hit = ui
            .push_id(("net", url), |ui| {
                let source = thumbnails::Source::Net(cover, kind);
                s.thumbs
                    .row(ui, &title, &about, selected, Some((url, source)))
            })
            .inner;
        if tip(hit, &c).clicked() {
            s.look(c);
        }
    }
    ui.add(Label::new(RichText::new(CREDIT).small().weak()).wrap());
    true
}

/// 見つかった物を、絵を見比べられる大きさで並べる。
pub(super) fn grid(s: &mut State, ui: &mut Ui) {
    const GAP: f32 = 8.;
    let list: Vec<Candidate> = s.net.results.order().into_iter().cloned().collect();
    let output = ScrollArea::vertical()
        .id_salt(("net-grid", &s.net.results.id))
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            // 右端の絵に、上下に送る棒を重ねない。
            let room = ui.available_width() - 12.;
            let columns = ((room + GAP) / (220. + GAP)).floor().max(2.);
            let wide = ((room - GAP * (columns - 1.)) / columns).floor();
            let size = vec2(wide, (wide * 0.72).round() + 46.);
            let mut chosen = None;
            #[cfg(feature = "replay")]
            let mut number = 0;
            for line in list.chunks(columns as usize) {
                ui.horizontal(|ui| {
                    for c in line {
                        let id = ui.scope_id().with(("net-cell", &c.link.url));
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let hit = ui.interact(rect, id, Sense::click());
                        let title = external::short(find::title(c));
                        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &title));
                        // 何が届くか分からない台本でも、何番目かで押せるようにする。
                        #[cfg(feature = "replay")]
                        {
                            number += 1;
                            let name = format!("見つかった物{number}");
                            hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                        }
                        if ui.is_rect_visible(rect) {
                            let about = about(s, c);
                            cell(s, ui, rect, &hit, c, &title, &about);
                        }
                        if tip(hit, c).clicked() {
                            chosen = Some(c.clone());
                        }
                    }
                });
            }
            if !list.is_empty() {
                ui.label(RichText::new(CREDIT).small().weak());
            }
            chosen
        });
    s.net.touched |= output.state.clamped_offset().y > 1.;
    if let Some(c) = output.inner {
        s.look(c);
    }
}
fn cell(
    s: &mut State,
    ui: &Ui,
    rect: Rect,
    hit: &Response,
    c: &Candidate,
    title: &str,
    about: &str,
) {
    let style = ui.style().interact(hit);
    let ink = style.text_color();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 4., style.weak_bg_fill);
    let area = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 46.));
    painter.rect_filled(area, 4., Color32::from_gray(46));
    let cover = s
        .net
        .sized(c.reference.cover.as_deref(), &c.link.url, MIDDLE);
    if let Some(Some(texture)) = &cover {
        let size = texture.resolution_vec2();
        let scale = (area.width() / size.x).min(area.height() / size.y);
        painter.image(
            texture.id(),
            Rect::from_center_size(area.center(), size * scale),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        // 絵が無い物は、種類で見分ける。
        let words = cover.map_or(medium(find::medium(c)), |_| "…");
        let font = FontId::proportional(14.);
        painter.text(
            area.center(),
            Align2::CENTER_CENTER,
            words,
            font,
            Color32::WHITE,
        );
    }
    for (line, y, size) in [(title, 13., 14.), (about, 33., 12.)] {
        let font = FontId::proportional(size);
        let mut job = eframe::egui::text::LayoutJob::simple_singleline(line.to_owned(), font, ink);
        job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(rect.width() - 14.);
        let galley = painter.layout_job(job);
        let top = area.bottom() + y - galley.size().y * 0.5;
        painter.galley(pos2(rect.left() + 7., top), galley, ink);
    }
}
impl State {
    fn look(&mut self, c: Candidate) {
        self.play = false;
        self.study.cancel();
        self.message.clear();
        self.put_aside();
        self.reading = None;
        self.net.failed = None;
        self.net.touched = true;
        self.net.view = Some(c);
    }
}

/// 見ている一件の、残す、開く、似た物を探す。横の列では、題は上の行に出ている。
pub(super) fn card(d: &Doc, s: &mut State, ui: &mut Ui, wide: bool) {
    let Some(c) = s.net.view.clone() else { return };
    let url = c.link.url.clone();
    if wide {
        let title = RichText::new(external::short(find::title(&c)));
        ui.add(Label::new(title.strong().heading()).wrap());
    }
    if wide {
        ui.add(Label::new(describe(&c)).truncate());
    }
    if wide && !near(&c).is_empty() {
        ui.add(Label::new(external::short(near(&c))).wrap());
    }
    let kept = s.net.kept.get(&url).cloned();
    let here = kept
        .as_ref()
        .is_some_and(|id| in_work(d.editor.project()).contains(id));
    ui.horizontal_wrapped(|ui| {
        if s.net.saving(&url) {
            ui.add_enabled(false, Button::new("残しています…"));
        } else if here {
            ui.add_enabled(false, Button::new("資料にあります"));
        } else if ui
            .add_enabled(
                !s.busy() && s.net.keeping.is_none(),
                Button::new(if kept.is_some() {
                    USE
                } else {
                    "資料に残す"
                }),
            )
            .clicked()
        {
            s.net.failed = None;
            if let Some(id) = kept {
                s.net.putting = Some((url.clone(), id.clone()));
                use_shelf(d, s, id);
            } else {
                let (c, words, get) = (c.clone(), s.net.results.text.clone(), s.net.getter());
                s.net.keeping = Some((url.clone(), thread::spawn(move || store(&c, &words, &get))));
            }
        }
        let mut alike = false;
        let mut more = |ui: &mut Ui| {
            research::open(ui, &url, "ページを開く");
            alike = ui.button("似た物を探す").clicked();
        };
        // 横の列では、結果の並びに高さを残す。
        if wide {
            more(ui);
        } else {
            ui.menu_button("…", more);
        }
        if alike {
            let text = s.net.like(&c);
            s.search.fill(&text);
        }
    });
    if let Some((at, why)) = &s.net.failed
        && *at == url
    {
        ui.colored_label(RED, why);
    }
}
/// 下の言葉とボタンが隠れない大きさで絵を出す。
pub(super) fn draw(ui: &mut Ui, texture: &TextureHandle) {
    let size = texture.resolution_vec2();
    let room = vec2(
        ui.available_width(),
        (ui.ctx().content_rect().bottom() - ui.cursor().top() - 170.).max(120.),
    );
    let scale = (room.x / size.x).min(room.y / size.y).min(2.);
    ui.add(eframe::egui::Image::new((texture.id(), size * scale)));
}
/// 広い画面の右側。
pub(super) fn detail(d: &Doc, s: &mut State, ui: &mut Ui) {
    if has_results(s) && ui.button("‹ 見つかった物").clicked() {
        s.net.back();
        return;
    }
    ScrollArea::vertical().id_salt("net-detail").show(ui, |ui| {
        if let Some(texture) = s.net.shown() {
            draw(ui, &texture);
        }
        card(d, s, ui, true);
    });
}

#[cfg(all(feature = "replay", not(test)))]
impl State {
    /// 探し終わるまではNone。終わったら、数と時間と画面の文を返す。
    pub(in crate::ui) fn net_report(&self) -> Option<String> {
        let net = &self.net;
        if net.find.is_some() || !net.loading.is_empty() || net.results.text.is_empty() {
            return None;
        }
        let problem = match &net.results.problem {
            None => String::new(),
            Some(Problem::Busy) => "混雑".into(),
            Some(Problem::Ai(e)) => e.words(None).what,
        };
        let pictures = net.pictures.values().filter(|p| p.0.is_ok()).count();
        Some(format!(
            "{}件、合う物{}件、読めた絵{pictures}枚　{problem}",
            net.results.order().len(),
            net.results.fit.len(),
        ))
    }
}

#[cfg(test)]
impl State {
    pub(in crate::ui) fn pose_net(&mut self, provider: Arc<dyn assist::Provider>, fetch: Fetch) {
        self.net.fake = Some(provider);
        self.net.fetch = Some(fetch);
    }
    /// 公開の検索から届いた物として並べる。
    pub(in crate::ui) fn pose_found(&mut self, rows: &[Value], fit: &[Value]) {
        self.net.results.problem = None;
        self.net.results.rows.extend(rows.iter().filter_map(unpack));
        self.net.results.fit.extend(fit.iter().filter_map(unpack));
    }
    /// 本物の棚を読み直す。
    pub(in crate::ui) fn read_shelf(&mut self) {
        self.shelf = None;
        self.checked = 0.;
    }
    pub(in crate::ui) fn pose_unsaved(&mut self) {
        self.net.unsaved = Some(Instant::now());
    }
    pub(in crate::ui) fn net_idle(&self) -> bool {
        self.net.find.is_none() && self.net.loading.is_empty() && self.net.keeping.is_none()
    }
    pub(in crate::ui) fn net_titles(&self) -> Vec<String> {
        let order = self.net.results.order().into_iter();
        order.map(|c| find::title(c).to_owned()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_seen_long_ago_are_released_first() {
        let ctx = eframe::egui::Context::default();
        let mut net = Net::default();
        let now = Instant::now();
        for (name, ago) in [("古い", 30), ("前の", 20), ("今の", 0)] {
            let image = ColorImage::filled([10, 10], Color32::WHITE);
            let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
            let used = now.checked_sub(Duration::from_secs(ago)).unwrap();
            net.pictures
                .insert((name.into(), SMALL), (Ok(texture), used));
        }
        let left = |net: &Net| net.pictures.keys().map(|k| k.0.clone()).collect::<Vec<_>>();
        net.release(1200);
        assert_eq!(left(&net).len(), 3);
        net.release(800);
        assert!(!left(&net).contains(&"古い".into()));
        assert_eq!(left(&net).len(), 2);
        // 見ている絵は、足りなくても残す。
        net.release(0);
        assert_eq!(left(&net), ["今の"]);
    }

    #[test]
    fn the_picture_itself_is_kept_and_the_small_one_only_when_it_cannot_be_read() {
        storage::clips::staging().unwrap();
        // 覚えておいた結果を開き直した後でも、同じように残せる。
        let candidate = |n: u32| {
            let at = |name| format!("https://gallery.example/{}/{n}{name}", std::process::id());
            let v = json!({"url":at(""),"medium":"picture","title":"架空の丘",
                "cover":at("-small.png"),"picture":at("-whole.png")});
            unpack(&pack(&unpack(&v).unwrap())).unwrap()
        };
        let kept = |n, readable: &'static str| {
            let get: Fetch = Arc::new(move |url, _, _| {
                let side = if url.contains("whole") { 40 } else { 4 };
                let mut out = std::io::Cursor::new(vec![]);
                image::RgbImage::new(side, side)
                    .write_to(&mut out, image::ImageFormat::Png)
                    .unwrap();
                url.contains(readable)
                    .then(|| ("png".into(), out.into_inner()))
            });
            let id = store(&candidate(n), "", &get).unwrap();
            let shelf = storage::clips::open_shelf().unwrap();
            let mut bytes = vec![];
            std::io::Read::read_to_end(&mut shelf.source(&id).unwrap(), &mut bytes).unwrap();
            image::load_from_memory(&bytes).unwrap().width()
        };
        assert_eq!(kept(1, ".png"), 40);
        assert_eq!(kept(2, "small"), 4);
    }
}
