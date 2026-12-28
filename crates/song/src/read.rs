use crate::{Error, Info};
use std::{
    fs::File,
    io::{ErrorKind, Read, Seek},
    path::Path,
};
use symphonia::{
    core::{
        audio::SampleBuffer,
        codecs::{CODEC_TYPE_AAC, CODEC_TYPE_MP3, CODEC_TYPE_OPUS, CODEC_TYPE_VORBIS, Decoder},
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
        DecodeError::Unsupported(_) => Error::Unsupported {
            format: "Audio",
            duration: None,
        },
        DecodeError::IoError(e) => e.into(),
        _ => Error::Corrupt,
    }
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
    format_name: &'static str,
}
impl Reader {
    pub fn open(path: &Path) -> Result<Self, Error> {
        Self::from_file(File::open(path)?)
    }
    pub(crate) fn from_file(mut f: File) -> Result<Self, Error> {
        f.rewind()?;
        let len = f.metadata()?.len();
        let mut h = [0; 12];
        let n = f.read(&mut h)?;
        let mp4 = n >= 8 && &h[4..8] == b"ftyp";
        let edit = if mp4 {
            crate::mp4::Edit::read(&mut f, len)?
        } else {
            Default::default()
        };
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
            .map_err(|e| match e {
                // Symphonia 0.5.5 は形式不明や data の欠落にも Unsupported を返す。
                DecodeError::Unsupported(
                    "wav: unsupported wave format" | "wav: unsupported fmt_ext sub-type",
                ) => Error::Unsupported {
                    format: "WAV",
                    duration: None,
                },
                DecodeError::IoError(e) => e.into(),
                _ => Error::Corrupt,
            })?;
        let title = p
            .metadata
            .get()
            .and_then(title)
            .or_else(|| title(p.format.metadata()));
        let mut selected = None;
        let mut failure = Error::Corrupt;
        for t in p.format.tracks() {
            let c = &t.codec_params;
            let duration = edit.duration().or_else(|| {
                let rate = c.sample_rate.filter(|&r| r > 0)?;
                Info {
                    rate,
                    channels: 0,
                    frames: if c.codec == CODEC_TYPE_OPUS && h.starts_with(b"OggS") {
                        // Oggの終端時刻にはOpusHeadの先頭余白が含まれる。
                        // 1ページの曲ではSymphoniaのdelayは末尾の詰め物で上書きされる。
                        let head = c.extra_data.as_deref()?.get(10..12)?;
                        let skip = u16::from_le_bytes([head[0], head[1]]);
                        c.n_frames?.checked_sub(u64::from(skip))
                    } else {
                        c.n_frames
                    },
                    title: None,
                }
                .duration()
            });
            if c.codec == CODEC_TYPE_OPUS {
                return Err(Error::Unsupported {
                    format: "Opus",
                    duration,
                });
            }
            if c.codec == CODEC_TYPE_AAC && c.extra_data.as_deref().is_some_and(he_aac) {
                return Err(Error::Unsupported {
                    format: "HE-AAC",
                    duration,
                });
            }
            match get_codecs().make(c, &Default::default()) {
                Ok(decoder) => {
                    selected = Some((t, decoder));
                    break;
                }
                Err(DecodeError::Unsupported(_)) => {
                    failure = Error::Unsupported {
                        format: if c.codec == CODEC_TYPE_AAC {
                            "AAC"
                        } else if mp4 {
                            "M4A"
                        } else if h.starts_with(b"OggS") {
                            "Ogg"
                        } else if h.starts_with(b"RIFF") {
                            "WAV"
                        } else {
                            "Audio"
                        },
                        duration,
                    }
                }
                Err(e) => return Err(error(e)),
            }
        }
        let (t, decoder) = selected.ok_or(failure)?;
        let id = t.id;
        let c = &t.codec_params;
        let rate = c.sample_rate.filter(|r| *r > 0).ok_or(Error::Corrupt)?;
        if mp4
            && c.time_base
                .is_some_and(|tb| u64::from(tb.numer) * u64::from(rate) != u64::from(tb.denom))
        {
            return Err(Error::Unsupported {
                format: "M4A",
                duration: edit.duration(),
            });
        }
        let (skip, frames) = edit.bounds(rate, c.n_frames);
        let codec = c.codec;
        let approx = c.codec == CODEC_TYPE_MP3 && c.delay.is_none();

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
            format_name: get_codecs()
                .get_codec(codec)
                .map_or("Audio", |d| d.short_name),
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
            let b = self.decoder.decode(&p).map_err(|e| match e {
                DecodeError::Unsupported(_) => Error::Unsupported {
                    format: self.format_name,
                    duration: self.info.duration(),
                },
                other => error(other),
            })?;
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
            self.data.extend(
                buf.samples()
                    .iter()
                    .map(|&x| if x.is_finite() { x } else { 0.0 }),
            );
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

// AudioSpecificConfig の明示的な SBR / PS と、後方互換の syncExtension。
fn he_aac(data: &[u8]) -> bool {
    let Some(&first) = data.first() else {
        return false;
    };
    if matches!(first >> 3, 5 | 29) {
        return true;
    }
    // 0x2b7 (11 bit), extensionAudioObjectType=5 (5 bit), sbrPresentFlag=1。
    data.windows(3).any(|w| {
        let bits = u32::from_be_bytes([0, w[0], w[1], w[2]]);
        (0..8).any(|shift| (bits >> shift) & 0x1ffff == (0x2b7 << 6 | 5 << 1 | 1))
    })
}
