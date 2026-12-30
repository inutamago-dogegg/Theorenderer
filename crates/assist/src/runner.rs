use super::*;
pub use assist::Conversation;
use std::{
    fs::File,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use theocore::assist::{self, Event, KeptError, State};

#[derive(Debug, PartialEq)]
pub enum Failure {
    Missing,
    SignIn,
    Quota(Option<u64>),
    Offline,
    Malformed,
    Interrupted,
    Cancelled,
    Timeout,
    Busy,
    Settings,
    Storage,
    Outdated,
    Tools,
    ToolStarted,
    Newer,
}
impl Failure {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Missing => "Codex が見つかりません。実行ファイルの場所を確認してください。",
            Self::SignIn => "Codex にサインインしてから、もう一度頼んでください。",
            Self::Quota(_) => "利用上限に達しました。",
            Self::Offline => "接続できません。通信を確認してもう一度頼んでください。",
            Self::Malformed => "返事の形が合いません。保存した返事を直して貼り付けてください。",
            Self::Interrupted => {
                "返事が途中で切れました。届いた部分を確認してもう一度頼んでください。"
            }
            Self::Cancelled => "依頼をやめました。",
            Self::Timeout => {
                "3分以内に返事が終わりませんでした。範囲を絞ってもう一度頼んでください。"
            }
            Self::Busy => "前の依頼が終わってから頼んでください。",
            Self::Settings => "依頼先の設定を確認してください。",
            Self::Outdated => {
                "Codex の版が古くて使えません。Codex を更新してからもう一度頼んでください。"
            }
            Self::Tools => {
                "Codex に道具を使わせない設定にできなかったため、何も送っていません。Codex を更新してからもう一度頼んでください。"
            }
            Self::ToolStarted => {
                "Codex が道具を使おうとしたので止めました。もう一度頼んでください。"
            }
            Self::Newer => {
                "この返事は新しい版で保存されています。Theorenderer を更新してから開いてください。"
            }
            Self::Storage => "返事を保存できません。空き容量と保存先を確認してください。",
        }
    }
}
impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Self {
        Self::Storage
    }
}

impl From<assist::Failure> for Failure {
    fn from(reason: assist::Failure) -> Self {
        use assist::Failure as F;
        match reason {
            F::Missing => Self::Missing,
            F::Outdated => Self::Outdated,
            F::Login => Self::SignIn,
            F::Limit(at) => Self::Quota(at),
            F::Offline => Self::Offline,
            F::Timeout => Self::Timeout,
            F::Interrupted => Self::Interrupted,
            F::InvalidReply => Self::Malformed,
            F::Isolation { sent: false } => Self::Tools,
            F::Isolation { sent: true } => Self::ToolStarted,
            F::Storage => Self::Storage,
            F::Busy => Self::Busy,
            F::Settings => Self::Settings,
        }
    }
}

/// 続けて頼む間だけ Codex を待たせる長さ。
const REST: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct Connection {
    codex: Arc<assist::Codex>,
    executable: PathBuf,
    uses: Arc<AtomicU64>,
    rest: Duration,
    trial: Option<Arc<Trial>>,
}
/// 確認用の接続を手放す時に、始めた会話を使い終わりにする。次につないだ時に Codex から消える。
struct Trial(Arc<assist::Codex>);
impl Drop for Trial {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}
impl Connection {
    pub fn new(executable: PathBuf) -> Self {
        Self::configured(executable, |_| {})
    }
    /// 動作確認で使う接続。続きを頼めるのは最後の会話だけで、手放した後は残さない。
    pub fn for_trial(executable: PathBuf) -> Self {
        let mut c = Self::new(executable);
        let codex = Arc::try_unwrap(c.codex).unwrap_or_else(|_| unreachable!());
        c.codex = Arc::new(codex.latest_only());
        c.trial = Some(Arc::new(Trial(c.codex.clone())));
        c
    }
    /// 前の会話の続きを、まだ頼めるか。
    pub fn continues(&self, conversation: &str) -> bool {
        self.codex.continues(conversation)
    }

