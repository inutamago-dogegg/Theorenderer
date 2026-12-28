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
    assert_eq!(Reader::open(&p).err(), Some(Error::Corrupt));
    fs::write(&p, b"\0\0\0\x08ftyp\0\0\0\x08enca").unwrap();
    assert_eq!(
        Reader::open(&p).err(),
        Some(Error::Protected {
            format: "M4A",
            duration: None
        })
    );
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
            // FFmpeg のモノ→左右で振幅は 0.8/√2。閾値 0.2 を初めて超えるのは3標本後。
            let delta = index - if sec == 0 { 11028 } else { 17643 };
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

#[test]
fn alac_keeps_the_original_start_and_seek_position() {
    let mut src = Reader::open(Path::new("fixtures/wave.wav")).unwrap();
    let mut r = Reader::open(Path::new("fixtures/lossless.m4a")).unwrap();
    assert_eq!(r.info.frames, Some(22050));
    for pos in [0, 18367, 123, 22049] {
        src.seek(pos).unwrap();
        r.seek(pos).unwrap();
        for _ in 0..256.min(22050 - pos) {
            assert_eq!(r.next().unwrap().unwrap(), src.next().unwrap().unwrap());
        }
    }
    assert!(r.next().unwrap().is_none());
}

#[test]
fn aac_wave_ends_at_the_edit_boundary() {
    let mut r = Reader::open(Path::new("fixtures/wave.m4a")).unwrap();
    assert_eq!(r.info.frames, Some(22050));
    let mut peaks = vec![];
    wave::scan(&mut r, 22000..u64::MAX, 441, &AtomicBool::new(false), |b| {
        peaks.extend(b);
        true
    })
    .unwrap();
    assert_eq!(peaks.len(), 1);
    assert_eq!(peaks[0].frames, 50);
}

#[test]
fn unsupported_wave_is_distinct_from_a_broken_file() {
    let mut data = fs::read("fixtures/wave.wav").unwrap();
    let fmt = data.windows(4).position(|w| w == b"fmt ").unwrap();
    data[fmt + 8..fmt + 10].copy_from_slice(&0x0055u16.to_le_bytes());
    let path = dir().join("unsupported.wav");
    fs::write(&path, data).unwrap();
    assert_eq!(
        inspect(&path),
        Err(Error::Unsupported {
            format: "WAV",
            duration: None,
        })
    );
}

#[test]
fn protected_track_keeps_the_listening_range() {
    let mut data = fs::read("fixtures/wave.m4a").unwrap();
    let stsd = data.windows(4).position(|w| w == b"stsd").unwrap();
    let entry = &mut data[stsd + 16..stsd + 20];
    assert_eq!(entry, b"mp4a");
    entry.copy_from_slice(b"enca");
    let path = dir().join("protected.m4a");
    fs::write(&path, data).unwrap();
    assert_eq!(
        inspect(&path),
        Err(Error::Protected {
            format: "M4A",
            duration: Some(Duration::from_millis(500)),
        })
    );
}

#[test]
fn opus_retains_the_listening_range() {
    assert_eq!(
        inspect(Path::new("fixtures/wave.opus")),
        Err(Error::Unsupported {
            format: "Opus",
            duration: Some(Duration::from_millis(500))
        })
    );
}

#[test]
fn high_resolution_wave_preserves_peaks_and_silences_invalid_samples() {
    for ext in [false, true] {
        for (tag, bits) in [(1u16, 24u16), (3, 32)] {
            let mut fmt = Vec::new();
            fmt.extend(if ext { 0xfffeu16 } else { tag }.to_le_bytes());
            fmt.extend(1u16.to_le_bytes());
            fmt.extend(44100u32.to_le_bytes());
            fmt.extend((44100 * u32::from(bits / 8)).to_le_bytes());
            fmt.extend((bits / 8).to_le_bytes());
            fmt.extend(bits.to_le_bytes());
            if ext {
                fmt.extend(22u16.to_le_bytes());
                fmt.extend(bits.to_le_bytes());
                fmt.extend(4u32.to_le_bytes());
                fmt.extend(u32::from(tag).to_le_bytes());
                fmt.extend([0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
            }
            let (data, expected): (Vec<u8>, Vec<f32>) = if bits == 24 {
                (
                    vec![0, 0, 128, 1, 0, 0, 0, 0, 64, 0, 0, 0],
                    vec![-1., 1. / 8388608., 0.5, 0.],
                )
            } else {
                (
                    [
                        1.75f32,
                        -2.,
                        f32::NAN,
                        f32::INFINITY,
                        f32::NEG_INFINITY,
                        0.25,
                    ]
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect(),
                    vec![1.75, -2., 0., 0., 0., 0.25],
                )
            };
            let mut bytes = b"RIFF".to_vec();
            bytes.extend((20 + fmt.len() as u32 + data.len() as u32).to_le_bytes());
            bytes.extend(b"WAVEfmt ");
            bytes.extend((fmt.len() as u32).to_le_bytes());
            bytes.extend(fmt);
            bytes.extend(b"data");
            bytes.extend((data.len() as u32).to_le_bytes());
            bytes.extend(data);
            let path = dir().join(format!("resolution-{bits}-{ext}.wav"));
            fs::write(&path, bytes).unwrap();
            let mut r = Reader::open(&path).unwrap();
            for x in expected {
                assert_eq!(r.next().unwrap().unwrap(), &[x]);
            }
            assert!(r.next().unwrap().is_none());
            if bits == 32 {
                let task = Waveform::start(path, 0..6, 6).unwrap();
                let peak = task.batches().recv().unwrap().unwrap()[0];
                assert_eq!((peak.min, peak.max), (-2., 1.75));
                assert!(peak.rms.is_finite());
            }
        }
    }
}

#[test]
fn signalled_he_aac_is_not_played_as_lc() {
    // 自作AAC-LCの設定だけを差し替える。音声本体を復号する前に判別する。
    let mut data = fs::read("fixtures/wave.m4a").unwrap();
    let i = data
        .windows(5)
        .position(|w| w == [0x12, 0x10, 0x56, 0xe5, 0])
        .unwrap();
    let path = dir().join("sbr.m4a");
    for config in [[0x2b, 0x92, 0x08, 0, 0], [0x13, 0x90, 0x56, 0xe5, 0xa0]] {
        data[i..i + 5].copy_from_slice(&config);
        fs::write(&path, &data).unwrap();
        assert_eq!(
            inspect(&path),
            Err(Error::Unsupported {
                format: "HE-AAC",
                duration: Some(Duration::from_millis(500))
            })
        );
    }
}
