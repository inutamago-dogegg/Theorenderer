use super::*;
use std::io::Read;
#[derive(Clone, Copy)]
pub(super) struct Bytes<'a>(pub &'a [u8]);
impl<'a> Bytes<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or(BAD)?;
        self.0 = b;
        Ok(a)
    }
    pub fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn word(&mut self) -> Result<usize> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as usize)
    }
    pub fn key(&mut self) -> Result<[u8; 4]> {
        Ok(self.take(4)?.try_into().unwrap())
    }
    pub fn num(&mut self) -> Result<usize> {
        Ok(u32::from_be_bytes(self.key()?) as usize)
    }
    pub fn size(&mut self, big: bool) -> Result<usize> {
        if big && self.num()? != 0 {
            return Err(LIMIT);
        }
        self.num()
    }
    pub fn block(&mut self, big: bool) -> Result<Self> {
        let n = self.size(big)?;
        Ok(Self(self.take(n)?))
    }
    pub fn rect(&mut self) -> Result<Rect> {
        let [t, l, b, r] = [
            self.num()? as i32,
            self.num()? as i32,
            self.num()? as i32,
            self.num()? as i32,
        ];
        let (w, h) = (
            r.checked_sub(l).ok_or(BAD)? as usize,
            b.checked_sub(t).ok_or(BAD)? as usize,
        );
        if w > 65536 || h > 65536 || w as u64 * h as u64 > 32_000_000 {
            return Err(LIMIT);
        }
        Ok(Rect { x: l, y: t, w, h })
    }
    pub fn planes(
        &mut self,
        rect: Rect,
        count: usize,
        f: &Format,
        budget: &mut usize,
    ) -> Result<Vec<Vec<u8>>> {
        let mode = self.word()?;
        let rows = rect.h * count;
        let stride = rect.w * (f.depth / 8);
        let len = rows.checked_mul(stride).ok_or(LIMIT)?;
        *budget = budget.checked_sub(len).ok_or(LIMIT)?;
        if len == 0 {
            return Ok(vec![Vec::new(); count]);
        }
        let mut data = vec![0; len];
        match mode {
            0 => data.copy_from_slice(self.take(len)?),
            1 => {
                let mut sizes = Bytes(self.take(rows * if f.big { 4 } else { 2 })?);
                for row in data.chunks_exact_mut(stride) {
                    f.check()?;
                    let n = if f.big { sizes.num()? } else { sizes.word()? };
                    let mut src = Bytes(self.take(n)?);
                    let mut dst = row;
                    while !src.0.is_empty() {
                        let code = src.byte()? as usize;
                        if code == 128 {
                            continue;
                        }
                        let n = if code < 128 { code + 1 } else { 257 - code };
                        let (out, rest) = dst.split_at_mut_checked(n).ok_or(BAD)?;
                        if code < 128 {
                            out.copy_from_slice(src.take(n)?)
                        } else {
                            out.fill(src.byte()?)
                        }
                        dst = rest;
                    }
                    if !dst.is_empty() {
                        return Err(BAD);
                    }
                }
            }
            2 | 3 => {
                let mut z = flate2::bufread::ZlibDecoder::new(self.0);
                for chunk in data.chunks_mut(65536) {
                    f.check()?;
                    z.read_exact(chunk).map_err(|_| BAD)?;
                }
                if z.read(&mut [0]).map_err(|_| BAD)? != 0 {
                    return Err(BAD);
                }
                let used = z.total_in() as usize;
                let stream = self.take(used)?;
                let (mut a, mut b) = (1u32, 0u32);
                for chunk in data.chunks(4096) {
                    f.check()?;
                    for &v in chunk {
                        a += v as u32;
                        b += a;
                    }
                    a %= 65521;
                    b %= 65521;
                }
                if used < 6 || !stream.ends_with(&((b << 16) | a).to_be_bytes()) {
                    return Err(BAD);
                }
                if mode == 3 {
                    for row in data.chunks_exact_mut(stride) {
                        f.check()?;
                        match f.depth {
                            8 => {
                                for i in 1..stride {
                                    row[i] = row[i].wrapping_add(row[i - 1]);
                                }
                            }
                            16 => {
                                let mut last = 0u16;
                                for p in row.as_chunks_mut::<2>().0 {
                                    last = last.wrapping_add(u16::from_be_bytes([p[0], p[1]]));
                                    p.copy_from_slice(&last.to_be_bytes());
                                }
                            }
                            _ => {
                                for i in 1..stride {
                                    row[i] = row[i].wrapping_add(row[i - 1]);
                                }
                                let tmp = row.to_vec();
                                for (i, v) in row.iter_mut().enumerate() {
                                    *v = tmp[(i % 4) * rect.w + i / 4];
                                }
                            }
                        }
                    }
                }
            }
            _ => return Err(BAD),
        }
        let mut out = Vec::new();
        for plane in data.chunks_exact(len / count) {
            let mut values = Vec::with_capacity(rect.w * rect.h);
            for row in plane.chunks_exact(stride) {
                f.check()?;
                match f.depth {
                    8 => values.extend_from_slice(row),
                    16 => values.extend(
                        row.as_chunks::<2>()
                            .0
                            .iter()
                            .map(|p| ((u16::from_be_bytes([p[0], p[1]]) as u32 + 128) / 257) as u8),
                    ),
                    _ => values.extend(
                        row.as_chunks::<4>()
                            .0
                            .iter()
                            .map(|p| (f32::from_be_bytes(*p).clamp(0., 1.) * 255.).round() as u8),
                    ),
                }
            }
            out.push(values)
        }
        Ok(out)
    }
}
