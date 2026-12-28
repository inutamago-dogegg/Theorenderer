use crate::{Error, Info, read::Reader};
use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    collections::VecDeque,
    ops::Range,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[derive(Debug, Clone)]
pub enum Command {
    Play,
    Stop,
    Seek(u64),
    Repeat(Option<Range<u64>>),
    Volume(f32),
}
#[derive(Debug, Clone, Default)]
pub struct Status {
    pub info: Option<Info>,
    pub position: u64,
    pub playing: bool,
    pub error: Option<Error>,
}
enum Event {
    #[cfg(test)]
    Sync(Sender<()>),
    Control(Command),
    Lost(u64),
    Close,
}
pub struct Player {
    tx: Sender<Event>,
    shared: Shared,
    job: Option<JoinHandle<()>>,
}
impl Player {
    /// ファイルと機器は別スレッドで開く。再生には Play を送る。
    pub fn open(path: PathBuf) -> Result<Self, Error> {
        Self::with_output(path, connect)
    }

    /// 試験と入力再生用。機器を開かず、出力位置は指示した所に保つ。
    pub fn silent(path: PathBuf) -> Result<Self, Error> {
        Self::with_output(path, |_, _, _, _| Ok(()))
    }

    fn with_output<D>(
        path: PathBuf,
        output: impl FnMut(Shared, Sender<Event>, u64, u32) -> Result<D, Error> + Send + 'static,
    ) -> Result<Self, Error> {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(State::default()));
        let state = shared.clone();
        let events = tx.clone();
        let job = thread::Builder::new().spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(path, &state, events, rx, output)
            }));
            if let Err(e) = result.unwrap_or(Err(Error::Corrupt)) {
                let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                s.fail(e);
            }
        })?;
        Ok(Self {
            tx,
            shared,
            job: Some(job),
        })
    }
    pub fn send(&self, c: Command) -> Result<(), Error> {
        self.tx.send(Event::Control(c)).map_err(|_| Error::Read)
    }
    /// 描画中はロックが使用中なら直前の表示を保てる。
    pub fn try_status(&self) -> Option<Status> {
        self.shared.try_lock().ok().map(|s| s.status.clone())
    }
    /// 再生側が受け取った繰り返し範囲。終端は含まない。
    pub fn repeat_range(&self) -> Option<Range<u64>> {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .repeat
            .clone()
    }
    pub fn status(&self) -> Status {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .clone()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.tx.send(Event::Close);
        if let Some(j) = self.job.take() {
            let _ = j.join();
        }
    }
}

type Shared = Arc<Mutex<State>>;
type Stereo = [f32; 2];
const LIMIT: usize = 8192;
#[derive(Clone, Copy)]
struct Frame {
    audio: Stereo,
    after: u64,
}
struct State {
    status: Status,
    queue: VecDeque<Frame>,
    epoch: u64,
    repeat: Option<Range<u64>>,
    volume: f32,
    eof: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            status: Status::default(),
            queue: VecDeque::with_capacity(LIMIT),
            epoch: 0,
            repeat: None,
            volume: 1.,
            eof: false,
        }
    }
}
impl State {
    fn reset(&mut self, pos: u64) {
        self.status.position = pos;
        self.epoch = self.epoch.wrapping_add(1);
        self.queue.clear();
        self.eof = false;
    }
    fn fail(&mut self, e: Error) {
        self.status.error = Some(e);
        self.status.playing = false;
        self.reset(self.status.position);
    }
    fn control(&mut self, c: Command) {
        let end = self
            .status
            .info
            .as_ref()
            .and_then(|i| i.frames)
            .unwrap_or(u64::MAX);
        let pos = self.status.position;
        match c {
            Command::Play => {
                self.status.error = None;
                self.status.playing = true;
            }
            Command::Stop => {
                self.status.playing = false;
                self.reset(pos);
            }
            Command::Volume(v) if v.is_finite() => self.volume = v.clamp(0., 1.),
            Command::Volume(_) => {}
            Command::Seek(n) => self.reset(self.inside(n.min(end))),
            Command::Repeat(r) => {
                if r.as_ref().is_some_and(|r| r.is_empty() || r.end > end) {
                    self.status.error = Some(Error::InvalidRange);
                    return;
                }
                self.repeat = r;
                if self.status.error == Some(Error::InvalidRange) {
                    self.status.error = None;
                }
                self.reset(self.inside(pos));
            }
        }
    }
    fn inside(&self, n: u64) -> u64 {
        match &self.repeat {
            Some(r) if !r.contains(&n) => r.start,
            _ => n,
        }
    }
}

