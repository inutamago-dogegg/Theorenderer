use super::*;
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    time::Duration,
};

pub(super) const OPEN: &str =
    "音を開けませんでした。棚の音は残っています。既定の再生アプリを確認してください。";
const SOURCE: &str = "棚の音を読めません。保存したツールで元の音を確認してください。";
const FORMAT: &str =
    "音の形式を確認できません。棚はそのままです。保存したツールで音を確認してください。";
const COPY: &str =
    "音の写しを作れません。棚はそのままです。保存先の空きと書き込みの許可を確認してください。";

fn u32le(b: &[u8]) -> u64 {
    u32::from_le_bytes(b[..4].try_into().unwrap()) as u64
}

fn wave(file: &mut fs::File, len: u64) -> Option<f64> {
    let mut header = [0; 12];
    file.read_exact(&mut header).ok()?;
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" || u32le(&header[4..]) + 8 != len {
        return None;
    }
    let mut rate = 0;
    let mut align = 0;
    for _ in 0..1024 {
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk).ok()?;
        let size = u32le(&chunk[4..]);
        let end = file.stream_position().ok()? + size;
        if end > len {
            return None;
        }
        match &chunk[..4] {
            b"fmt " if size >= 16 => {
                let mut f = [0; 16];
                file.read_exact(&mut f).ok()?;
                let word = |i: usize| u16::from_le_bytes([f[i], f[i + 1]]) as u64;
                rate = u32le(&f[8..]);
                align = word(12);
                if !matches!(word(0), 1 | 3 | 65534)
                    || word(2) == 0
                    || word(14) == 0
                    || align != word(2) * word(14).div_ceil(8)
                    || rate == 0
                    || rate != u32le(&f[4..]) * align
                {
                    return None;
                }
            }
            b"data" if rate > 0 && size > 0 && size.is_multiple_of(align) => {
                return Some(size as f64 / rate as f64);
            }
            _ => {}
        }
        file.seek(SeekFrom::Start(end + size % 2)).ok()?;
    }
    None
}

pub(super) fn duration(shelf: &Shelf, id: &str, ext: &str) -> Option<f64> {
    let mut file = storage::clips::song::original(shelf, id).ok()?;
    if ext != "wav" {
        return match theo_song::inspect_file(file) {
            Ok(info) => info.duration(),
            Err(
                theo_song::Error::Unsupported { duration, .. }
                | theo_song::Error::Protected { duration, .. },
            ) => duration,
            Err(_) => None,
        }
        .map(|n| n.as_secs_f64());
    }
    let len = file.metadata().ok()?.len();
    wave(&mut file, len)
}

fn mp3_frame(f: &mut fs::File) -> Option<u64> {
    let mut b = [0; 4];
    f.read_exact(&mut b).ok()?;
    let version = (b[1] >> 3) & 3;
    if b[0] != 255 || b[1] & 0xe6 != 0xe2 || version == 1 {
        return None;
    }
    let index = (b[2] >> 4) as usize;
    let rates = if version == 3 {
        [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ]
    } else {
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160]
    };
    let bitrate = *rates.get(index)?;
    if bitrate == 0 {
        return None;
    }
    let hz = *[44100u64, 48000, 32000].get(((b[2] >> 2) & 3) as usize)? >> (3 - version).min(2);
    Some((if version == 3 { 144000 } else { 72000 }) * bitrate / hz + u64::from((b[2] >> 1) & 1))
}

fn compressed(file: &mut fs::File, len: u64, ext: &str) -> Option<()> {
    let mut b = [0; 10];
    file.read_exact(&mut b).ok()?;
    if ext == "mp3" {
        let mut offset = 0;
        if &b[..3] == b"ID3" {
            if !(2..=4).contains(&b[3]) || b[6..].iter().any(|n| *n >= 128) {
                return None;
            }
            offset = 10 + b[6..].iter().fold(0u64, |n, v| n * 128 + u64::from(*v));
        }
        file.seek(SeekFrom::Start(offset)).ok()?;
        offset += mp3_frame(file)?;
        file.seek(SeekFrom::Start(offset)).ok()?;
        return (offset + mp3_frame(file)? <= len).then_some(());
    }
    if ext != "ogg" || &b[..6] != b"OggS\0\x02" {
        return None;
    }
    // 識別情報だけでは音にならない。同じストリームの音声パケットまでたどる。
    file.rewind().ok()?;
    let mut serial = 0;
    let mut packets = 0;
    let mut continued = false;
    for sequence in 0..1024 {
        let mut page = [0; 27];
        file.read_exact(&mut page).ok()?;
        if sequence == 0 {
            serial = u32le(&page[14..]);
        }
        if &page[..5] != b"OggS\0"
            || u32le(&page[14..]) != serial
            || u32le(&page[18..]) != sequence
            || (page[5] & 1 != 0) != continued
        {
            return None;
        }
        let mut sizes = vec![0; page[26] as usize];
        file.read_exact(&mut sizes).ok()?;
        let end = file.stream_position().ok()? + sizes.iter().map(|v| u64::from(*v)).sum::<u64>();
        if end > len {
            return None;
        }
        if sequence == 0 {
            let mut head = [0; 19];
            file.read_exact(&mut head).ok()?;
            packets = if *sizes.first()? >= 19 && &head[..8] == b"OpusHead" && head[9] > 0 {
                2
            } else if *sizes.first()? >= 30
                && &head[..7] == b"\x01vorbis"
                && head[11] > 0
                && u32le(&head[12..]) > 0
            {
                3
            } else {
                return None;
            };
        }
        for size in sizes {
            let nonempty = continued || size > 0;
            continued = size == 255;
            if !continued {
                if !nonempty {
                    return None;
                }
                if packets == 0 {
                    return Some(());
                }
                packets -= 1;
            }
        }
        if page[5] & 4 != 0 {
            return None;
        }
        file.seek(SeekFrom::Start(end)).ok()?;
    }
    None
}