    #[cfg(test)]
    pub(crate) fn with_limit(executable: PathBuf, limit: Duration) -> Self {
        Self::configured(executable, |s| s.limits[0] = limit)
    }

    fn configured(executable: PathBuf, configure: impl FnOnce(&mut assist::Settings)) -> Self {
        let mut settings = assist::Settings::new("theorenderer".into(), std::env::temp_dir());
        settings.executable = Some(executable.clone());
        // 試験は、使う人の控えに触れない。
        #[cfg(test)]
        {
            settings.talks = executable.parent().map(|dir| dir.join("talks"));
        }
        configure(&mut settings);
        Self {
            codex: Arc::new(assist::Codex::new(settings)),
            executable,
            uses: Default::default(),
            rest: REST,
            trial: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_rest(executable: PathBuf, rest: Duration) -> Self {
        Self {
            rest,
            ..Self::new(executable)
        }
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    fn enter(&self) -> Use<'_> {
        self.uses.fetch_add(1, Ordering::AcqRel);
        Use(self)
    }
}

/// 終わってから次に使われないまま時間が過ぎたら、待っている Codex を終わらせる。
struct Use<'a>(&'a Connection);
impl Drop for Use<'_> {
    fn drop(&mut self) {
        let Connection {
            codex, uses, rest, ..
        } = self.0;
        let now = uses.fetch_add(1, Ordering::AcqRel) + 1;
        let (codex, uses, rest) = (Arc::downgrade(codex), uses.clone(), *rest);
        thread::spawn(move || {
            thread::sleep(rest);
            if uses.load(Ordering::Acquire) == now
                && let Some(codex) = codex.upgrade()
            {
                codex.shutdown();
            }
        });
    }
}

