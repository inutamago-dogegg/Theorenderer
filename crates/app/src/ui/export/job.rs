use super::*;
use std::{
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    thread,
};

#[derive(Default)]
pub(super) struct Progress {
    stop: AtomicBool,
    done: AtomicU32,
    encoded: AtomicU32,
}
pub(super) struct Job {
    pub dir: PathBuf,
    pub total: u32,
    pub movie: bool,
    pub result: Option<io::Result<Option<PathBuf>>>,
    plan: Arc<Plan>,
    progress: Arc<Progress>,
    handle: Option<thread::JoinHandle<io::Result<Option<PathBuf>>>>,
}
impl Job {
    /// 今の絵と設定のまま書き出し終えた動画。
    pub fn film(&self, p: &Project, mut opt: Options) -> Option<&Path> {
        let plan = &self.plan;
        // 動画の背景はいつも白。連番で選んだ透明は比べない。
        opt.white = plan.opt.white;
        let same = self.movie
            && plan.opt == opt
            && plan.p.revision == p.revision
            && plan.p.selected_stage() == p.selected_stage();
        match &self.result {
            Some(Ok(Some(path))) if same => Some(path),
            _ => None,
        }
    }
}
struct Plan {
    p: Project,
    opt: Options,
    count: u32,
    dir: PathBuf,
}

fn read_frame(path: &Path, size: (u32, u32)) -> io::Result<Vec<u8>> {
    let frame = image::open(path).map(|img| img.into_rgba8());
    match frame {
        Ok(img) if img.dimensions() == size => Ok(img.into_raw()),
        Err(image::ImageError::IoError(e)) if e.kind() == io::ErrorKind::PermissionDenied => Err(e),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "「{}」を原寸で読み込めません。別の場所に移してから再開してください。",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
        )),
    }
}

fn directory(base: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(base)?;
    for i in 1..=10000 {
        let dir = base.join(format!("作品-{i:03}"));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("別の保存先を選んでください。"))
}

impl Job {
    pub fn start(mut p: Project, opt: Options, base: &Path) -> io::Result<Self> {
        let count = opt.count()?;
        p.white = opt.white;
        let dir = directory(base)?;
        let mut settings = fs::File::create_new(dir.join("設定.json"))?;
        settings.write_all(&serde_json::to_vec_pretty(&serde_json::json!({
            "設定": opt, "枚数": count
        }))?)?;
        settings.sync_all()?;
        let mut job = Self {
            dir: dir.clone(),
            total: count,
            movie: opt.kind == Kind::Movie,
            result: None,
            plan: Arc::new(Plan { p, opt, count, dir }),
            progress: Default::default(),
            handle: None,
        };
        job.resume();
        Ok(job)
    }
    pub fn resume(&mut self) {
        self.progress.stop.store(false, Relaxed);
        self.progress.encoded.store(0, Relaxed);
        self.result = None;
        let plan = self.plan.clone();
        let progress = self.progress.clone();
        match thread::Builder::new().spawn(move || {
            theo_core::priority::background();
            plan.run(&progress)
        }) {
            Ok(h) => self.handle = Some(h),
            Err(e) => self.result = Some(Err(e)),
        }
    }
    pub fn poll(&mut self) {
        if self.handle.as_ref().is_some_and(|h| h.is_finished()) {
            self.result = Some(
                self.handle
                    .take()
                    .unwrap()
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("書き出しが止まりました。"))),
            );
        }
    }
    pub fn status(&self) -> (u32, bool) {
        let n = self.progress.done.load(Relaxed);
        if self.movie && n == self.total {
            (self.progress.encoded.load(Relaxed), true)
        } else {
            (n, false)
        }
    }
    pub fn cancel(&self) {
        self.progress.stop.store(true, Relaxed)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel()
    }
}
impl Progress {
    fn check(&self) -> io::Result<()> {
        if self.stop.load(Relaxed) {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "完成したコマは保存先にあります。",
            ))
        } else {
            Ok(())
        }
    }
}

// リンクを作れない持ち出し先でも、既存のファイルは開かない。
fn publish(tmp: &Path, path: &Path) -> io::Result<()> {
    match fs::hard_link(tmp, path) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        Err(_) => {}
    }
    let mut input = fs::File::open(tmp)?;
    let mut output = fs::File::create_new(path)?;
    let result = io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
    drop(output);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