// 短い区間は一度だけ復号し、折り返すたびにディスクを読まない。
struct Source {
    reader: Reader,
    cache: Vec<Frame>,
    index: usize,
    repeat: Option<Range<u64>>,
}
impl Source {
    fn new(reader: Reader) -> Self {
        Self {
            reader,
            cache: vec![],
            index: 0,
            repeat: None,
        }
    }
    fn jump(&mut self, pos: u64, repeat: Option<Range<u64>>) -> Result<(), Error> {
        self.cache.clear();
        self.index = 0;
        self.repeat = repeat;
        self.reader.seek(pos)
    }
    fn next(&mut self) -> Result<Option<Frame>, Error> {
        if let Some(r) = &self.repeat
            && self.reader.pos >= r.end
        {
            if self.cache.len() as u64 == r.end - r.start {
                let f = self.cache[self.index];
                self.index = (self.index + 1) % self.cache.len();
                return Ok(Some(f));
            }
            self.reader.seek(r.start)?;
            self.cache.clear();
        }
        let Some(x) = self.reader.next()? else {
            return Ok(None);
        };
        let audio = [x[0], *x.get(1).unwrap_or(&x[0])];
        let mut f = Frame {
            audio,
            after: self.reader.pos,
        };
        if let Some(r) = &self.repeat {
            if f.after == r.end {
                f.after = r.start
            }
            if r.end - r.start <= LIMIT as u64 {
                self.cache.push(f)
            }
        }
        Ok(Some(f))
    }
}

fn run<D>(
    path: PathBuf,
    state: &Shared,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    mut open: impl FnMut(Shared, Sender<Event>, u64, u32) -> Result<D, Error>,
) -> Result<(), Error> {
    let reader = Reader::open(&path)?;
    let rate = reader.info.rate;
    state.lock().unwrap().status.info = Some(reader.info.clone());
    let mut source = Source::new(reader);
    let mut device = None;
    let mut serial = 0;
    let mut epoch = 0;
    let mut pending = None;
    loop {
        for event in pending.take().into_iter().chain(rx.try_iter()) {
            match event {
                Event::Close => return Ok(()),
                #[cfg(test)]
                Event::Sync(reply) => {
                    let _ = reply.send(());
                }
                Event::Lost(n) if n == serial && device.is_some() => {
                    device = None;
                    state.lock().unwrap().fail(Error::Disconnected);
                }
                Event::Lost(_) => {}
                Event::Control(c) => state.lock().unwrap().control(c),
            }
        }
        let (play, generation, pos, repeat, space) = {
            let s = state.lock().unwrap();
            (
                s.status.playing,
                s.epoch,
                s.status.position,
                s.repeat.clone(),
                if s.eof { 0 } else { LIMIT - s.queue.len() },
            )
        };
        if play && device.is_none() {
            serial += 1;
            match open(state.clone(), tx.clone(), serial, rate) {
                Ok(stream) => device = Some(stream),
                Err(e) => {
                    state.lock().unwrap().fail(e);
                    continue;
                }
            }
        }
        if play && space >= 512 {
            if epoch != generation {
                source.jump(pos, repeat)?;
                epoch = generation;
            }
            let mut frames = Vec::with_capacity(512);
            let mut eof = false;
            for _ in 0..512 {
                match source.next()? {
                    Some(f) => frames.push(f),
                    None => {
                        eof = true;
                        break;
                    }
                }
            }
            let mut s = state.lock().unwrap();
            s.queue.extend(frames);
            s.eof = eof;
            continue;
        }
        pending = if play {
            rx.recv_timeout(Duration::from_millis(3)).ok()
        } else {
            rx.recv().ok()
        };
    }
}

