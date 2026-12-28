use super::*;
use read::Reader;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Instant,
};

fn dir() -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/song-tests");
    fs::create_dir_all(&p).unwrap();
    p
}
#[test]
fn formats_and_content_probe() {
    for ext in ["wav", "flac", "ogg", "mp3", "m4a"] {
        let path = format!("fixtures/wave.{ext}");
        let mut r = Reader::open(Path::new(&path)).unwrap_or_else(|e| panic!("{ext}: {e:?}"));
        assert_eq!((r.info.channels, r.info.rate), (2, 44100));
        if ext == "mp3" {
            assert_eq!(r.info.title.as_deref(), Some("Wave"))
        }
        assert!((r.info.duration().unwrap().as_secs_f64() - 0.5).abs() < 0.06);
        let mut count = 0;
        let mut max = 0f32;
        while let Some(x) = r.next().unwrap() {
            count += 1;
            max = max.max(x[0].abs());
        }
        assert!((21000..24500).contains(&count), "{ext} {count}");
        assert!(max > 0.3, "{ext}");
    }
    let p = dir().join("renamed.bin");
    fs::copy("fixtures/wave.wav", &p).unwrap();
    assert_eq!(Reader::open(&p).unwrap().info.rate, 44100);
}
#[test]
fn vorbis_rewind_matches_first_page() {
    let mut r = Reader::open(Path::new("fixtures/wave.ogg")).unwrap();
    let mut first = Vec::new();
    while let Some(frame) = r.next().unwrap() {
        first.push([frame[0], frame[1]]);
    }
    assert_eq!(first.len(), 22050);
    r.seek(0).unwrap();
    for (i, expected) in first.iter().enumerate() {
        assert_eq!(r.next().unwrap().unwrap(), &expected[..], "frame {i}");
    }
    assert!(r.next().unwrap().is_none());
}
#[test]
fn seek_matches_continuous_decode() {
    for ext in ["wav", "flac", "ogg", "mp3", "m4a"] {
        let path = format!("fixtures/wave.{ext}");
        let mut r = Reader::open(Path::new(&path)).unwrap();
        let samples: Vec<_> = (0..20000).map(|_| r.next().unwrap().unwrap()[0]).collect();
        for start in [18017, 301, 12563] {
            r.seek(start as u64).unwrap();
            for &expected in &samples[start..start + 256] {
                let actual = r.next().unwrap().unwrap()[0];
                assert!((actual - expected).abs() < 0.01, "{ext} at {start}");
            }
        }
    }
}
#[test]
fn cancelling_stops_decode_after_the_first_batch() {
    let mut r = Reader::open(Path::new("fixtures/wave.wav")).unwrap();
    let flag = AtomicBool::new(false);
    let mut batches = 0;
    wave::scan(&mut r, 0..22050, 2, &flag, |batch| {
        assert_eq!(batch.len(), 128);
        batches += 1;
        flag.store(true, Ordering::Release);
        true
    })
    .unwrap();
    assert_eq!((batches, r.pos), (1, 256));
}
#[test]
fn errors() {
    let p = dir().join("damaged.wav");
    fs::write(&p, b"not audio").unwrap();
    assert_eq!(Reader::open(&p).err(), Some(Error::Unsupported));
    fs::write(&p, b"\0\0\0\x08ftyp\0\0\0\x08enca").unwrap();
    assert_eq!(Reader::open(&p).err(), Some(Error::Protected));
    let data = fs::read("fixtures/wave.wav").unwrap();
    fs::write(&p, &data[..40000]).unwrap();
    let result = Reader::open(&p).and_then(|mut r| {
        while r.next()?.is_some() {}
        Ok(())
    });
    assert_eq!(result, Err(Error::Corrupt));
    fs::remove_file(&p).unwrap();
    assert_eq!(Reader::open(&p).err(), Some(Error::Missing));
    assert_eq!(
        Error::from(io::Error::from(io::ErrorKind::PermissionDenied)),
        Error::Permission
    );
}
#[test]
fn wave_without_device() {
    let task = Waveform::start("fixtures/wave.wav".into(), 0..22050, 1000).unwrap();
    let bins: Vec<_> = task.batches().iter().flat_map(Result::unwrap).collect();
    assert_eq!(bins.len(), 23);
    assert_eq!(bins.last().unwrap().frames, 50);
    assert!(bins[0].min < -0.49 && bins[0].max > 0.49 && bins[0].rms > 0.34);
    let mut task = Waveform::start("fixtures/wave.wav".into(), 100..20000, 1).unwrap();
    assert_eq!(task.batches().recv().unwrap().unwrap()[0].start, 100);
    task.cancel();
    assert!(task.batches().recv().is_err());
}
#[test]
fn bounded_decode() {
    let mut r = Reader::open(Path::new("fixtures/wave.wav")).unwrap();
    let bound = r.bytes();
    for _ in 0..64 {
        r.seek(0).unwrap();
        while r.next().unwrap().is_some() {}
        assert!(r.bytes() <= bound);
    }
}

