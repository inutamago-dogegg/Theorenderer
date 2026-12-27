use super::*;
use std::io;
use theo_media::{Cancel, Sequence, Video};
pub(super) type Job = thread::JoinHandle<io::Result<Loaded>>;
pub(super) enum Loaded {
    Paths(Vec<PathBuf>),
    Assets(Vec<Op>, String),
    Single(Box<Op>, String, String, String),
    Shared(KeyId, Vec<Op>),
    Relink(KeyId, String),
    Mismatch,
    Work(Vec<Op>, String),
    WorkError,
    None,
}
fn import(d: &mut Doc, path: PathBuf) {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
    {
        d.state.references.message =
            "GIFは資料棚に置けません。元のファイルは残っています。動画かPNGを選んでください。"
                .into();
        return;
    }
    let input = Input::File(path.clone());
    match input.kind() {
        Some(incoming::Kind::Image | incoming::Kind::Video) => {
            let ty = if matches!(input.kind(), Some(incoming::Kind::Video)) {
                "video"
            } else {
                "image"
            };
            d.state.references.pending.push_back(thread::spawn(move || {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let source = path.to_string_lossy().into_owned();
                let item = Item::new(KeyId(K::Asset, 1), None)
                    .with("type", V::Choice(ty.into()))
                    .with("name", V::Text(name.clone()))
                    .with("source", V::Text(source.clone()));
                let op =
                    storage::import_asset(&storage::clips::staging()?, &path, item)?.finish()?;
                Ok(Loaded::Single(Box::new(op), source, name, ty.into()))
            }));
        }
        Some(incoming::Kind::Folder) => receive(d, input, Pos2::ZERO),
        _ => {
            d.state.references.message =
                "開けない形式です。画像か動画を選んでください。記録は残っています。".into()
        }
    }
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
            let root = d.path.clone();
            d.state.references.pending.push_back(thread::spawn(move || {
                if path.join("project.json").is_file() {
                    return Ok(work_snapshot(&root, &path).unwrap_or(Loaded::WorkError));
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
                        &root,
                        seq.files.into_iter().map(|(_, p)| p).collect(),
                        source,
                    );
                }
                Ok(Loaded::Paths(paths))
            }))
        }
        Input::Image(img) => {
            let root = d.path.clone();
            d.state.references.pending.push_back(thread::spawn(move || {
                let data: Vec<_> = img
                    .pixels()
                    .iter()
                    .flat_map(|p| p.to_srgba_unmultiplied())
                    .collect();
                snapshot(&root, &data, img.width() as u32, img.height() as u32)
            }));
        }
    }
}
fn work_snapshot(root: &Path, path: &Path) -> Option<Loaded> {
    let p = storage::open(path).ok()?;
    let time = p.workspace.time;
    let frame = render::Renderer::new()
        .ok()?
        .frame_at(&p, p.selected_stage(), time.into())
        .ok()?;
    let (w, h) = p.size();
    let Loaded::Assets(ops, _) = snapshot(root, &frame, w, h).ok()? else {
        return None;
    };
    Some(Loaded::Work(ops, format!("{}　{time:.3} 秒", p.name)))
}
fn snapshot(root: &Path, data: &[u8], width: u32, height: u32) -> io::Result<Loaded> {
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
        assets(root, vec![path.clone()], String::new())
    })();
    let _ = fs::remove_file(path);
    result
}
fn assets(_root: &Path, paths: Vec<PathBuf>, source: String) -> io::Result<Loaded> {
    let mut ops = vec![];
    for p in paths {
        let item = Item::new(KeyId(K::Asset, 1), None).with("type", V::Choice("image".into()));
        ops.push(storage::import_asset(&storage::clips::staging()?, &p, item)?.finish()?);
    }
    Ok(Loaded::Assets(ops, source))
}
pub(super) fn add(d: &Doc, s: &mut State, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for (j, label) in ["追加", "フォルダ", "連番"].iter().enumerate() {
            let button = ui.button(*label);
            let button = if j == 1 {
                button.on_hover_text("作品フォルダなら、保存した時刻の絵を一枚追加します")
            } else {
                button
            };
            if button.clicked() {
                let root = d.path.clone();
                s.pending.push_back(thread::spawn(move || {
                    let dialog = rfd::FileDialog::new();
                    match j {
                        0 => Ok(dialog.pick_files().map_or(Loaded::None, Loaded::Paths)),
                        1 => Ok(dialog
                            .pick_folder()
                            .map_or(Loaded::None, |p| Loaded::Paths(vec![p]))),
                        _ => {
                            let Some(path) = dialog.set_title("連番の一枚を選ぶ").pick_file()
                            else {
                                return Ok(Loaded::None);
                            };
                            let seq = Sequence::open(&path, 24., &Cancel::default())?;
                            let path = seq.files[0].1.clone();
                            assets(
                                &root,
                                seq.files.into_iter().map(|(_, p)| p).collect(),
                                path.to_string_lossy().into_owned(),
                            )
                        }
                    }
                }));
            }
        }
    });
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
        return;
    }

    match s_job(&mut d.state.references) {
        Some(Loaded::None) => (),
        Some(Loaded::Single(op,path,name,kind))=>{
            let mut op=*op;
            let id=d.editor.project().next_id(K::Asset);
            if let Op::Imported(i,_)=&mut op{i.id=id;}
            register(d,vec![id],path,vec![op],name,&kind);
        }
        Some(Loaded::Shared(id,ops))=>{
            if id==d.editor.project().next_id(K::Reference){
                d.apply_ops(ops);
                if d.editor.project().item(id).is_ok(){d.state.references.select(id);d.visit("references");}
            }else{d.state.references.message="もう一度資料を選んでください".into();}
        }
        Some(Loaded::Paths(paths)) if !paths.is_empty() => {
            d.state.references.queue.extend(paths);
        }
        Some(Loaded::Assets(mut ops, path)) if !ops.is_empty() => {
            let mut ids = vec![];
            let mut id = d.editor.project().next_id(K::Asset);
            for op in &mut ops {
                if let Op::Imported(i, _) = op {
                    i.id = id;
                    ids.push(id);
                    id.1 += 1
                }
            }
            let (name, kind) = if path.is_empty() {
                ("貼り付けた画像".to_owned(), "image")
            } else {
                (
                    Path::new(&path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    "sequence",
                )
            };
            register(d, ids, path, ops, name, kind);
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
        Some(Loaded::Mismatch) => {
            d.state.references.message =
                "写しと内容が違います。記録は残っています。同じ原本を選んでください。".into()
        }
        _ => d.state.references.message =
            "取り込めませんでした。画像や動画の場所と内容を確認してください。記録は残っています。"
                .into(),
    }
}
fn s_job(s: &mut State) -> Option<Loaded> {
    s.pending.pop_front()?.join().ok()?.ok()
}
pub(super) fn sequence(root: PathBuf, path: PathBuf) -> Job {
    thread::spawn(move || {
        let seq = Sequence::open(&path, 24., &Cancel::default())?;
        let source = seq.files[0].1.to_string_lossy().into_owned();
        assets(
            &root,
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
        && ui.small_button("連番として追加").clicked()
    {
        s.pending.push_back(sequence(d.path.clone(), p.into()));
    }
    if !Path::new(p).is_file() {
        ui.label("原本が見つかりません。写しと記録は残っています。");
    }

    if ui.small_button("原本を選び直す").on_hover_text(p).clicked() {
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
            s.message =
                "写しを確認できません。記録は残っています。作品の素材を確認してください。".into();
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
fn decode(paths: Vec<PathBuf>, kind: String, t: f64, step: i8, fps: f64) -> ResultFrame {
    let c = Cancel::default();
    let p = &paths[0];
    match kind.as_str() {
        "sequence" => {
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
                    "写しを開けません。記録は残っています。ファイルの形式を確認してください。"
                        .into()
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
        if paths.len() != ids.len() || paths.is_empty() {
            s.play = false;
            s.step = 2;
            s.message =
                "写しが見つかりません。記録は残っています。作品の素材を確認してください。".into();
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
            thread::spawn(move || {
                let _ = tx.send(decode(paths, kind, at, step, fps));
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
