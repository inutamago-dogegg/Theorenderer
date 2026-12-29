use super::*;
use parts::Part;
use std::{
    collections::BTreeSet,
    sync::{
        Condvar, Mutex, RwLock, Weak,
        atomic::{AtomicU64, Ordering},
    },
};
pub use theocore::history::Reason;
use theocore::history::{self, Files, History, Options};
#[cfg(test)]
mod tests;
mod tiles;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Reading,
    BeforePack,
    AfterPack,
    BeforePoint,
    AfterPoint,
    BeforeRemove,
    AfterRemove,
}
type Check<'a> = dyn FnMut(Stage) -> Result<()> + 'a;
type Cache = BTreeMap<usize, (Tile, String)>;
// 今の絵や、ほかで表示中の時点が持つ画素は、読み直さずに使う。
type Shared = Arc<Mutex<BTreeMap<String, Weak<Vec<Pixel>>>>>;
#[derive(Default)]
pub(super) struct Snapshot {
    raw: Files,
    previous: Cache,
    current: Cache,
    pixels: BTreeMap<String, Tile>,
}
fn key(f: &Part) -> String {
    format!("{}/{}", f.kind, f.hash)
}
impl Snapshot {
    pub(super) fn text(&mut self, f: &Part, data: &[u8]) -> Result<()> {
        self.raw.insert(
            key(f),
            std::str::from_utf8(data).map_err(Error::other)?.into(),
        );
        Ok(())
    }
    pub(super) fn tile(&mut self, t: &Tile) -> Result<String> {
        require(t.len() == 4096)?;
        let ptr = Arc::as_ptr(t) as usize;
        if let Some((_, h)) = self.current.get(&ptr) {
            return Ok(h.clone());
        }
        let hash = self
            .previous
            .get(&ptr)
            .filter(|(old, _)| Arc::ptr_eq(old, t))
            .map(|(_, h)| h.clone())
            .unwrap_or_else(|| digest(t.as_flattened()));
        self.current.insert(ptr, (t.clone(), hash.clone()));
        self.pixels.entry(hash.clone()).or_insert_with(|| t.clone());
        Ok(hash)
    }
    fn build(&mut self, root: &Path, p: &Project) -> Result<()> {
        p.validate().map_err(Error::other)?;
        let projected = clips::past(p)?;
        let (header, parts) = parts::split_into(root, &projected, Some(self))?;
        let mut json = serde_json::to_value(header)?;
        let fields = json.as_object_mut().ok_or_else(|| Error::other(BAD))?;
        for k in ["project_id", "revision", "name"] {
            fields.remove(k);
        }
        let header = serde_json::json!({
            "version":1, "project":json, "extra":p.manifest_extra, "parts":parts
        });
        self.raw
            .insert("header".into(), serde_json::to_string(&header)?);
        self.raw.insert(
            "motion".into(),
            serde_json::to_string(&Keys {
                kind: "tracks".into(),
                version: 1,
                keys: parts::index_motion(p),
            })?,
        );
        for layer in &p.layers {
            let mut table = BTreeMap::new();
            for (&pos, t) in &layer.tiles {
                table.insert(pos, self.tile(t)?);
            }
            self.raw.insert(
                format!("pixels/{}", layer.id),
                serde_json::to_string(&table)?,
            );
        }
        Ok(())
    }
}
fn field<'a>(raw: &'a Files, name: &str) -> Result<&'a str> {
    raw.get(name)
        .map(String::as_str)
        .ok_or_else(|| Error::other(BAD))
}
#[derive(Deserialize)]
struct Header {
    project: serde_json::Value,
    extra: Extra,
    parts: Vec<Part>,
}
fn header(raw: &Files) -> Result<Header> {
    let data = field(raw, "header")?;
    match serde_json::from_str::<serde_json::Value>(data)?["version"].as_u64() {
        Some(1) => {}
        Some(_) => return Err(Error::other(NEW)),
        None => return Err(Error::other(BAD)),
    }
    let h: Header = serde_json::from_str(data)?;
    require(h.project.is_object())?;
    Ok(h)
}
// 掃除のたびに全時点の絵を組み立てると何分もかかるので、文字の表だけから参照先を集める。
fn mentions(raw: &Files, assets: &mut BTreeSet<String>) -> Result<BTreeSet<String>> {
    let mut tiles = BTreeSet::new();
    for f in header(raw)?.parts {
        match f.kind.as_str() {
            "pictures" => {
                tiles.insert(f.hash);
            }
            "assets" => {
                assets.insert(f.hash);
            }
            _ => {
                field(raw, &key(&f))?;
            }
        }
    }
    for (_, table) in raw.iter().filter(|(k, _)| k.starts_with("pixels/")) {
        tiles.extend(serde_json::from_str::<BTreeMap<u64, String>>(table)?.into_values());
    }
    Ok(tiles)
}
fn decode(
    root: &Path,
    raw: &Files,
    index: &tiles::Index,
    shared: &Shared,
    now: &Project,
) -> Result<Project> {
    let mut h = header(raw)?;
    h.project["name"] = now.name.as_str().into();
    let mut p: Project = serde_json::from_value(h.project)?;
    p.project_id.clone_from(&now.project_id);
    p.revision = now.revision;
    p.manifest_extra = h.extra;
    let motion = field(raw, "motion")?.as_bytes();
    version(motion)?;
    p.motion = decode_keys(motion)?;
    for f in &h.parts {
        if f.kind == "assets" {
            AssetFile::new(f.path(root)?, f.hash.clone(), f.len).open_verified()?;
        }
    }
    let mut files = tiles::Files::new();
    parts::load_from(
        root,
        &mut p,
        &h.parts,
        |f| {
            if f.kind == "pictures" {
                require(f.len == 16384)?;
                return index.read(&f.hash, &mut files);
            }
            let data = field(raw, &key(f))?.as_bytes();
            require(data.len() as u64 == f.len && digest(data) == f.hash)?;
            Ok(data.to_vec())
        },
        true,
    )?;
    p.motion.sort();
    require(
        p.width > 0
            && p.height > 0
            && p.width.checked_mul(p.height).is_some()
            && !p.layers.is_empty(),
    )?;
    let mut ids = BTreeSet::new();
    let sizes: BTreeMap<_, _> = p
        .stage_ids()
        .into_iter()
        .map(|s| (s, p.stage_size(s)))
        .collect();
    for layer in &mut p.layers {
        let &(w, h) = sizes.get(&layer.stage).ok_or_else(|| Error::other(BAD))?;
        require(layer.id > 0 && layer.id < p.next && ids.insert(layer.id))?;
        let table: BTreeMap<u64, String> =
            serde_json::from_str(field(raw, &format!("pixels/{}", layer.id))?)?;
        for (pos, hash) in table {
            require((pos as u32) < w.div_ceil(SIDE) && (pos >> 32) < u64::from(h.div_ceil(SIDE)))?;
            let known = shared.lock().unwrap().get(&hash).and_then(Weak::upgrade);
            let tile = match known {
                Some(tile) => tile,
                None => {
                    let data = index.read(&hash, &mut files)?;
                    let tile = Arc::new(data.as_chunks::<4>().0.to_vec());
                    shared.lock().unwrap().insert(hash, Arc::downgrade(&tile));
                    tile
                }
            };
            layer.tiles.insert(pos, tile);
        }
    }
    p.next = p.next.max(now.next);
    p.motion.last_id = p.motion.last_id.max(now.motion.last_id);
    for (&k, &n) in &now.issued {
        let high = p.issued.entry(k).or_default();
        *high = (*high).max(n);
    }
    p.workspace = now.workspace.clone();
    if !ids.contains(&p.workspace.selected) {
        let stage = now.selected_stage();
        let selected = p.layers_in(stage).next().unwrap_or(&p.layers[0]).id;
        p.workspace.selected = selected;
    }
    p.validate().map_err(Error::other)?;
    Ok(p)
}

