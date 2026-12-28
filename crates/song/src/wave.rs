use crate::{Error, read::Reader};
use std::{
    ops::Range,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub start: u64,
    pub frames: u64,
    pub min: f32,
    pub max: f32,
    pub rms: f32,
}
type Batch = Result<Vec<Peak>, Error>;
pub struct Waveform {
    batches: Receiver<Batch>,
    cancel: Arc<AtomicBool>,
    job: Option<JoinHandle<()>>,
}
impl Waveform {
    /// 拡大時は見えている区間だけを小さい幅で再計算する。
    pub fn start(path: PathBuf, range: Range<u64>, width: u64) -> Result<Self, Error> {
        if width == 0 || range.is_empty() {
            return Err(Error::InvalidRange);
        }
        let (send, batches) = mpsc::sync_channel(4);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let job = thread::Builder::new().spawn(move || {
            let result = std::panic::catch_unwind(|| {
                Reader::open(&path).and_then(|mut r| {
                    scan(&mut r, range, width, &flag, |v| send.send(Ok(v)).is_ok())
                })
            })
            .unwrap_or(Err(Error::Corrupt));
            if let Err(e) = result {
                let _ = send.send(Err(e));
            }
        })?;
        Ok(Self {
            batches,
            cancel,
            job: Some(job),
        })
    }
    pub fn batches(&self) -> &Receiver<Result<Vec<Peak>, Error>> {
        &self.batches
    }
    pub fn cancel(&mut self) {
        self.cancel.store(true, Ordering::Release);
        self.batches = mpsc::channel().1;
    }
}
impl Drop for Waveform {
    fn drop(&mut self) {
        self.cancel();
        if let Some(j) = self.job.take() {
            let _ = j.join();
        }
    }
}
pub(crate) fn scan(
    r: &mut Reader,
    range: Range<u64>,
    width: u64,
    cancel: &AtomicBool,
    mut emit: impl FnMut(Vec<Peak>) -> bool,
) -> Result<(), Error> {
    r.seek(range.start)?;
    let mut batch = Vec::with_capacity(128);
    while r.pos < range.end {
        let start = r.pos;
        let mut min = f32::INFINITY;
        let mut max = f32::NEG_INFINITY;
        let mut sum = 0.0;
        while r.pos < range.end && r.pos - start < width {
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            let Some(frame) = r.next()? else { break };
            for &x in frame {
                min = min.min(x);
                max = max.max(x);
                sum += f64::from(x).powi(2);
            }
        }
        let frames = r.pos - start;
        if frames == 0 {
            break;
        }
        batch.push(Peak {
            start,
            frames,
            min,
            max,
            rms: (sum / frames as f64 / r.info.channels as f64).sqrt() as f32,
        });
        if batch.len() == 128 && !emit(std::mem::replace(&mut batch, Vec::with_capacity(128))) {
            return Ok(());
        }
        if frames < width {
            break;
        }
    }
    if !batch.is_empty() {
        emit(batch);
    }
    Ok(())
}