pub(super) fn listen(shelf: &Shelf, id: &str, ext: &str) -> Result<PathBuf, &'static str> {
    if !matches!(ext, "wav" | "mp3" | "ogg") {
        return Err(FORMAT);
    }
    let source = shelf.source(id).map_err(|_| SOURCE)?;
    if shelf.info(id).map_err(|_| SOURCE)?["ext"].as_str() != Some(ext) {
        return Err(FORMAT);
    }
    let len = source.metadata().map_err(|_| SOURCE)?.len();
    if len > theocore::shelf::stream::MAX {
        return Err(SOURCE);
    }
    let dir = storage::clips::staging().map_err(|_| COPY)?;
    theocore::shelf::safe(&dir).map_err(|_| COPY)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| COPY)?
        .as_nanos();
    let path = dir.join(format!("listen-{}-{stamp}.{ext}", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|_| COPY)?;
    let result = (|| {
        if io::copy(&mut source.take(len + 1), &mut file).map_err(|_| COPY)? != len {
            return Err(SOURCE);
        }
        file.rewind().map_err(|_| COPY)?;
        if ext == "wav" {
            wave(&mut file, len).ok_or(FORMAT)?;
        } else {
            compressed(&mut file, len, ext).ok_or(FORMAT)?;
        }
        drop(file);
        launch(&path).map_err(|_| OPEN)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&path);
    }
    result.map(|_| path)
}

// 起動を仲介するプロセスが終了しても、再生アプリは読み続けることがある。
pub(super) fn cleanup() {
    let Some(age) = uptime() else { return };
    let Ok(dir) = storage::clips::staging() else {
        return;
    };
    if theocore::shelf::safe(&dir).is_err() {
        return;
    }
    let Ok(files) = fs::read_dir(dir) else { return };
    for file in files.flatten() {
        let name = file.file_name();
        let Some((stem, "wav" | "ogg" | "mp3" | "flac" | "m4a")) = name
            .to_str()
            .and_then(|n| n.strip_prefix("listen-"))
            .and_then(|n| n.rsplit_once('.'))
        else {
            continue;
        };
        if stem
            .split_once('-')
            .is_some_and(|(p, t)| p.parse::<u32>().is_ok() && t.parse::<u128>().is_ok())
            && let Ok(meta) = file.metadata()
            && meta.is_file()
            && let Ok(time) = meta.modified()
            && time
                .elapsed()
                .is_ok_and(|d| d > age + Duration::from_secs(60))
        {
            let _ = fs::remove_file(file.path());
        }
    }
}

#[cfg(windows)]
fn uptime() -> Option<Duration> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount64() -> u64;
    }
    Some(Duration::from_millis(unsafe { GetTickCount64() }))
}
#[cfg(target_os = "linux")]
fn uptime() -> Option<Duration> {
    Duration::try_from_secs_f64(
        fs::read_to_string("/proc/uptime")
            .ok()?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?,
    )
    .ok()
}
#[cfg(target_os = "macos")]
fn uptime() -> Option<Duration> {
    let mut t = std::mem::MaybeUninit::<libc::timeval>::uninit();
    let mut size = std::mem::size_of::<libc::timeval>();
    if unsafe {
        libc::sysctlbyname(
            c"kern.boottime".as_ptr(),
            t.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    } != 0
    {
        return None;
    }
    (std::time::UNIX_EPOCH + Duration::from_secs(unsafe { t.assume_init() }.tv_sec as u64))
        .elapsed()
        .ok()
}

#[cfg(any(test, feature = "replay"))]
pub(in crate::ui::references) fn launch(path: &Path) -> io::Result<()> {
    assert_eq!(path.parent(), Some(storage::clips::staging()?.as_path()));
    assert!(path.is_file());
    Ok(())
}
#[cfg(all(not(any(test, feature = "replay")), windows))]
pub(in crate::ui::references) fn launch(path: &Path) -> io::Result<()> {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, PCWSTR, w},
    };
    let file = HSTRING::from(path.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(io::Error::other(OPEN))
    }
}
#[cfg(all(not(any(test, feature = "replay")), unix))]
pub(in crate::ui::references) fn launch(path: &Path) -> io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    if std::process::Command::new(program)
        .arg(path)
        .status()?
        .success()
    {
        Ok(())
    } else {
        Err(io::Error::other(OPEN))
    }
}
