use super::*;
use std::ffi::{CString, c_char, c_void};
pub const BACKEND: Backend = Backend::AvFoundation;
pub const NAME: &str = "AVFoundation";
unsafe extern "C" {
    fn theo_open(
        path: *const c_char,
        w: *mut u32,
        h: *mut u32,
        rotation: *mut i32,
        duration: *mut f64,
        fps: *mut f64,
    ) -> *mut c_void;
    fn theo_seek(ptr: *mut c_void, t: f64) -> bool;
    fn theo_read(ptr: *mut c_void, data: *mut u8, w: u32, h: u32, time: *mut f64) -> i32;
    fn theo_close(ptr: *mut c_void);
}
pub struct Reader {
    ptr: *mut c_void,
    w: u32,
    h: u32,
    rotation: i32,
}
impl Drop for Reader {
    fn drop(&mut self) {
        unsafe { theo_close(self.ptr) }
    }
}
impl Reader {
    pub fn open(path: &Path) -> io::Result<(Self, Info)> {
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        let (mut w, mut h, mut rotation, mut duration, mut fps) = (0, 0, 0, 0., 0.);
        let ptr = unsafe {
            theo_open(
                path.as_ptr(),
                &mut w,
                &mut h,
                &mut rotation,
                &mut duration,
                &mut fps,
            )
        };
        if ptr.is_null() {
            return Err(bad());
        }
        let mut reader = Self {
            ptr,
            w,
            h,
            rotation,
        };
        size(w, h)?;
        if !fps.is_finite() || fps <= 0. || !duration.is_finite() || duration <= 0. {
            return Err(bad());
        }
        reader.seek(0.)?;
        let (width, height) = if rotation % 180 == 0 { (w, h) } else { (h, w) };
        Ok((
            reader,
            Info {
                width,
                height,
                rotation,
                duration,
                fps,
            },
        ))
    }
    pub fn seek(&mut self, t: f64) -> io::Result<()> {
        if unsafe { theo_seek(self.ptr, t) } {
            Ok(())
        } else {
            Err(bad())
        }
    }
    pub fn read(&mut self, c: &Cancel) -> io::Result<Option<Frame>> {
        c.check()?;
        let mut img = RgbaImage::new(self.w, self.h);
        let mut seconds = 0.;
        match unsafe { theo_read(self.ptr, img.as_mut_ptr(), self.w, self.h, &mut seconds) } {
            0 => return Ok(None),
            1 => (),
            _ => return Err(bad()),
        }
        let pixels = match self.rotation {
            -90 => image::imageops::rotate90(&img),
            90 => image::imageops::rotate270(&img),
            180 => image::imageops::rotate180(&img),
            _ => img,
        };
        Ok(Some(Frame {
            pixels,
            seconds: (seconds * 1e6).round() / 1e6,
            profile: Profile::Unknown,
        }))
    }
}
