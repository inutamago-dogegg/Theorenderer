//! 時刻は先頭からの秒。絵は表示向き、左上原点、α乗算前。
mod encode;
#[cfg(windows)]
mod mf_runtime;
pub mod svg;
mod video;
pub use encode::movie;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use std::{
    fs,
    io::{self, BufReader, Read, Seek},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
pub use video::{Backend, Info, Video};

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed)
    }
    fn check(&self) -> io::Result<()> {
        if self.0.load(Ordering::Relaxed) {
            Err(io::Error::other(
                "読み込みを取りやめました。原本はそのままです。",
            ))
        } else {
            Ok(())
        }
    }
}
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "資料を読めませんでした。原本はそのままです。形式と大きさを確認してください。",
    )
}
fn size(w: u32, h: u32) -> io::Result<()> {
    if w == 0 || h == 0 || w > 32768 || h > 32768 || u64::from(w) * u64::from(h) > 32_000_000 {
        Err(bad())
    } else {
        Ok(())
    }
}
#[derive(Debug, PartialEq)]
pub enum Profile {
    Absent,
    ConvertedToSrgb,
    Unconverted(Vec<u8>),
    Unknown,
}
#[derive(Debug)]
pub struct Frame {
    pub pixels: RgbaImage,
    pub seconds: f64,
    pub profile: Profile,
}
struct Input<'a>(fs::File, &'a Cancel);
impl Read for Input<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.1.check()?;
        self.0.read(b)
    }
}
impl Seek for Input<'_> {
    fn seek(&mut self, s: io::SeekFrom) -> io::Result<u64> {
        self.1.check()?;
        self.0.seek(s)
    }
}
fn reader<'a>(path: &Path, c: &'a Cancel) -> io::Result<BufReader<Input<'a>>> {
    c.check()?;
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(bad());
    }
    Ok(BufReader::new(Input(file, c)))
}
fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(32768);
    l.max_image_height = Some(32768);
    l.max_alloc = Some(256 << 20);
    l
}
pub fn picture(path: &Path, c: &Cancel) -> io::Result<Frame> {
    let mut r = ImageReader::new(reader(path, c)?).with_guessed_format()?;
    r.limits(limits());
    let mut d = r.into_decoder().map_err(io::Error::other)?;
    let (w, h) = d.dimensions();
    size(w, h)?;
    if d.total_bytes() > 256 << 20 {
        return Err(bad());
    }
    let orientation = d.orientation().map_err(io::Error::other)?;
    let mut profile = match d.icc_profile() {
        Ok(Some(p)) => Profile::Unconverted(p),
        Ok(None) => Profile::Absent,
        Err(_) => Profile::Unknown,
    };
    let mut img = DynamicImage::from_decoder(d).map_err(io::Error::other)?;
    c.check()?;
    img.apply_orientation(orientation);
    let mut pixels = img.into_rgba8();
    if let Profile::Unconverted(bytes) = &profile {
        use moxcms::{ColorProfile, Layout};
        if let Ok(src) = ColorProfile::new_from_slice(bytes)
            && let Ok(transform) = src.create_transform_8bit(
                Layout::Rgba,
                &ColorProfile::new_srgb(),
                Layout::Rgba,
                Default::default(),
            )
        {
            let mut out = RgbaImage::new(pixels.width(), pixels.height());
            let mut ok = true;
            for (src, dst) in pixels.chunks(65536).zip(out.chunks_mut(65536)) {
                c.check()?;
                if transform.transform(src, dst).is_err() {
                    ok = false;
                    break;
                }
            }
            if ok {
                pixels = out;
                profile = Profile::ConvertedToSrgb;
            }
        }
    }
    Ok(Frame {
        pixels,
        seconds: 0.,
        profile,
    })
}
/// 合成済みのコマとその表示秒数を順番に返す。
pub fn gif<'a>(
    path: &Path,
    c: &'a Cancel,
) -> io::Result<impl Iterator<Item = io::Result<(Frame, f64)>> + 'a> {
    let mut d = image::codecs::gif::GifDecoder::new(reader(path, c)?).map_err(io::Error::other)?;
    let (w, h) = d.dimensions();
    size(w, h)?;
    d.set_limits(limits()).map_err(io::Error::other)?;
    let mut seconds = 0.;
    Ok(d.into_frames().map(move |f| {
        c.check()?;
        let f = f.map_err(io::Error::other)?;
        let (a, b) = f.delay().numer_denom_ms();
        let delay = a as f64 / b as f64 / 1000.;
        let frame = Frame {
            pixels: f.into_buffer(),
            seconds,
            profile: Profile::Unknown,
        };
        seconds += delay;
        Ok((frame, delay))
    }))
}
pub struct Sequence {
    pub files: Vec<(u64, PathBuf)>,
    pub missing: Vec<std::ops::Range<u64>>,
    fps: f64,
}
fn parts(p: &Path) -> Option<(&str, u64)> {
    let s = p.file_stem()?.to_str()?;
    let prefix = s.trim_end_matches(|x: char| x.is_ascii_digit());
    Some((prefix, s[prefix.len()..].parse().ok()?))
}
impl Sequence {
    pub fn open(path: &Path, fps: f64, c: &Cancel) -> io::Result<Self> {
        let folder = path.is_dir();
        let dir = if folder {
            path
        } else {
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
        };
        let mut groups = std::collections::BTreeMap::<String, Vec<_>>::new();
        let selected = if folder {
            None
        } else {
            Some(parts(path).ok_or_else(bad)?.0)
        };
        for entry in fs::read_dir(dir)? {
            c.check()?;
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let p = entry.path();
            let Some((prefix, n)) = parts(&p) else {
                continue;
            };
            if selected.is_some_and(|s| s != prefix) {
                continue;
            }
            if ImageReader::new(reader(&p, c)?)
                .with_guessed_format()?
                .format()
                .is_some()
            {
                groups.entry(prefix.into()).or_default().push((n, p));
            }
        }
        let mut files = groups.into_values().max_by_key(Vec::len).ok_or_else(bad)?;
        files.sort();
        let mut missing = vec![];
        for pair in files.windows(2) {
            let a = pair[0].0;
            let b = pair[1].0;
            if a == b {
                return Err(bad());
            }
            if a + 1 < b {
                missing.push(a + 1..b)
            }
        }
        let mut seq = Self {
            files,
            missing,
            fps,
        };
        seq.set_fps(fps)?;
        Ok(seq)
    }
    pub fn set_fps(&mut self, fps: f64) -> io::Result<()> {
        if !fps.is_finite() || fps <= 0. {
            return Err(bad());
        }
        self.fps = fps;
        Ok(())
    }
    pub fn frame(&self, index: usize, c: &Cancel) -> io::Result<Frame> {
        let (n, p) = self.files.get(index).ok_or_else(bad)?;
        let mut f = picture(p, c)?;
        f.seconds = (n - self.files[0].0) as f64 / self.fps;
        Ok(f)
    }
}
pub fn frame_at(path: &Path, seconds: f64, c: &Cancel) -> io::Result<Frame> {
    if !seconds.is_finite() || seconds < 0. {
        return Err(bad());
    }
    let format = ImageReader::new(reader(path, c)?)
        .with_guessed_format()?
        .format();
    let frame = match format {
        None => Video::open(path, c.clone())?.at(seconds)?,
        Some(ImageFormat::Gif) => {
            let mut found = None;
            for pair in gif(path, c)? {
                let (f, d) = pair?;
                let end = f.seconds + d;
                found = Some(f);
                if end > seconds {
                    break;
                }
            }
            found.ok_or_else(bad)?
        }
        _ => picture(path, c)?,
    };
    Ok(frame)
}
pub fn thumbnail(
    path: PathBuf,
    seconds: f64,
    c: Cancel,
) -> io::Result<thread::JoinHandle<io::Result<Frame>>> {
    thread::Builder::new().spawn(move || {
        let mut frame = frame_at(&path, seconds, &c)?;
        c.check()?;
        if frame.pixels.width().max(frame.pixels.height()) > 256 {
            frame.pixels = DynamicImage::ImageRgba8(frame.pixels)
                .thumbnail(256, 256)
                .into_rgba8();
        }
        c.check()?;
        Ok(frame)
    })
}

#[cfg(test)]
mod tests;
