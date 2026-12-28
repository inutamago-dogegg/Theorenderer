use super::*;
#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;
use std::{
    io::BufRead,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::Duration,
};

#[cfg(windows)]
#[path = "mf.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "av.rs"]
mod native;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    MediaFoundation,
    AvFoundation,
    Ffmpeg,
}

#[derive(Debug)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub rotation: i32,
    pub duration: f64,
    pub fps: f64,
}
pub struct Video {
    #[cfg(any(windows, target_os = "macos"))]
    native: Option<native::Reader>,
    fallback: Option<String>,
    pub info: Info,
    path: PathBuf,
    c: Cancel,
    stream: Option<Stream>,
    pending: Option<Frame>,
    current: Option<f64>,
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn command(name: &str) -> Command {
    let mut cmd = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args([
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpeg,mpegts,asf,flv,ogg",
            "-max_alloc",
            "134217728",
            "-threads",
            "1",
        ]);
    cmd
}
fn launch(cmd: &mut Command) -> io::Result<Process> {
    cmd.spawn().map(Process).map_err(|e| {
        if cfg!(target_os = "linux") && e.kind() == io::ErrorKind::NotFound {
            return io::Error::new(
                io::ErrorKind::Unsupported,
                "動画を開けません。FFmpeg が見つかりません。FFmpeg をインストールしてください（Ubuntu では sudo apt install ffmpeg）。記録は残っています。",
            );
        }
        let name = cmd.get_program().to_string_lossy();
        io::Error::other(format!(
            "{name} を起動できません。ffmpeg と ffprobe のインストール先と PATH を確認してください。({e})"
        ))
    })
}
fn receive<T>(rx: &Receiver<T>, c: &Cancel) -> io::Result<Option<T>> {
    loop {
        c.check()?;
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(v) => return Ok(Some(v)),
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(_) => continue,
        }
    }
}
struct Stream {
    process: Process,
    times: Receiver<f64>,
    images: Receiver<io::Result<Vec<u8>>>,
}
impl Video {
    pub fn open(path: &Path, c: Cancel) -> io::Result<Self> {
        c.check()?;
        let path = path.canonicalize().map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("動画の場所と読み取り権限を確認してください。({e})"),
            )
        })?;
        if !path.is_file() {
            return Err(bad());
        }
        #[cfg(any(windows, target_os = "macos"))]
        let reason = match native::Reader::open(&path).and_then(|(mut r, info)| {
            let first = r.read(&c)?.ok_or_else(bad)?;
            Ok((r, info, first))
        }) {
            Ok((r, info, first)) => {
                return Ok(Self {
                    native: Some(r),
                    info,
                    path,
                    c,
                    stream: None,
                    pending: Some(first),
                    current: None,
                    fallback: None,
                });
            }
            Err(e) => Some(format!("{} で動画を読めませんでした。{e}", native::NAME)),
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let reason: Option<String> = None;
        c.check()?;
        let mut v = Self::ffmpeg(path, c).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("{}{}", reason.as_deref().unwrap_or_default(), e),
            )
        })?;
        v.fallback = reason;
        Ok(v)
    }
    pub fn backend(&self) -> Backend {
        #[cfg(any(windows, target_os = "macos"))]
        if self.native.is_some() {
            return native::BACKEND;
        }
        Backend::Ffmpeg
    }
    pub fn fallback_reason(&self) -> Option<&str> {
        self.fallback.as_deref()
    }
    fn ffmpeg(path: PathBuf, c: Cancel) -> io::Result<Self> {
        let mut p=launch(command("ffprobe").args(["-v","error","-select_streams","v:0","-show_entries","stream=width,height,avg_frame_rate,duration:stream_side_data=rotation:format=duration","-of","default=nw=1","-i"]).arg(&path).stderr(Stdio::null()))?;
        let out = p.0.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::Builder::new().spawn(move || {
            let mut s = String::new();
            let _ = tx.send(out.take(65536).read_to_string(&mut s).map(|_| s));
        })?;
        let s = receive(&rx, &c)?.ok_or_else(bad)??;
        if !p.0.wait()?.success() {
            return Err(bad());
        }
        let value = |key: &str| {
            s.lines()
                .filter_map(|l| l.strip_prefix(key))
                .find(|v| *v != "N/A")
                .ok_or_else(bad)
        };
        let mut width = value("width=")?.parse().map_err(|_| bad())?;
        let mut height = value("height=")?.parse().map_err(|_| bad())?;
        size(width, height)?;
        let rotation: i32 = value("rotation=")
            .unwrap_or("0")
            .parse()
            .map_err(|_| bad())?;
        let rotation = if rotation == -180 { 180 } else { rotation };
        if rotation % 90 != 0 {
            return Err(bad());
        }
        if rotation % 180 != 0 {
            std::mem::swap(&mut width, &mut height)
        }
        let duration: f64 = value("duration=")?.parse().map_err(|_| bad())?;
        let (a, b) = value("avg_frame_rate=")?.split_once('/').ok_or_else(bad)?;
        let fps = a.parse::<f64>().map_err(|_| bad())? / b.parse::<f64>().map_err(|_| bad())?;
        if ![fps, duration].iter().all(|v| v.is_finite() && *v > 0.) {
            return Err(bad());
        }
        let mut video = Self {
            #[cfg(any(windows, target_os = "macos"))]
            native: None,
            fallback: None,
            info: Info {
                width,
                height,
                rotation,
                duration,
                fps,
            },
            path,
            c,
            stream: None,
            pending: None,
            current: None,
        };
        video.seek(0.)?;
        video.pending = Some(video.read()?.ok_or_else(bad)?);
        Ok(video)
    }
    fn seek(&mut self, t: f64) -> io::Result<()> {
        self.c.check()?;
        self.stream = None;
        self.pending = None;
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(r) = &mut self.native {
            return r.seek(t);
        }
        let Info { width, height, .. } = self.info;
        let mut p = launch(
            command("ffmpeg")
                .args([
                    "-nostdin",
                    "-nostats",
                    "-xerror",
                    "-copyts",
                    "-start_at_zero",
                    "-ss",
                    &format!("{t:.6}"),
                    "-i",
                ])
                .arg(&self.path)
                .args([
                    "-map",
                    "0:v:0",
                    "-an",
                    "-sn",
                    "-vf",
                    &format!("scale={width}:{height}:flags=neighbor+accurate_rnd,format=rgba,settb=AVTB,showinfo"),
                    "-fps_mode",
                    "passthrough",
                    "-threads",
                    "1",
                    "-pix_fmt",
                    "rgba",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ]),
        )?;
        let err = p.0.stderr.take().unwrap();
        let mut out = p.0.stdout.take().unwrap();
        let (tx, times) = mpsc::sync_channel(8);
        thread::Builder::new().spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if line.contains("Parsed_showinfo")
                    && let Some((_, rest)) = line.split_once(" pts:")
                    && let Some(us) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|v| v.parse::<i64>().ok())
                    && tx.send(us as f64 / 1e6).is_err()
                {
                    break;
                }
            }
        })?;
        let (tx, images) = mpsc::sync_channel(0);
        thread::Builder::new().spawn(move || {
            loop {
                let mut buf = vec![0; (width * height * 4) as usize];
                if let Err(e) = out.read_exact(&mut buf) {
                    if e.kind() != io::ErrorKind::UnexpectedEof {
                        let _ = tx.send(Err(e));
                    }
                    break;
                }
                if tx.send(Ok(buf)).is_err() {
                    break;
                }
            }
        })?;
        self.stream = Some(Stream {
            process: p,
            times,
            images,
        });
        Ok(())
    }
    fn read(&mut self) -> io::Result<Option<Frame>> {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(r) = &mut self.native {
            return r.read(&self.c);
        }
        let s = self.stream.as_mut().ok_or_else(bad)?;
        let Some(bytes) = receive(&s.images, &self.c)? else {
            if !s.process.0.wait()?.success() {
                return Err(bad());
            }
            return Ok(None);
        };
        let seconds = receive(&s.times, &self.c)?.ok_or_else(bad)?;
        let pixels =
            RgbaImage::from_raw(self.info.width, self.info.height, bytes?).ok_or_else(bad)?;
        Ok(Some(Frame {
            seconds,
            pixels,
            profile: Profile::Unknown,
        }))
    }
    /// 表示中のコマを返す。次のコマは先読みした一枚を使う。
    pub fn at(&mut self, t: f64) -> io::Result<Frame> {
        self.find(t, false)
    }
    fn find(&mut self, t: f64, previous: bool) -> io::Result<Frame> {
        if !t.is_finite() || t < 0. || t >= self.info.duration {
            return Err(bad());
        }
        // 各読み込み経路が返す表示時刻と同じマイクロ秒単位で比べる。
        let t = (t * 1e6).round() / 1e6;
        let mut span = (2. / self.info.fps).max(0.1);
        loop {
            let start = (t - span).max(0.);
            self.seek(start)?;
            let mut found = None;
            while let Some(f) = self.read()? {
                if f.seconds > t || (previous && f.seconds == t) {
                    self.pending = Some(f);
                    break;
                }
                found = Some(f);
            }
            if let Some(f) = found {
                self.current = Some(f.seconds);
                return Ok(f);
            }
            if start == 0. {
                return Err(bad());
            }
            span *= 2.;
        }
    }
    pub fn previous(&mut self) -> io::Result<Option<Frame>> {
        match self.current {
            Some(t) if t > 0. => self.find(t, true).map(Some),
            _ => Ok(None),
        }
    }
    pub fn next_frame(&mut self) -> io::Result<Option<Frame>> {
        self.c.check()?;
        let next = if self.pending.is_some() {
            self.pending.take()
        } else {
            self.read()?
        };
        if let Some(f) = &next {
            self.current = Some(f.seconds)
        }
        Ok(next)
    }
}