pub struct Codex {
    pub connection: Connection,
    pub conversation: Conversation,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Answer {
    pub thread: Option<String>,
    pub text: String,
}
pub fn reopen(path: &Path) -> Result<Answer, Failure> {
    match assist::reopen(path) {
        Ok(mut kept) => {
            let text = if kept.part.is_empty() {
                kept.replies
                    .pop()
                    .filter(|s| !s.is_empty())
                    .ok_or(Failure::Interrupted)?
            } else {
                arrived(&kept.part).map_or(kept.part, |(_, whole)| whole)
            };
            Ok(Answer {
                thread: kept.conversation.or(kept.note),
                text,
            })
        }
        Err(KeptError::Newer) => Err(Failure::Newer),
        Err(KeptError::Missing | KeptError::Io) => Err(Failure::Storage),
        Err(KeptError::Corrupt) => BufReader::new(File::open(path)?)
            .lines()
            .map_while(Result::ok)
            .filter_map(|s| serde_json::from_str(&s).ok())
            .last()
            .ok_or(Failure::Interrupted),
    }
}

pub fn has_reply(path: &Path) -> bool {
    reopen(path).is_ok_and(|a| !a.text.is_empty())
}

pub struct Progress {
    pub elapsed: Duration,
    pub activity: &'static str,
    pub part: Option<String>,
    pub received: Option<String>,
}
pub trait Provider {
    /// 作業スレッドから呼ぶ。archive は依頼ごとに新しいファイルを指定する。
    fn run(
        &self,
        request: &Request,
        archive: &Path,
        cancel: &AtomicBool,
        notify: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure>;
}

pub(crate) fn request(r: &Request, archive: &Path, conversation: &Conversation) -> assist::Request {
    assist::Request {
        prompt: r.prompt().into(),
        images: r
            .images()
            .iter()
            .map(|bytes| assist::Image {
                format: assist::Format::Png,
                bytes: bytes.clone(),
            })
            .collect(),
        schema: Some(schema()),
        keep: Some(archive.to_owned()),
        conversation: conversation.clone(),
        note: match conversation {
            Conversation::Resume(id) => Some(id.clone()),
            _ => None,
        },
        ..Default::default()
    }
}

static BUSY: AtomicBool = AtomicBool::new(false);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

// 共通側は控えを作れなくても進むので、最初の通知で作成を確認するまで送信を待つ。
struct CheckedConnection {
    codex: Arc<assist::Codex>,
    ready: AtomicBool,
}
impl assist::Provider for CheckedConnection {
    fn run(&self, r: &assist::Request, link: &assist::Link) -> Result<(), assist::Failure> {
        link.send(Event::State(State::Connecting));
        while !self.ready.load(Ordering::Acquire) {
            if link.cancelled() {
                return Err(assist::Failure::Storage);
            }
            thread::sleep(Duration::from_millis(5));
        }
        assist::Provider::run(self.codex.as_ref(), r, link)
    }
}

impl Provider for Codex {
    fn run(
        &self,
        r: &Request,
        archive: &Path,
        cancel: &AtomicBool,
        notify: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        if BUSY.swap(true, Ordering::AcqRel) {
            return Err(Failure::Busy);
        }
        let _guard = Guard;
        let _use = self.connection.enter();
        let start = Instant::now();
        let provider = Arc::new(CheckedConnection {
            codex: self.connection.codex.clone(),
            ready: AtomicBool::new(false),
        });
        let request = request(r, archive, &self.conversation);
        let mut thread = request.note.clone();
        let mut turn = assist::start(provider.clone(), request);
        let mut activity = "返事を待っています";
        let mut last = None;
        let mut part = String::new();
        let mut notified = Instant::now();
        let mut storage = false;
        let end = loop {
            if cancel.load(Ordering::Acquire) {
                turn.cancel();
            }
            let mut received = None;
            match turn.poll() {
                Some(Event::State(State::Connecting)) => {
                    if turn.file().is_some() {
                        provider.ready.store(true, Ordering::Release);
                    }
                }
                Some(Event::State(State::Accepted | State::Thinking)) => {
                    activity = "案を考えています"
                }
                Some(Event::State(State::Writing)) => activity = "返事を書いています",
                Some(Event::Conversation(id)) if self.conversation == Conversation::New => {
                    thread = Some(id)
                }
                Some(Event::Delta(s)) => part.push_str(&s),
                Some(Event::Reply(text)) => {
                    activity = "返事を受け取りました";
                    part.clear();
                    received = Some(text.clone());
                    last = Some(text);
                }
                Some(Event::NotKept) => {
                    storage = true;
                    if turn.file().is_none() {
                        turn.cancel();
                    }
                }
                Some(Event::Finished) => break Ok(()),
                Some(Event::Failed(e)) => break Err(Failure::from(e)),
                Some(Event::Cancelled) => break Err(Failure::Cancelled),
                Some(_) => continue,
                None => {
                    thread::sleep(Duration::from_millis(20));
                    if notified.elapsed() < Duration::from_millis(150) {
                        continue;
                    }
                }
            }
            notify(Progress {
                elapsed: start.elapsed(),
                activity,
                received,
                part: (!part.is_empty()).then(|| part.clone()),
            });
            notified = Instant::now();
        };
        if !turn.kept()
            && let Some(path) = turn.file()
            && let (Some(dir), Some(name)) =
                (path.parent(), path.file_name().and_then(|s| s.to_str()))
        {
            let _ = assist::forget(dir, name);
        }
        let end = if storage { Err(Failure::Storage) } else { end };
        if end != Err(Failure::Cancelled) && last.is_none() && !part.is_empty() {
            notify(Progress {
                elapsed: start.elapsed(),
                activity,
                received: Some(part),
                part: None,
            });
        }
        match (end, last) {
            (Ok(()) | Err(Failure::Malformed), Some(text)) => {
                parse(&text).map_err(|_| Failure::Malformed)?;
                Ok(Answer { thread, text })
            }
            (Ok(()), None) => Err(Failure::Interrupted),
            (Err(e), _) => Err(e),
        }
    }
}
