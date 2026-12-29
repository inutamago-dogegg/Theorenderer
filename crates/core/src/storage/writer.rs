use super::*;
use std::sync::atomic::Ordering;
pub type Receipt = mpsc::Receiver<Result<()>>;
pub const CONFLICT: &str = "開いた後に作品が変更されました。上書きせず別の場所に保存してください。";
const ENTRIES: [&str; 4] = [
    "project.json",
    "recovery.json",
    "workspace.json",
    "title.json",
];
type Entries = [Option<Vec<u8>>; 4];
fn entries(root: &Path) -> Result<Entries> {
    let mut data = Entries::default();
    for (slot, name) in data.iter_mut().zip(ENTRIES) {
        let path = root.join(name);
        tiles::exists(&path)?;
        match fs::read(path) {
            Ok(b) => *slot = Some(b),
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(data)
}
pub(super) struct Lease {
    file: File,
    expected: Entries,
    pub(super) watched: guard::Watched,
}
impl Drop for Lease {
    fn drop(&mut self) {
        // fork 直後の子に記述子が残っていても、作品を閉じた時点で解放する。
        let _ = self.file.unlock();
    }
}
impl Lease {
    pub(super) fn acquire(root: &Path) -> Result<Self> {
        tiles::local(root)?;
        let mut options = File::options();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(3); // Do not allow deletion of the locked file.
        }
        let lock = root.join(".edit.lock");
        tiles::exists(&lock)?;
        let file = options.open(lock)?;
        file.try_lock().map_err(|e| match e {
            fs::TryLockError::WouldBlock => Error::from(ErrorKind::WouldBlock),
            fs::TryLockError::Error(e) => e,
        })?;
        let mut lease = Self {
            file,
            expected: Entries::default(),
            watched: guard::Watched::default(),
        };
        lease.expected = entries(root)?;
        lease.watched = guard::watch(root)?;
        Ok(lease)
    }
    pub(super) fn verify(&self, root: &Path) -> Result<()> {
        tiles::local(root)?;
        if self.expected != entries(root)?
            || self.watched != guard::watch(root).map_err(|_| Error::other(CONFLICT))?
        {
            return Err(Error::other(CONFLICT));
        }
        Ok(())
    }
    pub(super) fn replace(&mut self, root: &Path, tmp: &Path, name: &str) -> Result<()> {
        tiles::local(tmp.parent().unwrap())?;
        tiles::local(tmp)?;
        let bytes = fs::read(tmp)?;
        self.verify(root)?;
        replace_entry(tmp, root, name)?;
        self.expected[ENTRIES.iter().position(|n| *n == name).unwrap()] = Some(bytes);
        Ok(())
    }
    fn create(root: &Path, p: &Project) -> Result<Self> {
        fs::create_dir(root)?;
        let mut lease = Self::acquire(root)?;
        publish(root, p, Mode::Create, None, Some(&mut lease), |_| Ok(()))?;
        Ok(lease)
    }
}
type Owner = std::sync::Arc<std::sync::Mutex<Option<Lease>>>;
struct Job {
    keep: Option<(past::Reason, Option<String>)>,
    owner: Owner,
    project: Project,
    mode: Mode,
    undo: Option<Project>,
    copy: Option<(PathBuf, Project)>,
    reply: mpsc::Sender<Result<()>>,
}
#[derive(Clone)]
pub struct Writer(
    mpsc::Sender<Job>,
    Owner,
    PathBuf,
    past::Past,
    // 読まない。最後の一つが消える時の待ちのために持つ。
    #[allow(dead_code)] std::sync::Arc<Closing>,
);
// 最後の一つが消える時に、残している途中の前の形を待つ。整理は途中でやめさせる。
struct Closing(std::sync::Arc<past::Work>);
impl Drop for Closing {
    fn drop(&mut self) {
        self.0.wanted.fetch_add(1, Ordering::SeqCst);
        self.0.wait();
    }
}
// 間引きは画素を全部確かめるので、しばらく触っていない時に行う。
const IDLE: std::time::Duration = std::time::Duration::from_secs(60);
impl Writer {
    // Display names belong to the folder, independently of painting history.
    pub fn rename(&self, name: &str) -> Result<()> {
        let root = &self.2;
        let mut owner = self.1.lock().unwrap();
        let lease = owner.as_mut().ok_or_else(|| Error::other(CONFLICT))?;
        lease.verify(root)?;
        if let Some(old) = &lease.expected[3] {
            version(old)?;
        }
        let tmp = root.join(format!(
            ".title-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        write(
            &tmp,
            &serde_json::to_vec(&serde_json::json!({"version":1,"name":name}))?,
        )?;
        lease.replace(root, &tmp, "title.json")
    }
    pub fn open(root: PathBuf) -> Result<(Self, Resume)> {
        // 作品フォルダの別名は同じロックへまとめ、作品内のリンクは拒む。
        let root = root.canonicalize()?;
        tiles::local(&root.join("project.json"))?;
        let mut lease = Lease::acquire(&root)?;
        let mut state = resume(&root)?;
        lease.verify(&root)?;
        if state.notice.is_none() {
            match clips::migrate(&root, &lease, |_| Ok(())) {
                Ok(false) => {}
                result => {
                    lease.expected = entries(&root)?;
                    lease.watched = guard::watch(&root)?;
                    state = resume(&root)?;
                    if result.is_err() {
                        state.notice=Some("資料を棚へ移し終えていません。作品を渡す前に、空きと資料を確認して開き直してください。".into());
                    }
                }
            }
        }
        if state.notice.is_none() && state.project.items(Kind::Reference).any(clips::missing) {
            state.notice = Some("この資料はこのパソコンにありません".into());
        }
        Ok((
            Self::start(root, Some(lease), Some(state.project.clone())),
            state,
        ))
    }
    pub fn new(root: PathBuf) -> Self {
        Self::start(root, None, None)
    }
    fn start(root: PathBuf, lease: Option<Lease>, initial: Option<Project>) -> Self {
        let mut recorder = past::Recorder::new(root.clone(), initial, Default::default());
        let past = recorder.past.clone();
        let (tx, rx) = mpsc::channel::<Job>();
        let path = root.clone();
        let owner: Owner = std::sync::Arc::new(std::sync::Mutex::new(lease));
        let lent = std::sync::Arc::downgrade(&owner);
        let work = past.work.clone();
        let closing = std::sync::Arc::new(Closing(work.clone()));
        thread::spawn(move || {
            crate::priority::background();
            loop {
                let job = if recorder.untidy() {
                    match rx.recv_timeout(IDLE) {
                        Ok(job) => job,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            // 整理の間に、別の窓が同じ作品を開かないようにする。
                            let _busy = work.begin(past::Doing::Cleaning);
                            if let Some(_owner) = lent.upgrade() {
                                recorder.tidy();
                            }
                            continue;
                        }
                        Err(_) => break,
                    }
                } else {
                    match rx.recv() {
                        Ok(job) => job,
                        Err(_) => break,
                    }
                };
                work.wanted.fetch_sub(1, Ordering::SeqCst);
                let mut busy = None;
                let result = (|| {
                    if let Some((path, checkpoint)) = &job.copy {
                        if let Some(parent) = path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        let mut copy = Lease::create(path, checkpoint)?;
                        return publish(
                            path,
                            &job.project,
                            Mode::Recovery,
                            job.undo.as_ref(),
                            Some(&mut copy),
                            |_| Ok(()),
                        );
                    }
                    let mut owner = job.owner.lock().unwrap();
                    if job.mode == Mode::Create {
                        *owner = Some(Lease::create(&root, &job.project)?);
                        recorder.initial = Some(job.project.clone());
                        return Ok(());
                    }
                    let lease = owner.as_mut().ok_or_else(|| Error::other(CONFLICT))?;
                    if let Some((reason, name)) = job.keep {
                        lease.verify(&root)?;
                        drop(owner);
                        busy = Some(work.begin(past::Doing::Keeping));
                        return recorder.record_named(&job.project, reason, name);
                    }
                    if job.mode == Mode::WorkspaceOnly {
                        session(&root, &job.project, lease)
                    } else {
                        publish(
                            &root,
                            &job.project,
                            job.mode,
                            job.undo.as_ref(),
                            Some(lease),
                            |_| Ok(()),
                        )?;
                        drop(owner);
                        // 作品はもう保存できている。前の形を残す間、保存の返事を待たせない。
                        busy = Some(work.begin(past::Doing::Keeping));
                        let _ = job.reply.send(Ok(()));
                        let reason = if job.mode == Mode::Save {
                            past::Reason::Saved
                        } else {
                            past::Reason::Auto
                        };
                        *recorder.past.notice.lock().unwrap() = None;
                        if let Err(e) = recorder.record(&job.project, reason) {
                            *recorder.past.notice.lock().unwrap() =
                                Some(format!("作品は保存しました。前の形は残せませんでした。{e}"));
                        }
                        Ok(())
                    }
                })();
                drop(job.owner);
                drop(busy);
                let _ = job.reply.send(result);
            }
        });
        Self(tx, owner, path, past, closing)
    }
    pub fn submit(&self, p: &Project, mode: Mode) -> Receipt {
        self.enqueue(p, mode, None, None)
    }
    pub fn enqueue(
        &self,
        p: &Project,
        mode: Mode,
        undo: Option<&Project>,
        copy: Option<(PathBuf, Project)>,
    ) -> Receipt {
        self.send(p, mode, undo, copy, None)
    }
    pub fn past(&self) -> past::Past {
        self.3.clone()
    }
    pub fn set_past_offset(&self, minutes: i32) {
        *self.3.offset.lock().unwrap() = Some(minutes)
    }
    pub fn take_past_notice(&self) -> Option<String> {
        self.3.notice.lock().unwrap().take()
    }
    pub fn keep(&self, p: &Project, reason: past::Reason) -> Receipt {
        self.send(p, Mode::Save, None, None, Some((reason, None)))
    }
    /// 戻す直前の形を残す。戻せない案や資料があれば、後の整理でも消えないようにする。
    pub fn keep_before_restore(&self, p: &Project, left: &[(Id, String)]) -> Receipt {
        let keep = (past::Reason::BeforeRestore, past::left_name(left));
        self.send(p, Mode::Save, None, None, Some(keep))
    }
    fn send(
        &self,
        p: &Project,
        mode: Mode,
        undo: Option<&Project>,
        copy: Option<(PathBuf, Project)>,
        keep: Option<(past::Reason, Option<String>)>,
    ) -> Receipt {
        let (tx, rx) = mpsc::channel();
        self.3.work.wanted.fetch_add(1, Ordering::SeqCst);
        let _ = self.0.send(Job {
            keep,
            owner: self.1.clone(),
            project: p.clone(),
            mode,
            undo: undo.cloned(),
            copy,
            reply: tx,
        });
        rx
    }
}

#[test]
fn reopen_with_cloned_descriptors() -> Result<()> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&target)?;
    let root = target.canonicalize()?.join(format!(
        "lease-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let project = Project::new("開き直す".into(), 67, 37).unwrap();
    let lease = Lease::create(&root, &project)?;
    let edit_copy = lease.file.try_clone()?;
    let write = WriteLock::acquire(&root)?;
    let write_copy = write.0.try_clone()?;
    assert_eq!(
        Lease::acquire(&root).err().unwrap().kind(),
        ErrorKind::WouldBlock
    );
    assert_eq!(
        WriteLock::acquire(&root).err().unwrap().kind(),
        ErrorKind::WouldBlock
    );
    drop(write);
    let saving = WriteLock::acquire(&root)?;
    drop(saving);
    drop(lease);
    let (reopened, _) = Writer::open(root.clone())?;
    let saving = WriteLock::acquire(&root)?;
    drop((edit_copy, write_copy));
    assert_eq!(
        Writer::open(root.clone()).err().unwrap().kind(),
        ErrorKind::WouldBlock
    );
    assert_eq!(
        WriteLock::acquire(&root).err().unwrap().kind(),
        ErrorKind::WouldBlock
    );
    drop((saving, reopened));
    drop(Writer::open(root.clone())?);
    fs::remove_dir_all(root)
}