fn save_png(path: &Path, size: (u32, u32), bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("part");
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        let mut encoder = png::Encoder::new(&mut file, size.0, size.1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(bytes)?;
        writer.finish()?;
        file.sync_all()?;
        drop(file);
        publish(&tmp, path)
    })();
    let _ = fs::remove_file(tmp);
    result
}

fn file_name(name: &str, extension: &str) -> String {
    let stem: String = name
        .trim()
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim_end_matches([' ', '.']);
    let base = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if stem.is_empty() {
        return format!("作品.{extension}");
    }
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        base.strip_prefix(*prefix)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    }) {
        return format!("_{stem}.{extension}");
    }
    format!("{stem}.{extension}")
}

impl Plan {
    fn run(&self, progress: &Progress) -> io::Result<Option<PathBuf>> {
        let opt = &self.opt;
        let path = |i| {
            self.dir.join(if opt.kind == Kind::Still {
                file_name(&self.p.name, "png")
            } else {
                format!("{i:06}.png")
            })
        };
        let size = opt.size;
        let first = progress.done.load(Relaxed);
        let mut renderer = None;
        let mut output = None;
        for i in 0..self.count {
            let frame = path(i);
            if opt.kind == Kind::Still {
                output = Some(frame.clone());
            }
            progress.check()?;
            if i < first && frame.try_exists()? {
                if opt.kind != Kind::Movie {
                    read_frame(&frame, size)?;
                }
                continue;
            }
            if renderer.is_none() {
                renderer = Some(render::Renderer::new()?);
            }
            let time = opt.start + f64::from(i) / f64::from(opt.fps);
            let pixels = renderer.as_ref().unwrap().frame_at(
                &self.p,
                self.p.selected_stage(),
                time.into(),
            )?;
            let pixels = resize(pixels, self.p.size(), size)?;
            progress.check()?;
            save_png(&frame, size, &pixels)?;
            if i >= first {
                progress.done.store(i + 1, Relaxed);
            }
        }
        drop(renderer);
        if opt.kind == Kind::Movie {
            progress.check()?;
            let tmp = self.dir.join("変換中.mp4");
            if tmp.try_exists()? {
                return Err(io::Error::other("変換中.mp4 を別の場所に移してください。"));
            }
            let movie = self.dir.join(file_name(&self.p.name, "mp4"));
            let result = theo_media::movie(&tmp, size, opt.fps, self.count, |i| {
                progress.check()?;
                let data = read_frame(&path(i), size)?;
                progress.encoded.store(i + 1, Relaxed);
                Ok(data)
            })
            .and_then(|()| {
                progress.check()?;
                fs::OpenOptions::new().write(true).open(&tmp)?.sync_all()?;
                publish(&tmp, &movie)
            });
            let _ = fs::remove_file(tmp);
            result?;
            // 途中のコマは続きから書き出すための物。動画ができたら場所を取るだけなので消す。
            for i in 0..self.count {
                let _ = fs::remove_file(path(i));
            }
            output = Some(movie);
        }
        Ok(output)
    }
}

