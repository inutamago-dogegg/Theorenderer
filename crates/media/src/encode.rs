use std::{io, path::Path};
type Frames<'a> = &'a mut dyn FnMut(u32) -> io::Result<Vec<u8>>;

/// 新規の作業フォルダ内で呼ぶ。左上から RGBA、背景合成済み。
pub fn movie(
    path: &Path,
    size: (u32, u32),
    fps: u32,
    count: u32,
    mut read: impl FnMut(u32) -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let (w, h) = size;
    if w == 0
        || h == 0
        || !w.is_multiple_of(2)
        || !h.is_multiple_of(2)
        || w.max(h) > 8192
        || !(1..=120).contains(&fps)
        || count == 0
        || path.try_exists()?
    {
        return Err(io::Error::other(
            "動画には縦横とも偶数の大きさと新しいファイル名が必要です。",
        ));
    }
    encode(path, w, h, fps, count, &mut |i| {
        let pixels = read(i)?;
        if pixels.len() != (w * h * 4) as usize {
            return Err(io::Error::other("動画のコマの大きさが異なります。"));
        }
        Ok(pixels)
    })
}

#[cfg(windows)]
fn encode(path: &Path, w: u32, h: u32, fps: u32, count: u32, read: Frames<'_>) -> io::Result<()> {
    use windows::{
        Win32::{Media::MediaFoundation::*, System::Com::*},
        core::HSTRING,
    };
    struct Runtime;
    impl Drop for Runtime {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }
    let win = |e: windows::core::Error| io::Error::other(e.to_string());
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(win)?;
        if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
            CoUninitialize();
            return Err(win(e));
        }
        let _runtime = Runtime;
        let path = path.to_string_lossy();
        let path = path
            .strip_prefix(r"\\?\")
            .filter(|s| s.as_bytes().get(1) == Some(&b':'))
            .unwrap_or(&path);
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None).map_err(win)?;
        let media = |format| -> windows::core::Result<IMFMediaType> {
            let ty = MFCreateMediaType()?;
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            ty.SetGUID(&MF_MT_SUBTYPE, &format)?;
            ty.SetUINT64(&MF_MT_FRAME_SIZE, ((w as u64) << 32) | h as u64)?;
            ty.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1)?;
            ty.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
            ty.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            ty.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            ty.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            ty.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            ty.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            Ok(ty)
        };
        let output = media(MFVideoFormat_H264).map_err(win)?;
        output
            .SetUINT32(
                &MF_MT_AVG_BITRATE,
                ((w * h).saturating_mul(fps)).clamp(4_000_000, 50_000_000),
            )
            .map_err(win)?;
        let stream = writer.AddStream(&output).map_err(win)?;
        let input = media(MFVideoFormat_NV12).map_err(win)?;
        input.SetUINT32(&MF_MT_DEFAULT_STRIDE, w).map_err(win)?;
        writer
            .SetInputMediaType(stream, &input, None)
            .map_err(win)?;
        writer.BeginWriting().map_err(win)?;
        let stamp = |i: u32| i64::from(i) * 10_000_000 / i64::from(fps);
        for i in 0..count {
            let yuv = nv12(&read(i)?, w as usize);
            let len = yuv.len() as u32;
            let buffer = MFCreateMemoryBuffer(len).map_err(win)?;
            let mut dst = std::ptr::null_mut();
            buffer.Lock(&mut dst, None, None).map_err(win)?;
            std::ptr::copy_nonoverlapping(yuv.as_ptr(), dst, yuv.len());
            buffer.Unlock().map_err(win)?;
            buffer.SetCurrentLength(len).map_err(win)?;
            let sample = MFCreateSample().map_err(win)?;
            sample.AddBuffer(&buffer).map_err(win)?;
            sample.SetSampleTime(stamp(i)).map_err(win)?;
            sample
                .SetSampleDuration(stamp(i + 1) - stamp(i))
                .map_err(win)?;
            writer.WriteSample(stream, &sample).map_err(win)?;
        }
        writer.Finalize().map_err(win)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn encode(path: &Path, w: u32, h: u32, fps: u32, count: u32, read: Frames<'_>) -> io::Result<()> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new("gst-launch-1.0")
        .args([
            "-q",
            "fdsrc",
            "!",
            "rawvideoparse",
            "format=rgba",
            &format!("width={w}"),
            &format!("height={h}"),
            &format!("framerate={fps}/1"),
            "!",
            "videoconvert",
            "!",
            "video/x-raw,format=I420",
            "!",
            "x264enc",
            "!",
            "mp4mux",
            "!",
            "fdsink",
            "fd=1",
        ])
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create_new(path)?)
        .spawn()
        .map_err(|e| io::Error::other(format!("GStreamer を起動できません。{e}")))?;
    let mut pipe = child.stdin.take().unwrap();
    let result = (0..count).try_for_each(|i| pipe.write_all(&read(i)?));
    drop(pipe);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err(io::Error::other(
            "GStreamer で H.264 に変換できません。連番を使ってください。",
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn encode(path: &Path, w: u32, h: u32, fps: u32, count: u32, read: Frames<'_>) -> io::Result<()> {
    use std::ffi::{CString, c_char, c_void};
    unsafe extern "C" {
        fn theo_output(path: *const c_char, w: u32, h: u32) -> *mut c_void;
        fn theo_append(ptr: *mut c_void, data: *const u8, index: i64, fps: u32) -> i32;
        fn theo_finish(ptr: *mut c_void, count: i64, fps: u32) -> i32;
    }
    let name = CString::new(path.as_os_str().as_encoded_bytes())?;
    let failed = || io::Error::other("AVFoundation で動画を保存できません。");
    unsafe {
        let ptr = theo_output(name.as_ptr(), w, h);
        if ptr.is_null() {
            return Err(failed());
        }
        let result = (0..count).try_for_each(|i| {
            let mut data = read(i)?;
            for p in data.chunks_exact_mut(4) {
                p.swap(0, 2)
            }
            if theo_append(ptr, data.as_ptr(), i.into(), fps) == 0 {
                return Err(failed());
            }
            Ok(())
        });
        let ok = theo_finish(ptr, if result.is_ok() { count.into() } else { 0 }, fps);
        result?;
        if ok == 0 {
            return Err(failed());
        }
        Ok(())
    }
}

// BT.709、映像レンジ。色差は2×2画素を平均してから丸める。
#[cfg(any(windows, test))]
fn nv12(rgba: &[u8], width: usize) -> Vec<u8> {
    let n = rgba.len() / 4;
    let mut out = vec![0; n + n / 2];
    for y in (0..n / width).step_by(2) {
        for x in (0..width).step_by(2) {
            let a = y * width + x;
            let mut cb = 0;
            let mut cr = 0;
            for i in [a, a + 1, a + width, a + width + 1] {
                let r = rgba[4 * i] as i32;
                let g = rgba[4 * i + 1] as i32;
                let b = rgba[4 * i + 2] as i32;
                out[i] = (16 + ((11966 * r + 40254 * g + 4064 * b + 32768) >> 16)) as u8;
                cb += -6596 * r - 22189 * g + 28785 * b;
                cr += 28785 * r - 26145 * g - 2640 * b;
            }
            let uv = n + y / 2 * width + x;
            out[uv] = (128 + ((cb + 131072) >> 18)) as u8;
            out[uv + 1] = (128 + ((cr + 131072) >> 18)) as u8;
        }
    }
    out
}

#[test]
fn video_levels() {
    assert_eq!(nv12(&[255; 16], 2), [235, 235, 235, 235, 128, 128]);
    assert_eq!(nv12(&[0; 16], 2), [16, 16, 16, 16, 128, 128]);
    assert_eq!(
        nv12(&[255, 0, 0, 255].repeat(4), 2),
        [63, 63, 63, 63, 102, 240]
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn movie_roundtrip() -> io::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "encode-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("上下と色.mp4");
    movie(&path, (320, 240), 30, 30, |i| {
        let top = if i < 15 {
            [220, 40, 30, 255]
        } else {
            [20, 210, 60, 255]
        };
        let mut frame = top.repeat(320 * 120);
        frame.extend([30, 60, 210, 255].repeat(320 * 120));
        Ok(frame)
    })?;
    let mut video = crate::Video::open(&path, crate::Cancel::default())?;
    assert!((video.info.duration - 1.).abs() < 0.034);
    for (t, color) in [(0.2, [220, 40, 30]), (0.8, [20, 210, 60])] {
        let frame = video.at(t)?;
        assert!((frame.seconds - t).abs() < 0.034);
        for (y, expected) in [(60, color), (180, [30, 60, 210])] {
            let pixel = frame.pixels.get_pixel(160, y);
            for i in 0..3 {
                assert!(pixel[i].abs_diff(expected[i]) < 14, "{pixel:?}");
            }
        }
    }
    Ok(())
}