#[derive(Clone)]
pub struct Past {
    root: PathBuf,
    history: History,
    // 掃除の間だけ、読む側を待たせる。残す時は新しいファイルを足すだけなので待たせない。
    gate: Arc<RwLock<()>>,
    pixels: Shared,
    pub(super) offset: Arc<Mutex<Option<i32>>>,
    pub(super) notice: Arc<Mutex<Option<String>>>,
    pub(super) work: Arc<Work>,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Doing {
    #[default]
    Nothing,
    Keeping,
    Cleaning,
}
/// 書く側が今していること。保存の返事は先に返すので、閉じる側はこれを見て待つ。
#[derive(Default)]
pub(super) struct Work {
    doing: Mutex<Doing>,
    changed: Condvar,
    // 頼まれた仕事の数と、閉じる合図。どちらかがあれば整理をやめる。
    pub(super) wanted: AtomicU64,
    kept: AtomicU64,
}
impl Work {
    pub(super) fn begin(self: &Arc<Self>, doing: Doing) -> Busy {
        *self.doing.lock().unwrap() = doing;
        Busy(self.clone())
    }
    pub(super) fn wait(&self) {
        let doing = self.doing.lock().unwrap();
        drop(
            self.changed
                .wait_while(doing, |d| *d != Doing::Nothing)
                .unwrap(),
        );
    }
}
pub(super) struct Busy(Arc<Work>);
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.kept.fetch_add(1, Ordering::SeqCst);
        *self.0.doing.lock().unwrap() = Doing::Nothing;
        self.0.changed.notify_all();
    }
}
pub struct Entry {
    pub id: String,
    pub time: Option<u64>,
    pub reason: Option<Reason>,
}
impl Past {
    fn new(root: PathBuf, options: Options) -> Self {
        Self {
            history: History::new(&root.join("history"), |_| false, options),
            root,
            gate: Arc::default(),
            pixels: Arc::default(),
            offset: Arc::default(),
            notice: Arc::default(),
            work: Arc::default(),
        }
    }
    /// 前の形を残している途中か。作品を閉じる時は、これが終わるまで待つ。
    pub fn keeping(&self) -> bool {
        *self.work.doing.lock().unwrap() == Doing::Keeping
    }
    /// 残すか整理するたびに増える。一覧を読み直す合図に使う。
    pub fn revision(&self) -> u64 {
        self.work.kept.load(Ordering::SeqCst)
    }
    fn reader(&self) -> Result<history::Reader> {
        // 書き手の検証結果で索引を修復しないよう、閲覧は別のセッションで行う。
        History::new(&self.root.join("history"), |_| false, Options::default())
            .reader()
            .map_err(Error::other)
    }
    /// 時点の記録だけを読む。絵が読めるかは `read` で確かめる。
    pub fn list(&self) -> Result<Vec<Entry>> {
        let _guard = self.gate.read().unwrap();
        Ok(self
            .reader()?
            .list()
            .into_iter()
            .map(|e| {
                let point = e.point.ok();
                Entry {
                    id: e.id,
                    time: point.as_ref().map(|p| p.time),
                    reason: point.map(|p| p.reason),
                }
            })
            .collect())
    }
    pub fn read(&self, id: &str, current: &Project) -> Result<Project> {
        let _guard = self.gate.read().unwrap();
        let raw = self.reader()?.read(id, None).map_err(Error::other)?;
        decode(
            &self.root,
            &raw,
            &tiles::Index::open(&self.root)?,
            &self.pixels,
            current,
        )
    }
    pub fn size(&self) -> u64 {
        let _guard = self.gate.read().unwrap();
        ["history", "history-tiles"]
            .into_iter()
            .map(|dir| {
                let path = self.root.join(dir);
                if super::tiles::local(&path).is_err() {
                    return 0;
                }
                fs::read_dir(path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|e| {
                        super::tiles::local(&e.path()).ok()?;
                        e.metadata().ok().filter(|m| m.is_file()).map(|m| m.len())
                    })
                    .sum::<u64>()
            })
            .sum()
    }
    pub fn used_assets(&self) -> Result<BTreeSet<String>> {
        let _guard = self.gate.read().unwrap();
        if self.reader()?.missing() {
            return Ok(BTreeSet::new());
        }
        let mut assets = BTreeSet::new();
        self.references(&mut assets)?;
        Ok(assets)
    }
    fn references(&self, assets: &mut BTreeSet<String>) -> Result<BTreeSet<String>> {
        self.references_with(assets, &mut |_| Ok(()))
    }
    fn references_with(
        &self,
        assets: &mut BTreeSet<String>,
        check: &mut Check<'_>,
    ) -> Result<BTreeSet<String>> {
        // 参照の切れた文字の束の破損も、今回の走査で拾う。
        let scan = History::new(&self.root.join("history"), |_| false, Options::default());
        let mut stopped = None;
        let used = scan.used_blobs(|raw| {
            check(Stage::Reading)
                .map_err(|e| stopped = Some(e))
                .and_then(|()| mentions(raw, assets).map_err(|e| stopped = Some(e)))
                .map_err(|()| history::Error::Corrupt(BAD.into()))
        });
        // やめた時は、壊れていた時と分けられるように、元の理由を返す。
        if let Some(e) = stopped {
            return Err(e);
        }
        let used = used.map_err(Error::other)?;
        if let Some(error) = scan.take_warning() {
            return Err(Error::other(error));
        }
        Ok(used)
    }
    fn clean(&self, offset: i32, check: &mut Check<'_>) -> Result<()> {
        // 時点を間引く前に、画素の束を全部ほどき、全時点の参照先があることを確かめる。
        // 書くのはこの処理だけなので、確かめる間は一覧と読み出しを待たせない。
        let mut index = tiles::Index::verified(&self.root, check)?;
        index.contains(&self.references_with(&mut BTreeSet::new(), check)?)?;
        check(Stage::Reading)?;
        {
            let _guard = self.gate.write().unwrap();
            self.history.prune(offset).map_err(Error::other)?;
        }
        // ここでやめても、使わない画素が残るだけで、次の整理で消える。
        let used = self.references_with(&mut BTreeSet::new(), check)?;
        let _guard = self.gate.write().unwrap();
        index.clean(&self.root, &used, check)
    }
}

