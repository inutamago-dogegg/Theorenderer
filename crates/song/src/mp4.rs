use crate::Error;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    time::Duration,
};

#[derive(Default)]
pub(super) struct Edit {
    tracks: usize,
    movie_scale: u32,
    movie_ticks: u64,
    media_scale: u32,
    ticks: u64,
    skip: u64,
    protected: bool,
}
impl Edit {
    pub fn read(f: &mut File, len: u64) -> Result<Self, Error> {
        let mut edit = Self::default();
        edit.boxes(f, 0, len, 0)?;
        if edit.protected {
            return Err(Error::Protected {
                format: "M4A",
                duration: edit.duration(),
            });
        }
        Ok(edit)
    }
    pub fn duration(&self) -> Option<Duration> {
        let ticks = if self.tracks == 1 && self.ticks > 0 {
            self.ticks
        } else {
            self.movie_ticks
        };
        let scale = u64::from(self.movie_scale);
        if scale == 0 || matches!(ticks, 0 | u64::MAX) {
            return None;
        }
        Some(Duration::new(
            ticks / scale,
            ((ticks % scale) * 1_000_000_000 / scale) as u32,
        ))
    }
    pub fn bounds(&self, rate: u32, frames: Option<u64>) -> (u64, Option<u64>) {
        if self.tracks != 1 || self.media_scale != rate {
            return (0, frames);
        }
        let available = frames.map(|n| n.saturating_sub(self.skip));
        let scale = u128::from(self.movie_scale);
        let length = if scale > 0 && self.ticks > 0 {
            u64::try_from((u128::from(self.ticks) * u128::from(rate) + scale / 2) / scale).ok()
        } else {
            None
        };
        (
            self.skip,
            match (available, length) {
                (Some(a), Some(b)) => Some(a.min(b)),
                _ => available.or(length),
            },
        )
    }
    // MP4 の音声トラックの編集リストだけを見る。曲本体(mdat)は読み飛ばす。
    fn boxes(&mut self, f: &mut File, mut pos: u64, end: u64, depth: u8) -> Result<(), Error> {
        while end.saturating_sub(pos) >= 8 && depth < 8 {
            f.seek(SeekFrom::Start(pos))?;
            let mut h = [0; 8];
            f.read_exact(&mut h)?;
            let mut start = pos + 8;
            let size = match u32::from_be_bytes(h[..4].try_into().unwrap()) {
                0 => end - pos,
                1 => {
                    let mut b = [0; 8];
                    f.read_exact(&mut b)?;
                    start += 8;
                    u64::from_be_bytes(b)
                }
                n => n as u64,
            };
            let next = pos
                .checked_add(size)
                .filter(|n| *n >= start && *n <= end)
                .ok_or(Error::Corrupt)?;
            match &h[4..] {
                b"moov" | b"trak" | b"edts" | b"mdia" | b"minf" | b"stbl" => {
                    if &h[4..] == b"trak" {
                        self.tracks += 1;
                    }
                    self.boxes(f, start, next, depth + 1)?
                }
                b"stsd" if next - start >= 8 => {
                    self.boxes(f, start + 8, next, depth + 1)?;
                }
                b"enca" | b"drms" => self.protected = true,
                b"mvhd" | b"mdhd" if next - start >= 20 => {
                    let mut b = [0; 32];
                    let len = (next - start).min(32) as usize;
                    f.read_exact(&mut b[..len])?;
                    let i = match b[0] {
                        0 => 12,
                        1 if len == 32 => 20,
                        _ => return Err(Error::Corrupt),
                    };
                    let scale = u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
                    let ticks = if i == 12 {
                        u32::from_be_bytes(b[16..20].try_into().unwrap()) as u64
                    } else {
                        u64::from_be_bytes(b[24..].try_into().unwrap())
                    };
                    if &h[4..] == b"mvhd" {
                        self.movie_scale = scale;
                        self.movie_ticks = ticks;
                    } else {
                        self.media_scale = scale;
                    }
                }
                b"elst" if next - start >= 20 => {
                    let mut b = [0; 28];
                    let len = (next - start).min(28) as usize;
                    f.read_exact(&mut b[..len])?;
                    if b[4..8] == 1u32.to_be_bytes() {
                        let (ticks, offset, i) = match b[0] {
                            0 => (
                                u32::from_be_bytes(b[8..12].try_into().unwrap()) as u64,
                                i32::from_be_bytes(b[12..16].try_into().unwrap()) as i64,
                                16,
                            ),
                            1 if len == 28 => (
                                u64::from_be_bytes(b[8..16].try_into().unwrap()),
                                i64::from_be_bytes(b[16..24].try_into().unwrap()),
                                24,
                            ),
                            _ => return Err(Error::Corrupt),
                        };
                        if offset >= 0 && b[i..i + 4] == 65536u32.to_be_bytes() {
                            self.skip = offset as u64;
                            self.ticks = ticks;
                        }
                    }
                }
                _ => {}
            }
            pos = next;
        }
        Ok(())
    }
}
