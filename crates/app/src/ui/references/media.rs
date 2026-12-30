use super::*;
use std::io;
use theo_media::{Cancel, Sequence, Video};
pub(super) type Job = thread::JoinHandle<io::Result<Loaded>>;
pub(super) enum Loaded {
    Song(io::Result<song::Addition>, Progress),
    Paths(Vec<PathBuf>),
    Pasted(Vec<Op>, String),
    Assets(Vec<Op>, String, Progress),
    Single(Box<Op>, String, String, String),
    Shared(KeyId, Vec<Op>, Box<storage::clips::Binding>, Progress),
    Relink(KeyId, String),
    Mismatch,
    Refused(String),
    Work(Vec<Op>, String),
    WorkError,
    Visibility(io::Result<()>),
    None,
}
pub(super) fn take(p: &Project, clip: &str, progress: Progress) -> io::Result<Loaded> {
    let (id, ops, binding) =
        storage::clips::take_with(p, clip, |n, total| progress.step(n, total))?;
    Ok(Loaded::Shared(id, ops, Box::new(binding), progress))
}
pub(super) fn visibility(id: String, show: bool) -> Job {
    thread::spawn(move || Ok(Loaded::Visibility(storage::clips::visibility(&id, show))))
}
pub(super) fn restore_song(p: Project, s: &mut State, id: KeyId) {
    load_song(p, s, None, Some(id));
}