// 先読み位置を公開せず、機器の遅れを過ぎた標本だけを現在位置に反映する。
struct Output {
    rate: u32,
    step: f64,
    phase: f64,
    epoch: u64,
    history: VecDeque<Option<u64>>,
    pending_positions: usize,
    last: Stereo,
    tail: Stereo,
    fade: u32,
    active: bool,
}
impl Output {
    fn new(rate: u32, source: u32) -> Self {
        Self {
            rate,
            step: source as f64 / rate as f64,
            phase: 0.,
            epoch: u64::MAX,
            history: VecDeque::with_capacity(rate as usize + 1),
            pending_positions: 0,
            last: [0.; 2],
            tail: [0.; 2],
            fade: 0,
            active: false,
        }
    }
    fn reset(&mut self, epoch: u64) {
        self.epoch = epoch;
        self.phase = 0.;
        self.history.clear();
        self.pending_positions = 0;
        self.tail = self.last;
        self.fade = self.ramp();
    }
    fn ramp(&self) -> u32 {
        (self.rate / 250).max(1)
    }
    fn tick(&mut self, s: &mut State, delay: usize) -> Stereo {
        if self.epoch != s.epoch {
            self.reset(s.epoch);
            if s.repeat.is_some() && s.status.playing {
                self.tail = [0.; 2];
            }
        }
        let ready = s.status.playing && !s.queue.is_empty();
        if ready != self.active {
            self.active = ready;
            self.fade = self.ramp();
            self.tail = if s.status.playing && s.repeat.is_some() {
                [0.; 2]
            } else {
                self.last
            };
        }
        let mut audio = [0.; 2];
        let mut pos = None;
        if s.status.playing
            && let Some(a) = s.queue.front().copied()
        {
            let b = s.queue.get(1).unwrap_or(&a);
            for (i, y) in audio.iter_mut().enumerate() {
                *y = (a.audio[i] + (b.audio[i] - a.audio[i]) * self.phase as f32) * s.volume;
            }
            self.phase += self.step;
            while self.phase >= 1. {
                let Some(frame) = s.queue.pop_front() else {
                    self.phase = 0.;
                    break;
                };
                pos = Some(frame.after);
                self.phase -= 1.;
            }
        }
        if self.fade > 0 {
            self.fade -= 1;
            let t = self.fade as f32 / self.ramp() as f32;
            for (x, tail) in audio.iter_mut().zip(self.tail) {
                *x = *x * (1. - t) + tail * t;
            }
        }
        self.last = audio;
        self.history.push_back(pos);
        self.pending_positions += usize::from(pos.is_some());
        while self.history.len() > delay.min(self.rate as usize) {
            if let Some(Some(n)) = self.history.pop_front() {
                self.pending_positions -= 1;
                s.status.position = n
            }
        }
        if s.status.playing
            && s.eof
            && s.queue.is_empty()
            && self.fade == 0
            && self.pending_positions == 0
        {
            s.status.playing = false;
        }
        audio
    }
}