// 単独測定時のテストプロセス全体の Rust ヒープ。OS のキャッシュは含まない。
struct Meter;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
#[global_allocator]
static ALLOC: Meter = Meter;
// SAFETY: 確保と解放は同じレイアウトのまま System に渡す。計数では確保しない。
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            let size = LIVE.fetch_add(l.size(), Ordering::Relaxed) + l.size();
            PEAK.fetch_max(size, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

#[test]
#[ignore = "FFmpeg で10分の自作波を一形式ずつ作る。単独で測定する"]
fn measure_seek_and_wave() {
    const RATE: u64 = 44100;
    for ext in ["wav", "flac", "ogg", "mp3", "m4a"] {
        let path = dir().join(format!("ten.{ext}"));
        let mut cmd = std::process::Command::new("ffmpeg");
        cmd.args(["-v","error","-nostdin","-y","-f","lavfi","-i",
 "aevalsrc=if(between(n\\,11025\\,11465)+between(n\\,26389440\\,26389880)\\,0.8*sin(2*PI*1000*t)\\,0):s=44100:d=600","-ac","2"]);
        if ext == "mp3" {
            cmd.args(["-q:a", "3"]);
        }
        assert!(cmd.arg(&path).status().unwrap().success());
        let base = LIVE.load(Ordering::Relaxed);
        PEAK.store(base, Ordering::Relaxed);
        let mut r = Reader::open(&path).unwrap();
        let mut errors = vec![];
        for sec in [0, 598] {
            let start = Instant::now();
            r.seek(sec * RATE).unwrap();
            let first = r.next().unwrap().unwrap()[0];
            let elapsed = start.elapsed();
            let mut index = 0i64;
            let mut x = first;
            while x.abs() < 0.2 && index < 22050 {
                index += 1;
                x = r.next().unwrap().unwrap()[0];
            }
            // 先頭は0.25秒後、598秒では0.4秒後に別の目印を置く。
            let delta = index - if sec == 0 { 11027 } else { 17642 };
            println!(
                "{ext} {sec}s first={elapsed:?} offset={delta} frames ({:.3} ms) length={:?}",
                delta as f64 / 44.1,
                r.info.frames
            );
            errors.push(delta);
        }
        println!(
            "{ext} seek heap_peak={} bytes",
            PEAK.load(Ordering::Relaxed).saturating_sub(base)
        );
        drop(r);
        let before = LIVE.load(Ordering::Relaxed);
        PEAK.store(before, Ordering::Relaxed);
        let start = Instant::now();
        let mut r = Reader::open(&path).unwrap();
        let mut bins = 0;
        wave::scan(&mut r, 0..u64::MAX, 441, &AtomicBool::new(false), |b| {
            bins += b.len();
            true
        })
        .unwrap();
        let peak = PEAK.load(Ordering::Relaxed).saturating_sub(before);
        println!(
            "{ext} wave={:?} heap_peak={peak} bytes bins={bins} frames={}",
            start.elapsed(),
            r.pos
        );
        assert!(r.pos.abs_diff(600 * RATE) < RATE / 10);
        assert!(peak < 32 * 1024 * 1024);
        drop(r);
        fs::remove_file(path).unwrap();
        assert!(errors.iter().all(|d| d.abs() < 45), "{ext}: {errors:?}");
    }
}