pub(super) fn used_assets(root: &Path) -> Result<BTreeSet<String>> {
    Past::new(root.into(), Options::default()).used_assets()
}

/// 戻せずに残していく案や資料がある時の印。名前のある時点は間引かれない。
pub(super) fn left_name(left: &[(Id, String)]) -> Option<String> {
    (!left.is_empty()).then(|| "戻せない案や資料があります".into())
}

pub(super) struct Recorder {
    pub(super) past: Past,
    pub(super) initial: Option<Project>,
    cache: Cache,
    index: Option<tiles::Index>,
    cleaned: bool,
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
    interval: u64,
    start: Option<u64>,
}
impl Recorder {
    pub(super) fn new(root: PathBuf, initial: Option<Project>, options: Options) -> Self {
        Self {
            initial,
            now: options.now.clone(),
            interval: options.interval,
            past: Past::new(root, options),
            cache: Cache::new(),
            index: None,
            cleaned: false,
            start: None,
        }
    }
    pub(super) fn record(&mut self, p: &Project, reason: Reason) -> Result<()> {
        self.record_named(p, reason, None)
    }
    pub(super) fn record_named(
        &mut self,
        p: &Project,
        reason: Reason,
        name: Option<String>,
    ) -> Result<()> {
        self.record_with(p, reason, name, &mut |_| Ok(()))
    }
    fn record_with(
        &mut self,
        p: &Project,
        reason: Reason,
        name: Option<String>,
        check: &mut Check<'_>,
    ) -> Result<()> {
        if let Some(initial) = self.initial.take()
            && let Err(e) = self.point(&initial, Reason::Opened, None, check)
        {
            self.initial = Some(initial);
            return Err(e);
        }
        let now = (self.now)();
        let skip = reason == Reason::Auto
            && self.start.as_mut().is_some_and(|start| {
                *start = (*start).min(now);
                now - *start < self.interval
            });
        if !skip {
            self.point(p, reason, name, check)?;
        }
        Ok(())
    }
    /// 開いてから何か残し、まだ整理していない。
    pub(super) fn untidy(&self) -> bool {
        !self.cleaned && self.start.is_some() && self.past.offset.lock().unwrap().is_some()
    }
    /// 触っていない間に、古い形を間引く。次の仕事が来たらやめて、また後でやり直す。
    pub(super) fn tidy(&mut self) {
        let work = self.past.work.clone();
        let mut check = |_| {
            if work.wanted.load(Ordering::SeqCst) > 0 {
                return Err(ErrorKind::Interrupted.into());
            }
            Ok(())
        };
        match self.tidy_with(&mut check) {
            Err(e) if e.kind() == ErrorKind::Interrupted => return,
            // 残すことはできているので、整理の失敗は別の知らせにする。
            Err(e) => {
                *self.past.notice.lock().unwrap() = Some(format!(
                    "読めない前の形があるため、古い形の整理を止めました。前の形は残っています。{e}"
                ))
            }
            Ok(()) => {}
        }
        self.cleaned = true;
    }
    fn tidy_with(&mut self, check: &mut Check<'_>) -> Result<()> {
        let Some(offset) = *self.past.offset.lock().unwrap() else {
            return Ok(());
        };
        self.index = None;
        // 間引く時点がある日だけ、画素の束を全部確かめる。
        let points: Vec<_> = self
            .past
            .reader()?
            .list()
            .into_iter()
            .filter_map(|e| e.point.ok())
            .collect();
        if history::discard(&points, &Files::new(), (self.now)(), offset).is_empty() {
            return Ok(());
        }
        self.past.clean(offset, check)
    }
    fn point(
        &mut self,
        p: &Project,
        reason: Reason,
        name: Option<String>,
        check: &mut Check<'_>,
    ) -> Result<()> {
        let root = &self.past.root;
        let mut snap = Snapshot {
            previous: std::mem::take(&mut self.cache),
            ..Snapshot::default()
        };
        snap.build(root, p)?;
        let mut index = match self.index.take() {
            Some(index) => index,
            None => tiles::Index::open(root)?,
        };
        index.add(root, &snap.pixels, check)?;
        self.index = Some(index);
        check(Stage::BeforePoint)?;
        let history = &self.past.history;
        let id = match reason {
            Reason::Opened => {
                history.open(&snap.raw, None).map_err(Error::other)?;
                None
            }
            Reason::Auto => Some(history.auto(&snap.raw).map_err(Error::other)?),
            _ => Some(
                history
                    .save(&snap.raw, reason, name)
                    .map_err(Error::other)?,
            ),
        };
        check(Stage::AfterPoint)?;
        let mut pixels = self.past.pixels.lock().unwrap();
        pixels.retain(|_, t| t.strong_count() > 0);
        pixels.extend(
            snap.pixels
                .iter()
                .map(|(h, t)| (h.clone(), Arc::downgrade(t))),
        );
        drop(pixels);
        self.cache = snap.current;
        let now = (self.now)();
        self.start = history.reader().ok().and_then(|r| {
            r.list()
                .into_iter()
                .filter_map(|e| e.point.ok())
                .filter(|p| {
                    id.as_ref().map_or_else(
                        || Some(&p.branch) == history.branch().as_ref(),
                        |id| id == &p.id,
                    )
                })
                .map(|p| p.time.min(now))
                .max()
        });
        Ok(())
    }
}