fn connect(
    state: Shared,
    tx: Sender<Event>,
    serial: u64,
    source: u32,
) -> Result<cpal::Stream, Error> {
    let d = cpal::default_host()
        .default_output_device()
        .ok_or(Error::NoDevice)?;
    let config = d.default_output_config().map_err(|_| Error::Output)?;
    let cfg = config.config();
    if cfg.channels == 0 || cfg.sample_rate == 0 {
        return Err(Error::Output);
    }
    let output = Output::new(cfg.sample_rate, source);
    let lost = move |e: cpal::Error| {
        if e.kind() != cpal::ErrorKind::Xrun {
            let _ = tx.send(Event::Lost(serial));
        }
    };
    macro_rules! build {
        ($t:ty) => {
            d.build_output_stream(
                cfg,
                callback::<$t>(state, output, config.channels() as usize),
                lost,
                None,
            )
        };
    }
    let stream = match config.sample_format() {
        SampleFormat::F32 => build!(f32),
        SampleFormat::I16 => build!(i16),
        SampleFormat::U16 => build!(u16),
        SampleFormat::I32 => build!(i32),
        SampleFormat::F64 => build!(f64),
        SampleFormat::I24 => build!(cpal::I24),
        _ => return Err(Error::Output),
    }
    .map_err(|_| Error::Output)?;
    stream.play().map_err(|_| Error::Output)?;
    Ok(stream)
}
fn callback<T: SizedSample + FromSample<f32>>(
    state: Shared,
    mut output: Output,
    channels: usize,
) -> impl FnMut(&mut [T], &cpal::OutputCallbackInfo) + Send + 'static {
    move |data, info| {
        let stamp = info.timestamp();
        let delay = (stamp.playback.duration_since(stamp.callback).as_secs_f64()
            * output.rate as f64)
            .round() as usize;
        let Ok(mut s) = state.try_lock() else {
            data.fill(T::from_sample(0.));
            return;
        };
        // 一回の呼び出しで先の分まで書く。時刻の基準は先頭の標本。
        let delay = delay.saturating_add((data.len() / channels).saturating_sub(1));
        for frame in data.chunks_exact_mut(channels) {
            let [l, r] = output.tick(&mut s, delay);
            for (i, y) in frame.iter_mut().enumerate() {
                let x = match (channels, i) {
                    (1, _) => (l + r) * 0.5,
                    (_, 0) => l,
                    (_, 1) => r,
                    _ => 0.,
                };
                *y = T::from_sample(if x.is_finite() { x.clamp(-1., 1.) } else { 0. });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_reopens_at_last_heard_frame() {
        let state = Arc::new(Mutex::new(State::default()));
        let (tx, rx) = mpsc::channel();
        let (opened, attempts) = mpsc::channel();
        let events = tx.clone();
        let shared = state.clone();
        let worker = thread::spawn(move || {
            run(
                "fixtures/wave.wav".into(),
                &shared,
                events,
                rx,
                move |_, _, n, rate| {
                    opened.send((n, rate)).unwrap();
                    if n == 1 { Err(Error::NoDevice) } else { Ok(()) }
                },
            )
        });
        let sync = || {
            let (ack, wait) = mpsc::channel();
            tx.send(Event::Sync(ack)).unwrap();
            wait.recv().unwrap();
        };
        let send = |c| tx.send(Event::Control(c)).unwrap();
        send(Command::Play);
        assert_eq!(attempts.recv().unwrap(), (1, 44100));
        sync();
        {
            let s = state.lock().unwrap();
            assert!(s.status.info.is_some());
            assert_eq!(s.status.error, Some(Error::NoDevice));
        }
        send(Command::Seek(700));
        send(Command::Seek(100));
        send(Command::Play);
        assert_eq!(attempts.recv().unwrap(), (2, 44100));
        sync();
        let mut out = Output::new(44100, 44100);
        {
            let mut s = state.lock().unwrap();
            for _ in 0..300 {
                out.tick(&mut s, 10);
            }
            assert_eq!(s.status.position, 390);
        }
        tx.send(Event::Lost(2)).unwrap();
        sync();
        assert_eq!(
            state.lock().unwrap().status.error,
            Some(Error::Disconnected)
        );
        send(Command::Play);
        assert_eq!(attempts.recv().unwrap(), (3, 44100));
        sync();
        {
            let s = state.lock().unwrap();
            assert_eq!(s.status.position, 390);
            assert_eq!(s.queue.front().unwrap().after, 391);
        }
        tx.send(Event::Close).unwrap();
        worker.join().unwrap().unwrap();
    }
    fn state() -> State {
        let mut s = State::default();
        s.control(Command::Play);
        s
    }
    #[test]
    fn heard_clock_seek_stop_and_reconnect() {
        let mut s = state();
        let mut out = Output::new(1000, 1000);
        let fill = |s: &mut State| {
            let p = s.status.position;
            for i in 1..=24 {
                s.queue.push_back(Frame {
                    audio: [1.; 2],
                    after: p + i,
                })
            }
        };
        fill(&mut s);
        for i in 1..=6 {
            let a = out.tick(&mut s, 3);
            assert_eq!(a[0], (i as f32 / 4.).min(1.));
        }
        assert_eq!(s.status.position, 3);
        for n in [100, 2, 75] {
            s.control(Command::Seek(n))
        }
        fill(&mut s);
        for _ in 0..3 {
            out.tick(&mut s, 3);
            assert_eq!(s.status.position, 75)
        }
        out.tick(&mut s, 3);
        assert_eq!(s.status.position, 76);
        s.control(Command::Stop);
        for i in 1..=10 {
            assert_eq!(out.tick(&mut s, 3)[0], (1. - i as f32 / 4.).max(0.));
        }
        assert_eq!(s.status.position, 76);
        for e in [Error::NoDevice, Error::Disconnected] {
            s.fail(e);
            assert_eq!(s.status.error, Some(e));
            let p = s.status.position;
            s.control(Command::Play);
            fill(&mut s);
            out.tick(&mut s, 0);
            assert_eq!(s.status.position, p + 1);
        }
    }
    #[test]
    fn repeat_waits_in_silence_for_new_samples() {
        let mut s = state();
        let mut out = Output::new(1000, 1000);
        s.queue.push_back(Frame {
            audio: [1.; 2],
            after: 1,
        });
        assert!(out.tick(&mut s, 0)[0] > 0.);
        s.control(Command::Repeat(Some(5..5)));
        assert_eq!(s.status.error, Some(Error::InvalidRange));
        s.control(Command::Repeat(Some(10..20)));
        assert_eq!(s.status.error, None);
        assert_eq!(out.tick(&mut s, 0), [0.; 2]);
        assert_eq!(s.status.position, 10);
    }
    #[test]
    fn callback_reports_only_the_audible_part_of_a_block() {
        use cpal::{OutputCallbackInfo, OutputStreamTimestamp, StreamInstant};
        let mut s = state();
        for after in 1..=16 {
            s.queue.push_back(Frame {
                audio: [1.; 2],
                after,
            });
        }
        let shared = Arc::new(Mutex::new(s));
        let mut write = callback::<f32>(shared.clone(), Output::new(1000, 1000), 2);
        for (ms, expected) in [(0, 0), (8, 6)] {
            let stamp = OutputStreamTimestamp {
                callback: StreamInstant::new(0, ms * 1_000_000),
                playback: StreamInstant::new(0, (ms + 3) * 1_000_000),
            };
            write(&mut [0.; 16], &OutputCallbackInfo::new(stamp));
            assert_eq!(shared.lock().unwrap().status.position, expected);
        }
    }
    #[test]
    fn repeat_only_selected_samples() {
        let path = std::path::Path::new("fixtures/wave.wav");
        let mut original = Reader::open(path).unwrap();
        let expected: Vec<_> = (0..110)
            .map(|_| original.next().unwrap().unwrap()[0])
            .collect();
        let mut source = Source::new(Reader::open(path).unwrap());
        let mut s = state();
        s.control(Command::Repeat(Some(100..107)));
        s.control(Command::Volume(0.5));
        source.jump(s.status.position, s.repeat.clone()).unwrap();
        let mut out = Output::new(44100, 44100);
        for i in 0..600 {
            s.queue.push_back(source.next().unwrap().unwrap());
            let a = out.tick(&mut s, 0);
            if i >= 176 {
                assert_eq!(a[0], expected[100 + i % 7] * 0.5)
            }
            assert_eq!(s.status.position, 100 + ((i + 1) % 7) as u64);
        }
    }
}