// 半透明の輪郭に透明画素の色が混ざらないよう、補間の間だけαを掛ける。
pub(in crate::ui) fn resize(
    bytes: Vec<u8>,
    from: (u32, u32),
    to: (u32, u32),
) -> io::Result<Vec<u8>> {
    if from == to {
        return Ok(bytes);
    }
    let mut img = image::RgbaImage::from_raw(from.0, from.1, bytes)
        .ok_or_else(|| io::Error::other("絵の大きさが異なります。"))?;
    for p in img.pixels_mut() {
        let alpha = p[3] as u16;
        for v in &mut p.0[..3] {
            *v = ((*v as u16 * alpha + 127) / 255) as u8;
        }
    }
    let mut out = image::imageops::resize(&img, to.0, to.1, image::imageops::FilterType::Triangle);
    for p in out.pixels_mut() {
        let alpha = p[3] as u16;
        for v in &mut p.0[..3] {
            if let Some(value) = (*v as u16 * 255 + alpha / 2).checked_div(alpha) {
                *v = value.min(255) as u8;
            }
        }
    }
    Ok(out.into_raw())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_preserves_uniform_transparency() -> io::Result<()> {
        for pixel in [[0, 0, 0, 0], [255, 0, 255, 128]] {
            assert_eq!(resize(pixel.repeat(4), (2, 2), (1, 1))?, pixel);
        }
        Ok(())
    }

    fn options() -> Options {
        Options {
            kind: Kind::Sequence,
            start: 0.,
            end: 6.,
            fps: 30,
            size: (128, 64),
            white: false,
        }
    }
    fn folder() -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/export")
            .join(format!(
                "{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn private_references_stay_out_of_exports() -> io::Result<()> {
        use theo_core::{Item, Kind as K, Op, Value as V, storage};
        let root = folder();
        let mut editor = Editor::new(Project::new("手元の作品".into(), 128, 64).unwrap());
        let mut clean = editor.project().clone();
        clean.white = true;
        let mut secrets = vec!["手元の作品".to_owned()];
        for (name, color) in [
            ("選んだ赤", [255, 0, 0, 255]),
            ("外した緑", [0, 255, 0, 255]),
        ] {
            let path = root.join(format!("{name}.png"));
            save_png(&path, (128, 64), &color.repeat(128 * 64))?;
            let p = editor.project();
            let asset = p.next_id(K::Asset);
            let reference = p.next_id(K::Reference);
            let note = p.next_id(K::Note);
            let memo = format!("囲みの言葉{name}");
            let source = format!("手元だけ/{name}.png");
            let import = storage::import_asset(
                &root,
                &path,
                Item::new(asset, None).with("type", V::Choice("image".into())),
            )?
            .finish()?;
            editor
                .manual(vec![
                    import,
                    Op::Create(
                        Item::new(reference, None)
                            .with("name", V::Text(name.into()))
                            .with("asset", V::Ref(Some(asset)))
                            .with("type", V::Choice("image".into()))
                            .with("source", V::Text(source.clone()))
                            .with("preference", V::Text("手元の評価".into())),
                    ),
                    Op::Create(
                        Item::new(note, None)
                            .with("reference", V::Ref(Some(reference)))
                            .with("memo", V::Text(memo.clone())),
                    ),
                ])
                .unwrap();
            secrets.extend([name.to_owned(), memo, source, "手元の評価".into()]);
        }
        secrets.extend(editor.project().asset_hashes());
        let work = root.join("work");
        storage::Writer::new(work.clone())
            .submit(editor.project(), storage::Mode::Create)
            .recv()
            .unwrap()?;
        let reopened = storage::open(&work)?;
        assert_eq!(&reopened, editor.project());
        let editor = Editor::new(reopened);
        let renderer = render::Renderer::new()?;
        for kind in [Kind::Still, Kind::Sequence, Kind::Movie] {
            let opt = Options {
                kind,
                fps: 24,
                end: 0.125,
                white: clean.white,
                ..options()
            };
            let mut job = Job::start(editor.project().clone(), opt, &root)?;
            job.result = Some(Ok(job.handle.take().unwrap().join().unwrap()?));
            let settings: serde_json::Value =
                serde_json::from_slice(&fs::read(job.dir.join("設定.json"))?)?;
            assert_eq!(settings, serde_json::json!({"設定":opt, "枚数":job.total}));
            for entry in fs::read_dir(&job.dir)? {
                let bytes = fs::read(entry?.path())?;
                for secret in &secrets {
                    assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
                }
            }
            for i in 0..job.total {
                let time = f64::from(i) / f64::from(opt.fps);
                let expected = renderer.frame_at(&clean, clean.selected_stage(), time.into())?;
                if kind != Kind::Movie {
                    let actual = read_frame(
                        &job.dir.join(if kind == Kind::Still {
                            file_name(&clean.name, "png")
                        } else {
                            format!("{i:06}.png")
                        }),
                        opt.size,
                    )?;
                    assert_eq!(actual, expected);
                } else {
                    assert!(!job.dir.join(format!("{i:06}.png")).exists());
                    let frame = theo_media::frame_at(
                        &job.dir.join(file_name(&clean.name, "mp4")),
                        time,
                        &Default::default(),
                    )?;
                    assert_eq!(frame.pixels.dimensions(), opt.size);
                    let (pixels, remainder) = expected.as_chunks::<4>();
                    assert!(remainder.is_empty());
                    assert_eq!(frame.pixels.pixels().len(), pixels.len());
                    for (pixel, original) in frame.pixels.pixels().zip(pixels) {
                        for channel in 0..3 {
                            assert!(pixel[channel].abs_diff(original[channel]) < 16);
                        }
                    }
                }
            }
            if kind != Kind::Movie {
                use egui_kittest::{Harness, kittest::Queryable};
                let mut panel = PanelState {
                    job: Some(job),
                    ..Default::default()
                };
                let mut ready = false;
                let mut h = Harness::new_ui(|ui| {
                    if ready {
                        panel.progress(ui);
                    } else {
                        ui.ctx().set_fonts(crate::ui::fonts::system());
                        ready = true;
                    }
                });
                h.run_steps(2);
                h.get_by_label("フォルダを開く");
                h.get_by_label("見る");
            }
        }
        Ok(())
    }

    #[test]
    fn end_excluded_and_existing_files_survive() -> io::Result<()> {
        let mut opt = options();
        assert_eq!(opt.count()?, 180);
        opt.start = 0.1;
        opt.end = 0.4;
        assert_eq!(opt.count()?, 9);
        opt.end = opt.start;
        assert!(opt.count().is_err());
        let root = folder();
        let dir = directory(&root)?;
        assert_ne!(dir, directory(&root)?);
        let path = dir.join("000000.png");
        let rgba = [110, 47, 222, 71];
        save_png(&path, (1, 1), &rgba)?;
        assert!(save_png(&path, (1, 1), &[0; 4]).is_err());
        assert_eq!(image::open(path).unwrap().into_rgba8().as_raw(), &rgba);
        Ok(())
    }
    #[test]
    fn still_uses_the_work_title_without_leaving_the_output_folder() {
        assert_eq!(file_name("朝の空", "png"), "朝の空.png");
        assert_eq!(file_name("../空", "png"), ".._空.png");
        assert_eq!(file_name("NUL", "png"), "_NUL.png");
        assert_eq!(file_name("朝の空", "mp4"), "朝の空.mp4");
    }

    #[test]
    fn resume_keeps_first_png_and_frozen_time() -> io::Result<()> {
        let mut editor = Editor::new(Project::new("加筆".into(), 128, 64).unwrap());
        editor.begin([10., 10.]).unwrap();
        editor.line([100., 40.]).unwrap();
        editor.finish(false);
        editor.edit(Edit::Key(0., 35.)).unwrap();
        editor.edit(Edit::Key(1., 215.)).unwrap();
        let mut opt = options();
        opt.fps = 2;
        opt.end = 1.;
        let dir = folder();
        let plan = Plan {
            p: editor.project().clone(),
            dir: dir.clone(),
            count: opt.count()?,
            opt,
        };
        let progress = Progress::default();
        let r = render::Renderer::new()?;
        let first = r.frame_at(&plan.p, plan.p.selected_stage(), 0.0.into())?;
        save_png(&dir.join("000000.png"), opt.size, &first)?;
        progress.done.store(1, Relaxed);
        progress.stop.store(true, Relaxed);
        assert_eq!(
            plan.run(&progress).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        editor.undo();
        progress.stop.store(false, Relaxed);
        let saved = dir.join("000000.png");
        fs::write(&saved, b"broken")?;
        let error = plan.run(&progress).unwrap_err();
        assert!(error.to_string().contains("000000.png"));
        assert_eq!(fs::read(&saved)?, b"broken");
        fs::remove_file(&saved)?;
        plan.run(&progress)?;
        progress.done.store(1, Relaxed);
        fs::remove_file(dir.join("000001.png"))?;
        plan.run(&progress)?;
        let next = r.frame_at(&plan.p, plan.p.selected_stage(), 0.5.into())?;
        assert!(first != next);
        for (i, expected) in [first, next].into_iter().enumerate() {
            let actual = image::open(dir.join(format!("{i:06}.png")))
                .unwrap()
                .into_rgba8()
                .into_raw();
            assert!(actual == expected);
        }
        assert!(!dir.join("000002.png").exists());
        Ok(())
    }
}
