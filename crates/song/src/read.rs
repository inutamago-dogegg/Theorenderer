use crate::{Error, Info};
use std::{
    fs::File,
    io::{ErrorKind, Read, Seek, SeekFrom},
    path::Path,
};
use symphonia::{
    core::{
        audio::SampleBuffer,
        codecs::{CODEC_TYPE_MP3, CODEC_TYPE_VORBIS, Decoder},
        errors::Error as DecodeError,
        formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
        io::MediaSourceStream,
        meta::{Metadata, StandardTagKey},
        probe::Hint,
    },
    default::{get_codecs, get_probe},
};

fn title(mut m: Metadata<'_>) -> Option<String> {
    m.skip_to_latest()?
        .tags()
        .iter()
        .find(|t| t.std_key == Some(StandardTagKey::TrackTitle))
        .map(|t| t.value.to_string())
}
fn error(e: DecodeError) -> Error {
    match e {
        DecodeError::Unsupported(_) => Error::Unsupported,
        DecodeError::IoError(e) => e.into(),
        _ => Error::Corrupt,
    }
}

// MP4 の音声トラックの編集リストだけを見る。曲本体(mdat)は読み飛ばす。
fn boxes(f: &mut File, mut pos: u64, end: u64, depth: u8) -> Result<u64, Error> {
    let mut skip = 0;
    let mut tracks = 0;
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
                    tracks += 1;
                }
                skip = skip.max(boxes(f, start, next, depth + 1)?)
            }
            b"stsd" if next - start >= 8 => {
                boxes(f, start + 8, next, depth + 1)?;
            }
            b"enca" | b"drms" => return Err(Error::Protected),
            b"elst" if next - start >= 16 => {
                let mut b = [0; 24];
                let len = (next - start).min(24) as usize;
                f.read_exact(&mut b[..len])?;
                if b[4..8] == 1u32.to_be_bytes() {
                    let offset = match b[0] {
                        0 => i32::from_be_bytes(b[12..16].try_into().unwrap()) as i64,
                        1 if len == 24 => i64::from_be_bytes(b[16..].try_into().unwrap()),
                        _ => 0,
                    };
                    skip = offset.max(0) as u64;
                }
            }
            _ => {}
        }
        pos = next;
    }
    // 別トラックの編集時刻で曲の先頭を切らない。
    Ok(if tracks > 1 { 0 } else { skip })
}

pub(crate) struct Reader {
    pub info: Info,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    id: u32,
    data: Vec<f32>,
    offset: usize,
    pub pos: u64,
    skip: u64,
    approx: bool,
}
impl Reader {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let mut f = File::open(path)?;
        let len = f.metadata()?.len();
        let mut h = [0; 12];
        let n = f.read(&mut h)?;
        let mp4 = n >= 8 && &h[4..8] == b"ftyp";
        let skip = if mp4 { boxes(&mut f, 0, len, 0)? } else { 0 };
        f.rewind()?;
        let options = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let mut p = get_probe()
            .format(
                &Hint::new(),
                MediaSourceStream::new(Box::new(f), Default::default()),
                &options,
                &Default::default(),
            )
            .map_err(|_| {
                if mp4
                    || h.starts_with(b"RIFF")
                    || h.starts_with(b"fLaC")
                    || h.starts_with(b"OggS")
                    || h.starts_with(b"ID3")
                {
                    Error::Corrupt
                } else {
                    Error::Unsupported
                }
            })?;
        let title = p
            .metadata
            .get()
            .and_then(title)
            .or_else(|| title(p.format.metadata()));
        let (t, decoder) = p
            .format
            .tracks()
            .iter()
            .find_map(|t| {
                get_codecs()
                    .make(&t.codec_params, &Default::default())
                    .ok()
                    .map(|d| (t, d))
            })
            .ok_or(Error::Unsupported)?;
        let id = t.id;
        let c = &t.codec_params;
        let rate = c.sample_rate.filter(|r| *r > 0).ok_or(Error::Corrupt)?;
        // パケット時刻をそのまま標本番号として扱える曲に限る。
        if mp4
            && c.time_base
                .is_some_and(|tb| u64::from(tb.numer) * u64::from(rate) != u64::from(tb.denom))
        {
            return Err(Error::Unsupported);
        }
        let approx = c.codec == CODEC_TYPE_MP3 && c.delay.is_none();
        let frames = c.n_frames.map(|n| n.saturating_sub(skip));
        let info = Info {
            rate,
            channels: c.channels.map_or(0, |c| c.count()),
            frames,
            title,
        };
        // Symphonia 0.5.5 は最初の音声ページを読み込んだ後に先頭の遅延を調べる。
        // 初回も巻き戻し時と同じ位置で余分な標本を除く。
        if c.codec == CODEC_TYPE_VORBIS && c.delay.unwrap_or(0) > 0 {
            p.format
                .seek(
                    SeekMode::Accurate,
                    SeekTo::TimeStamp {
                        ts: 0,
                        track_id: id,
                    },
                )
                .map_err(error)?;
        }
        let mut r = Self {
            info,
            format: p.format,
            decoder,
            id,
            data: vec![],
            offset: 0,
            pos: 0,
            skip,
            approx,
        };
        if !r.load(0)? {
            return Err(Error::Corrupt);
        }
        Ok(r)
    }
    fn load(&mut self, target: u64) -> Result<bool, Error> {
        loop {
            let p = match self.format.next_packet() {
                Ok(p) => p,
                Err(DecodeError::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => {
                    if !self.approx && self.info.frames.is_some_and(|n| target < n) {
                        return Err(Error::Corrupt);
                    }
                    return Ok(false);
                }
                Err(e) => return Err(error(e)),
            };
            if p.track_id() != self.id {
                continue;
            }
            let b = self.decoder.decode(&p).map_err(error)?;
            let channels = b.spec().channels.count();
            if channels == 0
                || (self.info.channels != 0 && channels != self.info.channels)
                || b.spec().rate != self.info.rate
            {
                return Err(Error::Corrupt);
            }
            self.info.channels = channels;
            let drop = target.saturating_add(self.skip).saturating_sub(p.ts());
            if drop >= b.frames() as u64 {
                continue;
            }
            let mut buf = SampleBuffer::<f32>::new(b.capacity() as u64, *b.spec());
            buf.copy_interleaved_ref(b);
            self.data.clear();
            self.data.extend_from_slice(buf.samples());
            self.offset = drop as usize * channels;
            return Ok(true);
        }
    }
    pub fn seek(&mut self, pos: u64) -> Result<(), Error> {
        if self.pos == pos {
            return Ok(());
        }
        let ts = pos
            .saturating_add(self.skip)
            .saturating_sub(self.info.rate as u64 / 4);
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::TimeStamp {
                    ts,
                    track_id: self.id,
                },
            )
            .map_err(error)?;
        self.decoder.reset();
        self.data.clear();
        self.offset = 0;
        self.pos = pos;
        Ok(())
    }
    pub fn next(&mut self) -> Result<Option<&[f32]>, Error> {
        if !self.approx && self.info.frames.is_some_and(|n| self.pos >= n) {
            return Ok(None);
        }
        if self.offset >= self.data.len() && !self.load(self.pos)? {
            return Ok(None);
        }
        self.pos += 1;
        self.offset += self.info.channels;
        Ok(Some(
            &self.data[self.offset - self.info.channels..self.offset],
        ))
    }
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.data.capacity() * 4
    }
}
