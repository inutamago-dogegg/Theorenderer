use super::*;
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::{
            Com::{StructuredStorage::*, *},
            Variant::VT_I8,
        },
    },
    core::{GUID, HSTRING},
};
pub const NAME: &str = "Media Foundation";
pub const BACKEND: Backend = Backend::MediaFoundation;
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}
pub struct Reader {
    reader: IMFSourceReader,
    _runtime: Runtime,
    w: u32,
    h: u32,
    rotation: u32,
    full: bool,
    matrix: u32,
    ended: bool,
    // B フレームのある MP4 では先頭の表示時刻がゼロとは限らない。
    origin: Option<i64>,
}
fn win(e: windows::core::Error) -> io::Error {
    io::Error::other(e.to_string())
}
impl Reader {
    pub fn open(path: &Path) -> io::Result<(Self, Info)> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(win)?;
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
                CoUninitialize();
                return Err(io::Error::other(format!("MFStartup {e}")));
            }
            let runtime = Runtime;
            let path = path.to_string_lossy();
            let path = path
                .strip_prefix(r"\\?\")
                .filter(|s| s.as_bytes().get(1) == Some(&b':'))
                .unwrap_or(&path);
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)
                .map_err(|e| io::Error::other(format!("動画を開けません。{e}")))?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(win)?;
            reader.SetStreamSelection(VIDEO, true).map_err(win)?;
            let source = reader.GetNativeMediaType(VIDEO, 0).map_err(win)?;
            let dims = source.GetUINT64(&MF_MT_FRAME_SIZE).map_err(win)?;
            let (w, h) = ((dims >> 32) as u32, dims as u32);
            size(w, h)?;
            if !w.is_multiple_of(2) || !h.is_multiple_of(2) {
                return Err(bad());
            }
            let rate = source.GetUINT64(&MF_MT_FRAME_RATE).map_err(win)?;
            let fps = (rate >> 32) as f64 / (rate as u32) as f64;
            let d = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .map_err(win)?;
            let duration = PropVariantToUInt64(&d).map_err(win)? as f64 / 1e7;
            let rotation = source.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
            if !matches!(rotation, 0 | 90 | 180 | 270)
                || duration <= 0.
                || !fps.is_finite()
                || fps <= 0.
            {
                return Err(bad());
            }
            let ty = MFCreateMediaType().map_err(win)?;
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(win)?;
            ty.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
                .map_err(win)?;
            reader
                .SetCurrentMediaType(VIDEO, None, &ty)
                .map_err(|e| io::Error::other(format!("映像を変換できません。{e}")))?;
            let output = reader.GetCurrentMediaType(VIDEO).map_err(win)?;
            let attr = |key: &GUID| {
                source
                    .GetUINT32(key)
                    .or_else(|_| output.GetUINT32(key))
                    .unwrap_or(0)
            };
            let full = attr(&MF_MT_VIDEO_NOMINAL_RANGE) == 1;
            let matrix = attr(&MF_MT_YUV_MATRIX);
            let (width, height) = if rotation.is_multiple_of(180) {
                (w, h)
            } else {
                (h, w)
            };
            let info = Info {
                width,
                height,
                rotation: match rotation {
                    270 => 90,
                    180 => 180,
                    _ => -(rotation as i32),
                },
                duration,
                fps,
            };
            Ok((
                Self {
                    reader,
                    _runtime: runtime,
                    w,
                    h,
                    rotation,
                    full,
                    matrix,
                    ended: false,
                    origin: None,
                },
                info,
            ))
        }
    }
    pub fn seek(&mut self, t: f64) -> io::Result<()> {
        unsafe {
            let mut pos = PROPVARIANT::default();
            let inner = &mut *pos.Anonymous.Anonymous;
            inner.vt = VT_I8;
            inner.Anonymous.hVal = (t * 1e7) as i64 + self.origin.unwrap_or(0);
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &pos)
                .map_err(win)?;
            self.ended = false;
            Ok(())
        }
    }
    pub fn read(&mut self, c: &Cancel) -> io::Result<Option<Frame>> {
        while !self.ended {
            c.check()?;
            let (mut flags, mut time, mut sample) = (0, 0, None);
            unsafe {
                self.reader
                    .ReadSample(
                        VIDEO,
                        0,
                        None,
                        Some(&mut flags),
                        Some(&mut time),
                        Some(&mut sample),
                    )
                    .map_err(win)?;
                eprintln!("flags {flags:x} time {time} sample {}", sample.is_some());
                self.ended = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
                if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                    return Err(bad());
                }
                let Some(sample) = sample else { continue };
                // H.264 の色指定は最初の復号後に初めて得られることがある。
                if self.origin.is_none() {
                    let ty = self.reader.GetCurrentMediaType(VIDEO).map_err(win)?;
                    self.matrix = ty.GetUINT32(&MF_MT_YUV_MATRIX).unwrap_or(self.matrix);
                    self.full = ty
                        .GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE)
                        .map_or(self.full, |v| v == 1);
                }
                let buf = sample.ConvertToContiguousBuffer().map_err(win)?;
                let (mut ptr, mut len) = (std::ptr::null_mut(), 0);
                buf.Lock(&mut ptr, None, Some(&mut len)).map_err(win)?;
                // Lock の有効期間内に表示用の絵へ写す。
                let result = if len == self.w * self.h * 3 / 2 {
                    Ok(self.convert(std::slice::from_raw_parts(ptr, len as usize)))
                } else {
                    Err(bad())
                };
                buf.Unlock().map_err(win)?;
                return Ok(Some(Frame {
                    seconds: ((time - *self.origin.get_or_insert(time)) as f64 / 10.).round() / 1e6,
                    pixels: result?,
                    profile: Profile::Unknown,
                }));
            }
        }
        Ok(None)
    }
    fn convert(&self, data: &[u8]) -> RgbaImage {
        let w = self.w as usize;
        let (y, uv) = data.split_at(w * self.h as usize);
        let (kr, kb) = match self.matrix {
            1 => (0.2126, 0.0722),
            4 | 5 => (0.2627, 0.0593),
            _ => (0.299, 0.114),
        };
        let (offset, ys, cs) = if self.full {
            (0., 1., 1.)
        } else {
            (16., 255. / 219., 255. / 224.)
        };
        let img = RgbaImage::from_fn(self.w, self.h, |x, row| {
            let i = row as usize * w + x as usize;
            let j = row as usize / 2 * w + (x as usize & !1);
            let l = (y[i] as f32 - offset) * ys;
            let b = (uv[j] as f32 - 128.) * cs * 2. * (1. - kb);
            let r = (uv[j + 1] as f32 - 128.) * cs * 2. * (1. - kr);
            let g = -(kr * r + kb * b) / (1. - kr - kb);
            image::Rgba([
                (l + r).round() as u8,
                (l + g).round() as u8,
                (l + b).round() as u8,
                255,
            ])
        });
        match self.rotation {
            90 => image::imageops::rotate90(&img),
            180 => image::imageops::rotate180(&img),
            270 => image::imageops::rotate270(&img),
            _ => img,
        }
    }
}