fn load_song(p: Project, s: &mut State, path: Option<PathBuf>, missing: Option<KeyId>) {
    let progress = Progress::start(&mut s.imports);
    progress.0.3.store(true, Relaxed);
    s.pending.push_back(thread::spawn(move || {
        let Some(path) = path.or_else(|| rfd::FileDialog::new().pick_file()) else {
            return Ok(Loaded::None);
        };
        let name = path.clone();
        let result = song::prepare(p, |editor| {
            storage::clips::song::import_with_status(editor, &path, missing, |n, total| {
                progress.step(n as usize, total as usize)
            })
        })
        .map_err(|e| match e.kind() {
            io::ErrorKind::WouldBlock | io::ErrorKind::InvalidInput => e,
            _ => io::Error::other(incoming::refused(
                &name,
                Some(incoming::Kind::Song),
                Some(&e),
            )),
        });
        Ok(Loaded::Song(result, progress))
    }));
}
fn import(d: &mut Doc, path: PathBuf) {
    let gif = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let input = Input::File(path.clone());
    match input.kind() {
        Some(incoming::Kind::Song) => {
            // 複数曲を一度に落としても、一つ前の追加後に次の資料番号を取る。
            if !d.state.references.pending.is_empty() {
                d.state.references.queue.push_back(path);
                return;
            }
            load_song(
                d.editor.project().clone(),
                &mut d.state.references,
                Some(path),
                None,
            );
        }
        Some(incoming::Kind::Image | incoming::Kind::Video) => {
            if !d.state.references.pending.is_empty() {
                d.state.references.queue.push_back(path);
                return;
            }
            let ty = if matches!(input.kind(), Some(incoming::Kind::Video)) {
                "video"
            } else {
                "image"
            };
            let kind = input.kind();
            let checking = d.state.references.checking.clone();
            checking.store(true, Relaxed);
            d.state.references.pending.push_back(thread::spawn(move || {
                // 読めない物を一覧に残さず、どのファイルかと次にできることを返す。
                let result = readable(&path, kind.as_ref());
                checking.store(false, Relaxed);
                if let Err(e) = result {
                    return Ok(Loaded::Refused(incoming::refused(&path, kind, Some(&e))));
                }
                let name = incoming::file_name(&path);
                let source = path.to_string_lossy().into_owned();
                let item = Item::new(KeyId(K::Asset, 1), None)
                    .with("type", V::Choice(ty.into()))
                    .with("name", V::Text(name.clone()))
                    .with("source", V::Text(source.clone()));
                let op = match storage::clips::staging()
                    .and_then(|dir| storage::import_asset(&dir, &path, item)?.finish())
                {
                    Ok(op) => op,
                    Err(e) => return Ok(Loaded::Refused(incoming::refused(&path, kind, Some(&e)))),
                };
                Ok(Loaded::Single(
                    Box::new(op),
                    source,
                    name,
                    if gif { "gif".into() } else { ty.into() },
                ))
            }));
        }
        Some(incoming::Kind::Folder) => receive(d, input, Pos2::ZERO),
        _ => tell(d, incoming::refused(&path, None, None)),
    }
}
/// 絵の画面では絵の上に出し、資料の画面では一覧の上に出す。
fn tell(d: &mut Doc, message: String) {
    if d.screen_id() == "references" {
        d.state.references.message = message;
    } else {
        d.error = message;
    }
}
fn readable(path: &Path, kind: Option<&incoming::Kind>) -> io::Result<()> {
    fs::File::open(path)?;
    if kind == Some(&incoming::Kind::Video) {
        match Video::open(path, Cancel::default()) {
            // 動画を読む部品がこのパソコンに無い時は、資料として残せる。
            Err(e) if e.kind() != io::ErrorKind::Unsupported => return Err(e),
            _ => {}
        }
    } else {
        theo_media::picture(path, &Cancel::default())?;
    }
    Ok(())
}
fn register(
    d: &mut Doc,
    ids: Vec<KeyId>,
    path: String,
    mut ops: Vec<Op>,
    name: String,
    kind: &str,
) {
    let id = d.editor.project().next_id(K::Reference);
    let mut item = Item::new(id, None)
        .with("name", V::Text(name))
        .with("path", V::Text(path.clone()))
        .with("source", V::Text(path))
        .with("asset", V::Ref(Some(ids[0])))
        .with("type", V::Choice(kind.into()))
        .with("order", V::Int(id.1 as i64));
    if kind == "sequence" {
        item = item
            .with("frames", V::List(ids))
            .with("fps", V::Number(24.))
    }
    ops.push(Op::Create(item));
    d.apply_ops(ops);
    if d.editor.project().item(id).is_ok() {
        d.state.references.select(id);
        d.state.references.message.clear();
    }
}
pub(super) fn receive(d: &mut Doc, input: Input, _: Pos2) {
    match input {
        Input::Asset(id) => {
            if let Ok(i) = d.editor.project().item(id) {
                let name = text(i, "name").to_owned();
                let path = text(i, "source").to_owned();
                let kind = if name.to_ascii_lowercase().ends_with(".gif") {
                    "gif"
                } else {
                    text(i, "type")
                }
                .to_owned();
                register(d, vec![id], path, vec![], name, &kind)
            }
        }
        Input::Text(t) => {
            for l in t.lines() {
                import(d, PathBuf::from(l.trim().trim_matches('"')))
            }
        }
        Input::File(path) if !path.is_dir() => import(d, path),
        Input::File(path) => {
            let progress = Progress::start(&mut d.state.references.imports);
            d.state.references.pending.push_back(thread::spawn(move || {
                if path.join("project.json").is_file() {
                    return Ok(work_snapshot(&path).unwrap_or(Loaded::WorkError));
                }
                let mut paths = vec![];
                for e in fs::read_dir(&path)? {
                    let e = e?;
                    if e.file_type()?.is_file()
                        && matches!(
                            Input::File(e.path()).kind(),
                            Some(incoming::Kind::Image | incoming::Kind::Video)
                        )
                    {
                        paths.push(e.path())
                    }
                }
                paths.sort();
                if paths.len() > 1
                    && let Ok(seq) = Sequence::open(&path, 24., &Cancel::default())
                    && seq.files.len() == paths.len()
                {
                    let source = seq.files[0].1.to_string_lossy().into_owned();
                    return assets(
                        &progress,
                        seq.files.into_iter().map(|(_, p)| p).collect(),
                        source,
                    );
                }
                Ok(Loaded::Paths(paths))
            }))
        }
        Input::Image(img) => {
            d.state.references.pending.push_back(thread::spawn(move || {
                let data: Vec<_> = img
                    .pixels()
                    .iter()
                    .flat_map(|p| p.to_srgba_unmultiplied())
                    .collect();
                let color = pasted_color(&data);
                let shape = match img.width().cmp(&img.height()) {
                    std::cmp::Ordering::Greater => "横長",
                    std::cmp::Ordering::Less => "縦長",
                    _ => "正方形",
                };
                match snapshot(&data, img.width() as u32, img.height() as u32)? {
                    Loaded::Assets(ops, _, _) => Ok(Loaded::Pasted(
                        ops,
                        color.map_or_else(|| shape.to_owned(), |c| format!("{c}・{shape}")),
                    )),
                    other => Ok(other),
                }
            }));
        }
    }
}
// 補色を足して灰色にしない。見える画素を色別に数え、優勢な色だけを使う。
fn pasted_color(data: &[u8]) -> Option<&'static str> {
    let mut total = 0u64;
    let mut gray = 0u64;
    let mut colors = std::collections::BTreeMap::new();
    for &[r, g, b, a] in data.as_chunks::<4>().0 {
        if a == 0 {
            continue;
        }
        let weight = u64::from(a);
        total += weight;
        let peak = r.max(g).max(b);
        let delta = peak - r.min(g).min(b);
        if delta == 0 {
            gray += weight;
        } else if u16::from(delta) * 10 >= u16::from(peak) {
            let hue = find::Sample::hue([r, g, b].map(|v| f64::from(v) / f64::from(peak)));
            *colors.entry(hue).or_insert(0u64) += weight;
        }
    }
    if total > 0 && gray == total {
        return Some("無彩色");
    }
    colors
        .into_iter()
        .find_map(|(color, n)| (n * 3 >= total * 2).then_some(color))
}
fn work_snapshot(path: &Path) -> Option<Loaded> {
    let p = storage::open(path).ok()?;
    let time = p.workspace.time;
    let frame = render::Renderer::new()
        .ok()?
        .frame_at(&p, p.selected_stage(), time.into())
        .ok()?;
    let (w, h) = p.size();
    let Loaded::Assets(ops, _, _) = snapshot(&frame, w, h).ok()? else {
        return None;
    };
    Some(Loaded::Work(ops, format!("{}　{time:.3} 秒", p.name)))
}
pub(super) fn preview_asset(id: KeyId, pixels: &image::RgbaImage) -> io::Result<Op> {
    let Loaded::Assets(mut ops, _, _) = snapshot(pixels, pixels.width(), pixels.height())? else {
        return Err(io::Error::other("画像を保存できません"));
    };
    let Some(Op::Imported(mut item, file)) = ops.pop() else {
        return Err(io::Error::other("画像を保存できません"));
    };
    item.id = id;
    Ok(Op::Imported(item, file))
}
fn snapshot(data: &[u8], width: u32, height: u32) -> io::Result<Loaded> {
    let cache = storage::clips::staging()?;
    let path = cache.join(format!(
        ".paste-{}-{}.png",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let file = fs::File::create_new(&path)?;
    let result = (|| {
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(file)
            .write_image(data, width, height, image::ExtendedColorType::Rgba8)
            .map_err(io::Error::other)?;
        assets(&Progress::default(), vec![path.clone()], String::new())
    })();
    let _ = fs::remove_file(path);
    result
}
#[derive(Clone, Default)]
pub(super) struct Progress(
    std::sync::Arc<(
        std::sync::atomic::AtomicBool,
        std::sync::atomic::AtomicUsize,
        std::sync::atomic::AtomicUsize,
        std::sync::atomic::AtomicBool,
    )>,
);
use std::sync::atomic::Ordering::Relaxed;
impl Progress {
    pub(super) fn start(imports: &mut Vec<Self>) -> Self {
        let job = Self::default();
        imports.push(job.clone());
        job
    }
    pub(super) fn step(&self, n: usize, total: usize) -> bool {
        self.0.1.store(n, Relaxed);
        self.0.2.store(total, Relaxed);
        !self.0.0.load(Relaxed)
    }
    pub(super) fn cancel(&self) {
        self.0.0.store(true, Relaxed)
    }
}
fn assets(progress: &Progress, paths: Vec<PathBuf>, source: String) -> io::Result<Loaded> {
    let mut ops = vec![];
    let total = paths.len();
    if total > 10_000 {
        return Err(io::Error::other("連番は1万枚までです"));
    }
    let cache = storage::clips::staging()?;
    let ext = paths
        .first()
        .and_then(|p| p.extension())
        .map(|s| s.to_ascii_lowercase());
    for (n, p) in paths.into_iter().enumerate() {
        if !progress.step(n, total) {
            return Ok(Loaded::None);
        }
        if p.extension().map(|s| s.to_ascii_lowercase()) != ext {
            return Err(io::Error::other("連番は同じ拡張子の画像を選んでください"));
        }
        let item = Item::new(KeyId(K::Asset, 1), None).with("type", V::Choice("image".into()));
        ops.push(storage::import_asset(&cache, &p, item)?.finish()?);
    }
    if !progress.step(total, total) {
        return Ok(Loaded::None);
    }
    Ok(Loaded::Assets(ops, source, progress.clone()))
}
pub(super) fn add(_d: &Doc, s: &mut State, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        if let Some(job) = s
            .imports
            .iter()
            .find(|v| v.0.3.load(Relaxed) || v.0.2.load(Relaxed) > 1)
        {
            let (n, total) = (job.0.1.load(Relaxed), job.0.2.load(Relaxed));
            let label = if job.0.3.load(Relaxed) {
                "曲の取り込みを中止".to_string()
            } else {
                format!("{n} / {total} 枚　中止")
            };
            if ui.button(label).clicked() {
                job.cancel();
                s.message = if job.0.3.load(Relaxed) {
                    "作品への追加をやめました"
                } else {
                    "取り込みをやめました。作品と棚はそのままです"
                }
                .into();
            }
        }
        ui.menu_button("資料を追加", |ui| {
            for (j, label) in ["画像・動画・曲を選ぶ", "フォルダから選ぶ", "連番画像を選ぶ"]
                .iter()
                .enumerate()
            {
                let button = ui.button(*label);
                let button = if j == 1 {
                    button.on_hover_text("作品フォルダなら、保存した時刻の絵を一枚追加します")
                } else {
                    button
                };
                if button.clicked() {
                    ui.close();
                    pick(s, j);
                }
            }
        });
    });
}
pub(super) fn pick(s: &mut State, j: usize) {
    let progress = Progress::start(&mut s.imports);
    s.pending.push_back(thread::spawn(move || {
        let dialog = rfd::FileDialog::new();
        match j {
            0 => Ok(dialog.pick_files().map_or(Loaded::None, Loaded::Paths)),
            1 => Ok(dialog
                .pick_folder()
                .map_or(Loaded::None, |p| Loaded::Paths(vec![p]))),
            _ => {
                let Some(path) = dialog.set_title("連番の一枚を選ぶ").pick_file() else {
                    return Ok(Loaded::None);
                };
                let seq = Sequence::open(&path, 24., &Cancel::default())?;
                let path = seq.files[0].1.clone();
                assets(
                    &progress,
                    seq.files.into_iter().map(|(_, p)| p).collect(),
                    path.to_string_lossy().into_owned(),
                )
            }
        }
    }));
}
pub(super) fn poll(d: &mut Doc, ui: &Ui) {
    if d.jobs.is_empty()
        && d.state.references.pending.is_empty()
        && let Some(p) = d.state.references.queue.pop_front()
    {
        import(d, p);
    }
    let s = &mut d.state.references;
    if !s.pending.is_empty() || !s.queue.is_empty() {
        ui.ctx().request_repaint_after(Duration::from_millis(50))
    }
    if !s.pending.front().is_some_and(|j| j.is_finished()) {
        // 読めないと分かる前に欄を開くと、失敗しただけで作業の欄が変わってしまう。
        if !s.checking.load(Relaxed)
            && s.opening
                .is_some_and(|at| at.elapsed() > Duration::from_millis(600))
        {
            s.opening = None;
            d.show_pane(tab());
        }
        return;
    }
    let done = s_job(s);
    let refused = matches!(
        done,
        None | Some(Loaded::Refused(_) | Loaded::Song(Err(_), _))
    );
    if !refused && s.opening.take().is_some() {
        d.show_pane(tab());
    } else if s.pending.is_empty() && s.queue.is_empty() {
        s.opening = None;
    }

    match done {
        Some(Loaded::None) => (),

        Some(Loaded::Song(result, _)) => match result {
            Ok(add) if add.fits(d.editor.project()) => {
                let id = add.item.id;
                if !add.ops.is_empty() { d.apply_ops(add.ops); }
                if d.editor.project().item(id).is_ok() {
                    d.state.references.select(id);
                    let s=&mut d.state.references;
                    s.shelf=None;
                    s.listing=None;
                    if add.restored || s.song.needs_retry() {
                        s.song.retry();
                    }
                }
            }
            Ok(_) => d.state.references.message = "資料が変わりました".into(),
            Err(e) if e.kind()==io::ErrorKind::WouldBlock => d.state.references.message="ほかの窓で取り込み中です".into(),
            Err(e) if e.kind()==io::ErrorKind::InvalidInput => d.state.references.message="同じ原本か確認できません".into(),
            Err(e) => tell(d, e.to_string()),
        },
        Some(Loaded::Visibility(ok)) => {
            let s = &mut d.state.references;
            s.shelf = None;
            s.listing = None;
            if let Err(e) = ok {
                s.message = if storage::clips::busy(&e) {
                    "棚の表示をまだ変えられていません。少し待ってからもう一度お試しください".into()
                } else {
                    "資料棚を変更できませんでした".into()
                };
            }
            ui.ctx().request_repaint();
        }
        Some(Loaded::Single(op,path,name,kind))=>{
            let mut op=*op;
            let id=d.editor.project().next_id(K::Asset);
            if let Op::Imported(i,_)=&mut op{i.id=id;}
            register(d,vec![id],path,vec![op],name,&kind);
        }
        Some(Loaded::Shared(id,ops,binding,_))=>{
            let kept = d.state.references.net.putting.take();
            if id==d.editor.project().next_id(K::Reference){
                d.apply_ops(ops);
                if d.editor.project().item(id).is_ok(){
                    binding.attach(d.editor.project());
                    // ネットの物を残しただけでは、見ている所も画面も変えない。
                    if kept.is_some() { return; }
                    d.state.references.select(id);
                    d.visit("references");
                }
            }else if let Some(kept)=kept{
                // 待つ間に別の資料が入った。今の作品へ足し直す。
                let mut s=std::mem::take(&mut d.state.references);
                use_shelf(d,&mut s,kept.1.clone());
                s.net.putting=Some(kept);
                d.state.references=s;
            }else{d.state.references.message="もう一度資料を選んでください".into();}
        }
        Some(Loaded::Paths(paths)) if !paths.is_empty() => {
            d.state.references.queue.extend(paths);
        }
        Some(Loaded::Pasted(mut ops, name)) => {
            let id = d.editor.project().next_id(K::Asset);
            if let [Op::Imported(i, _)] = ops.as_mut_slice() {
                i.id = id;
                let number = d.editor.project().next_id(K::Reference).1;
                register(d, vec![id], String::new(), ops, format!("{name} {number}"), "image");
            }
        }
        Some(Loaded::Assets(mut ops, path, _)) if !ops.is_empty() => {
            let mut ids = vec![];
            let mut id = d.editor.project().next_id(K::Asset);
            for op in &mut ops {
                if let Op::Imported(i, _) = op {
                    i.id = id;
                    ids.push(id);
                    id.1 += 1
                }
            }
            let name = Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned();
            register(d, ids, path, ops, name, "sequence");
        }
        Some(Loaded::Work(mut ops, name)) => {
            let id = d.editor.project().next_id(K::Asset);
            if let [Op::Imported(i, _)] = ops.as_mut_slice() {
                i.id = id;
                register(d, vec![id], String::new(), ops, name, "image");
            }
        }
        Some(Loaded::WorkError) => d.state.references.message =
            "作品の絵を取り込めません。今の作品はそのままです。別の作品を開いて素材を確認するか、書き出した画像を追加してください。".into(),
        Some(Loaded::Relink(id, path)) => {
            if d.editor.project().item(id).is_err() {
                return;
            }
            d.apply_ops(vec![Op::Set(id.at("path"), V::Text(path.clone()))]);
            if !d
                .editor
                .project()
                .item(id)
                .is_ok_and(|i| text(i, "path") == path)
            {
                return;
            }
            d.state.references.message = "原本の場所を更新しました".into();
        }
        Some(Loaded::Refused(message)) => tell(d, message),
        Some(Loaded::Mismatch) => {
            d.state.references.message =
                "写しと内容が違います。同じ原本を選んでください。".into()
        }
        _ => tell(d, "資料を取り込めませんでした。もう一度追加してください。".into()),
    }
}
fn s_job(s: &mut State) -> Option<Loaded> {
    let result = s.pending.pop_front()?.join();
    // 最後の受け取り後は poll が止まる。結果が持つ分もここで一覧から外す。
    s.imports.retain(|job| {
        if let Ok(Ok(
            Loaded::Song(_, done) | Loaded::Assets(_, _, done) | Loaded::Shared(_, _, _, done),
        )) = &result
            && std::sync::Arc::ptr_eq(&job.0, &done.0)
        {
            return false;
        }
        std::sync::Arc::strong_count(&job.0) > 1
    });
    match result.ok()? {
        Ok(Loaded::Song(_, job) | Loaded::Assets(_, _, job) | Loaded::Shared(_, _, _, job))
            if job.0.0.load(Relaxed) =>
        {
            Some(Loaded::None)
        }
        Ok(v) => Some(v),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Some(Loaded::None),
        Err(e)
            if e.to_string().starts_with("連番")
                || e.to_string().starts_with("ほかの画面")
                || e.to_string().starts_with("資料の情報") =>
        {
            s.message = e.to_string();
            Some(Loaded::None)
        }
        Err(_) => None,
    }
}
#[test]
fn cancel_after_worker_finishes_discards_result() {
    let mut state = State::default();
    let job = Progress::start(&mut state.imports);
    state.pending.push_back(thread::spawn(move || {
        Ok(Loaded::Assets(Vec::new(), String::new(), job))
    }));
    state.imports[0].cancel();
    assert!(matches!(s_job(&mut state), Some(Loaded::None)));
    assert!(state.imports.is_empty());
}
fn sequence(progress: Progress, path: PathBuf) -> Job {
    thread::spawn(move || {
        let seq = Sequence::open(&path, 24., &Cancel::default())?;
        let source = seq.files[0].1.to_string_lossy().into_owned();
        assets(
            &progress,
            seq.files.into_iter().map(|(_, p)| p).collect(),
            source,
        )
    })
}
pub(super) fn original(d: &Doc, s: &mut State, i: &Item, ui: &mut Ui) {
    let p = text(i, "path");
    if p.is_empty() {
        return;
    }
    if text(i, "type") == "image"
        && Path::new(p).file_stem().is_some_and(|n| {
            n.to_string_lossy()
                .ends_with(|ch: char| ch.is_ascii_digit())
        })
        && ui.button("連番として追加").clicked()
    {
        let progress = Progress::start(&mut s.imports);
        s.pending.push_back(sequence(progress, p.into()));
    }
    if !Path::new(p).is_file() {
        ui.label("原本が見つかりません。");
    }

    if ui.button("原本を選び直す").on_hover_text(p).clicked() {
        let id = i.id;
        let sequence = text(i, "type") == "sequence";
        let ids = if sequence {
            list(i, "frames")
        } else {
            i.link("asset").into_iter().collect()
        };
        let Ok(expected) = ids
            .into_iter()
            .map(|k| d.editor.project().asset_file(k).cloned())
            .collect::<Result<Vec<_>, _>>()
        else {
            s.message = "写しを確認できません。作品の素材を確認してください。".into();
            return;
        };
        s.pending.push_back(thread::spawn(move || {
            let Some(p) = rfd::FileDialog::new().pick_file() else {
                return Ok(Loaded::None);
            };
            match matching_path(p, sequence, &expected)? {
                Some(path) => Ok(Loaded::Relink(id, path.to_string_lossy().into_owned())),
                None => Ok(Loaded::Mismatch),
            }
        }));
    }
}
pub(in crate::ui) fn matching_path(
    path: PathBuf,
    sequence: bool,
    expected: &[storage::AssetFile],
) -> io::Result<Option<PathBuf>> {
    let paths = if sequence {
        Sequence::open(&path, 24., &Cancel::default())?
            .files
            .into_iter()
            .map(|(_, p)| p)
            .collect()
    } else {
        vec![path]
    };
    if paths.len() != expected.len() {
        return Ok(None);
    }
    for (file, p) in expected.iter().zip(&paths) {
        if !file.matches_original(p)? {
            return Ok(None);
        }
    }
    Ok(paths.into_iter().next())
}
pub(super) struct Picture {
    pub texture: TextureHandle,
    pub pixels: std::sync::Arc<image::RgbaImage>,
    pub time: f64,
    pub duration: f64,
    pub interval: f64,
}
type ResultFrame = io::Result<(theo_media::Frame, f64, f64)>;
pub(super) struct Request {
    key: KeyId,
    at: f64,
    result: std::sync::mpsc::Receiver<ResultFrame>,
}
type Reply = std::sync::mpsc::Sender<ResultFrame>;
pub(super) struct Player(std::sync::mpsc::Sender<(f64, i8, Reply)>);
impl Player {
    fn open(path: PathBuf) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<(f64, i8, Reply)>();
        thread::spawn(move || {
            let mut video = match Video::open(&path, Cancel::default()) {
                Ok(video) => video,
                Err(error) => {
                    if let Ok((_, _, reply)) = rx.recv() {
                        let _ = reply.send(Err(error));
                    }
                    return;
                }
            };
            let mut current = None;
            while let Ok((t, step, reply)) = rx.recv() {
                let result = (|| {
                    let next = match (current == Some(t), step) {
                        (true, 1) => video.next_frame()?,
                        (true, -1) => video.previous()?,
                        _ => None,
                    };
                    let f = match next {
                        Some(f) => f,
                        None => video.at(t.min(video.info.duration.next_down()))?,
                    };
                    let interval = if step == 1 && f.seconds > t {
                        f.seconds - t
                    } else {
                        1. / video.info.fps.max(1.)
                    };
                    current = Some(f.seconds);
                    Ok((f, video.info.duration, interval))
                })();
                let _ = reply.send(result);
            }
        });
        Self(tx)
    }
}
fn decode(
    paths: Vec<PathBuf>,
    kind: String,
    t: f64,
    step: i8,
    fps: f64,
    delays: Vec<f64>,
) -> ResultFrame {
    let c = Cancel::default();
    let p = &paths[0];
    match kind.as_str() {
        "sequence" => {
            if delays.len() == paths.len() {
                let mut start = 0.;
                let starts: Vec<_> = delays
                    .iter()
                    .map(|dt| {
                        let at = start;
                        start += dt;
                        at
                    })
                    .collect();
                let at = starts.partition_point(|v| *v <= t + 1e-9).saturating_sub(1);
                let index = (at as i64 + step as i64).clamp(0, paths.len() as i64 - 1) as usize;
                let mut frame = theo_media::picture(&paths[index], &c)?;
                frame.seconds = starts[index];
                return Ok((frame, starts[paths.len() - 1], delays[index]));
            }
            let index =
                ((t * fps).round() as i64 + step as i64).clamp(0, paths.len() as i64 - 1) as usize;
            let mut f = theo_media::picture(&paths[index], &c)?;
            f.seconds = index as f64 / fps;
            Ok((f, (paths.len() - 1) as f64 / fps, 1. / fps))
        }
        "gif" => {
            let mut prev = None;
            let mut selected = None;
            let mut duration = 0.;
            let mut interval = 0.;
            for pair in theo_media::gif(p, &c)? {
                let (f, delay) = pair?;
                duration = f.seconds + delay;
                if selected.is_none()
                    && if step > 0 {
                        f.seconds > t + 1e-7
                    } else {
                        duration > t
                    }
                {
                    interval = delay;
                    selected = Some(if step < 0 {
                        prev.take().unwrap_or(f)
                    } else {
                        f
                    });
                } else {
                    prev = Some(f)
                }
            }
            Ok((
                selected.or(prev).ok_or(io::ErrorKind::InvalidData)?,
                duration,
                interval,
            ))
        }
        _ => Ok((theo_media::picture(p, &c)?, 0., 0.)),
    }
}
pub(super) fn update(d: &Doc, s: &mut State, i: &Item, ui: &Ui) {
    if storage::clips::missing(i) {
        s.play = false;
        s.message = "この資料はこのパソコンにありません".into();
        return;
    }
    let now = ui.input(|i| i.time);
    if let Some(result) = s.request.as_ref().and_then(|r| match r.result.try_recv() {
        Ok(v) => Some(v),
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
        Err(_) => Some(Err(io::ErrorKind::BrokenPipe.into())),
    }) {
        let r = s.request.take().unwrap();
        if r.key == i.id && r.at == s.at {
            if let Ok((f, duration, interval)) = result {
                let size = [f.pixels.width() as usize, f.pixels.height() as usize];
                let texture = ui.ctx().load_texture(
                    "資料",
                    ColorImage::from_rgba_unmultiplied(size, &f.pixels),
                    TextureOptions::LINEAR,
                );
                if s.play && s.frame.as_ref().is_some_and(|a| a.time == f.seconds) {
                    s.play = false
                }
                s.at = f.seconds;
                s.frame = Some(Picture {
                    texture,
                    pixels: std::sync::Arc::new(f.pixels),
                    time: s.at,
                    duration,
                    interval,
                });
                s.last = now;
            } else if let Err(error) = result {
                s.play = false;
                s.video = None;
                s.message = if error.kind() == io::ErrorKind::Unsupported {
                    error.to_string()
                } else {
                    format!(
                        "「{}」を開けません。元のファイルを追加し直してください。",
                        text(i, "name")
                    )
                };
                s.step = 2;
            }
        }
    }
    if s.play
        && s.request.is_none()
        && let Some(f) = &s.frame
        && now - s.last >= f.interval
    {
        s.step = 1
    }
    if s.request.is_none()
        && s.step != 2
        && (s.frame.as_ref().is_none_or(|f| f.time != s.at) || s.step != 0)
    {
        let mut ids = list(i, "frames");
        if ids.is_empty() {
            ids.extend(i.link("asset"))
        }
        ids.retain(|id| {
            d.editor
                .project()
                .asset_file(*id)
                .is_ok_and(|a| !a.path().as_os_str().is_empty())
        });
        let paths: Vec<_> = ids
            .iter()
            .filter_map(|id| {
                d.editor
                    .project()
                    .asset_file(*id)
                    .ok()
                    .map(|a| a.path().to_owned())
            })
            .collect();
        if paths.is_empty() || paths.len() != ids.len() {
            s.play = false;
            s.step = 2;
            s.message = "写しが見つかりません。作品の素材を確認してください。".into();
            return;
        }
        let kind = text(i, "type").to_owned();
        let step = std::mem::take(&mut s.step);
        let at = s.at;
        let fps = i
            .values
            .get("fps")
            .and_then(|v| v.number().ok())
            .unwrap_or(24.);
        let (tx, result) = std::sync::mpsc::channel();
        if kind == "video" {
            let player = s
                .video
                .get_or_insert_with(|| Player::open(paths[0].clone()));
            let _ = player.0.send((at, step, tx));
        } else {
            let delays = storage::clips::intervals(d.editor.project(), i, &ids);
            thread::spawn(move || {
                let _ = tx.send(decode(paths, kind, at, step, fps, delays));
            });
        }
        s.request = Some(Request {
            key: i.id,
            at,
            result,
        });
    }
    if s.play || s.request.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(10));
    }
}
