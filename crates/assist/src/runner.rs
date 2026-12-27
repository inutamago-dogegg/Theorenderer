use super::*;
#[path = "tree.rs"]
mod tree;
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Debug, PartialEq)]
pub enum Failure {
    Missing,
    SignIn,
    Quota(Option<String>),
    Offline,
    Malformed,
    Interrupted,
    Cancelled,
    Timeout,
    Busy,
    Settings,
    Storage,
}
impl Failure {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Missing => "Codex が見つかりません。実行ファイルの場所を確認してください。",
            Self::SignIn => "Codex にサインインしてから、もう一度頼んでください。",
            Self::Quota(_) => "利用枠を使い切りました。枠が戻ってからもう一度頼んでください。",
            Self::Offline => "接続できません。通信を確認してもう一度頼んでください。",
            Self::Malformed => "返事の形が合いません。保存した返事を直して貼り付けてください。",
            Self::Interrupted => {
                "返事が途中で切れました。届いた部分を確認してもう一度頼んでください。"
            }
            Self::Cancelled => "依頼を取りやめました。作品はそのままです。",
            Self::Timeout => {
                "3分以内に返事が終わりませんでした。範囲を絞ってもう一度頼んでください。"
            }
            Self::Busy => "前の依頼が終わってから頼んでください。",
            Self::Settings => "依頼先の設定を確認してください。",
            Self::Storage => "返事を保存できません。空き容量と保存先を確認してください。",
        }
    }
}
impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Self {
        Self::Storage
    }
}
pub(crate) fn classify(s: &str) -> Failure {
    let l = s.to_ascii_lowercase();
    let has = |items: &[&str]| items.iter().any(|x| l.contains(x));
    if has(&[
        "usage limit",
        "rate_limit_exceeded",
        "usage_limit",
        "quota",
        "rate limit",
        "429",
    ]) {
        let reset = [
            "try again at ",
            "resets at ",
            "resets_at\":",
            "reset_at\":",
            "resets_at:",
            "reset_at:",
            "try again in ",
        ]
        .iter()
        .find_map(|x| {
            l.find(x).map(|i| {
                s[i + x.len()..]
                    .trim_start()
                    .trim_start_matches('"')
                    .split(['"', '}', '\n', ','])
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_owned()
            })
        });
        Failure::Quota(reset.filter(|s| !s.is_empty()))
    } else if has(&[
        "sign in",
        "login",
        "unauthorized",
        "401",
        "authentication",
        "not logged",
    ]) {
        Failure::SignIn
    } else if has(&[
        "network",
        "connection",
        "dns",
        "offline",
        "error sending request",
        "connect to",
    ]) {
        Failure::Offline
    } else {
        Failure::Interrupted
    }
}
pub enum Conversation {
    Once,
    New,
    Resume(String),
}
pub struct Codex {
    pub executable: PathBuf,
    pub conversation: Conversation,
    pub model: Option<String>,
    pub effort: Option<String>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Answer {
    pub thread: Option<String>,
    pub text: String,
}
pub fn reopen(path: &Path) -> Result<Answer, Failure> {
    BufReader::new(File::open(path)?)
        .lines()
        .map_while(Result::ok)
        .filter_map(|s| serde_json::from_str(&s).ok())
        .last()
        .ok_or(Failure::Interrupted)
}
pub struct Progress {
    pub elapsed: Duration,
    pub activity: &'static str,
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
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
static BUSY: AtomicBool = AtomicBool::new(false);
pub(crate) fn write_request(work: &Path, r: &Request, cmd: &mut Command) -> io::Result<()> {
    fs::write(work.join("schema.json"), schema().to_string())?;
    fs::write(work.join("request.txt"), r.prompt())?;
    for (n, png) in r.images().iter().enumerate() {
        let name = format!("frame-{n}.png");
        fs::write(work.join(&name), png)?;
        cmd.arg("--image").arg(name);
    }
    Ok(())
}

struct Guard(PathBuf);
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.0);
        }
        BUSY.store(false, Ordering::Release);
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
        if BUSY.swap(true, Ordering::AcqRel) {
            return Err(Failure::Busy);
        }
        let mut guard = Guard(PathBuf::new());
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        if !self.executable.is_absolute() {
            return Err(Failure::Settings);
        }
        let mut cmd = Command::new(&self.executable);
        cmd.args([
            "exec",
            "--sandbox",
            "read-only",
            "--skip-git-repo-check",
            "--json",
            "--ignore-user-config",
            "--web-search",
            "disabled",
            "--no-subagents",
            "--no-read-memories",
            "--output-schema",
            "schema.json",
        ]);
        for (flag, value) in [("--model", &self.model), ("--effort", &self.effort)] {
            if let Some(s) = value {
                if s.is_empty() || s.starts_with('-') || s.contains(char::is_whitespace) {
                    return Err(Failure::Settings);
                }
                cmd.arg(flag).arg(s);
            }
        }
        let mut thread = None;
        match &self.conversation {
            Conversation::Once => {
                cmd.arg("--ephemeral");
            }
            Conversation::New => {}
            Conversation::Resume(id) => {
                if !uuid(id) {
                    return Err(Failure::Settings);
                }
                cmd.args(["resume", id]);
                thread = Some(id.clone());
            }
        }
        let work = archive.with_extension("work");
        fs::create_dir(&work)?;
        guard.0 = work.clone();
        write_request(&work, r, &mut cmd)?;
        cmd.arg("-")
            .current_dir(&work)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut file = File::create_new(archive)?;
        let start = Instant::now();
        let (tree, mut child) = tree::Tree::spawn(&mut cmd).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                Failure::Missing
            } else {
                Failure::Settings
            }
        })?;
        let mut input = child.stdin.take().unwrap();
        let prompt = r.prompt.clone();
        let writer = thread::spawn(move || input.write_all(prompt.as_bytes()));
        let (tx, rx) = mpsc::sync_channel(16);
        let readers = [
            Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
            Box::new(child.stderr.take().unwrap()),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, pipe)| {
            let tx = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(pipe.take(8_000_000))
                    .lines()
                    .map_while(Result::ok)
                {
                    if tx.send((i, line)).is_err() {
                        break;
                    }
                }
            })
        })
        .collect::<Vec<_>>();
        drop(tx);
        let mut last = None;
        let mut error = Failure::Interrupted;
        let mut activity = "返事を待っています";
        let mut failed = false;
        let mut incomplete = true;
        let result = (|| {
            loop {
                if cancel.load(Ordering::Acquire) {
                    return Err(Failure::Cancelled);
                }
                if start.elapsed() >= Duration::from_secs(180) {
                    return Err(Failure::Timeout);
                }
                let mut received = None;
                match rx.recv_timeout(Duration::from_millis(150)) {
                    Ok((i, s)) => {
                        let event = serde_json::from_str::<Json>(&s).unwrap_or_default();
                        match event["type"].as_str() {
                            _ if i == 1 => {
                                let f = classify(&s);
                                if f != Failure::Interrupted {
                                    error = f;
                                }
                            }
                            Some("turn.completed") => incomplete = false,
                            Some("thread.started")
                                if !matches!(self.conversation, Conversation::Once) =>
                            {
                                if let Some(id) = event["thread_id"].as_str().filter(|id| uuid(id))
                                {
                                    thread = Some(id.into());
                                }
                            }
                            Some("turn.started") => activity = "案を考えています",
                            Some("item.started") => activity = "返事を作っています",
                            Some("item.completed" | "item.updated")
                                if event["item"]["type"] == "agent_message" =>
                            {
                                if let Some(text) = event["item"]["text"].as_str() {
                                    let answer = Answer {
                                        thread: thread.clone(),
                                        text: text.into(),
                                    };
                                    writeln!(file, "{}", json!(answer))?;
                                    file.sync_data()?;
                                    received = Some(text.into());
                                    activity = "返事を受け取りました";
                                    incomplete = true;
                                    last = None;
                                    if event["type"] == "item.completed" {
                                        last = Some(answer)
                                    }
                                }
                            }
                            Some("turn.failed" | "error") => {
                                failed |= event["type"] == "turn.failed";
                                let f = classify(&s);
                                if f != Failure::Interrupted {
                                    error = f
                                }
                            }
                            _ => {}
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if let Some(status) = child.try_wait()? {
                            if incomplete || failed || !status.success() {
                                return Err(error);
                            }
                            let answer = last.ok_or(error)?;
                            parse(&answer.text).map_err(|_| Failure::Malformed)?;
                            return Ok(answer);
                        }
                        thread::sleep(Duration::from_millis(30));
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                notify(Progress {
                    elapsed: start.elapsed(),
                    activity,
                    received,
                });
            }
        })();
        drop(tree);
        drop(rx);
        let _ = child.wait();
        let _ = writer.join();
        for reader in readers {
            let _ = reader.join();
        }
        result
    }
}
