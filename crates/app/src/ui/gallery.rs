#[cfg(test)]
pub(super) mod tests;
use super::*;
use crate::ui::widgets::Choices as _;
use std::{io, path::Path, thread};
use works::{Entry, MoveIssue, MoveJob};

impl std::ops::Deref for Recent {
    type Target = Entry;
    fn deref(&self) -> &Entry {
        &self.entry
    }
}
impl std::ops::DerefMut for Recent {
    fn deref_mut(&mut self) -> &mut Entry {
        &mut self.entry
    }
}
impl Recent {
    fn new(entry: Entry, opened: String) -> Self {
        Self {
            entry,
            opened,
            preview: None,
            unavailable: false,
        }
    }
}

fn millis(s: &str) -> Option<u64> {
    let parts = s
        .split(['/', ' ', ':'])
        .filter(|s| !s.is_empty())
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let [year, month, day, hour, minute]: [u16; 5] = parts.try_into().ok()?;
    #[cfg(unix)]
    let ms = {
        let mut t: libc::tm = unsafe { std::mem::zeroed() };
        t.tm_year = i32::from(year) - 1900;
        t.tm_mon = i32::from(month) - 1;
        t.tm_mday = day.into();
        t.tm_hour = hour.into();
        t.tm_min = minute.into();
        t.tm_isdst = -1;
        u64::try_from(unsafe { libc::mktime(&mut t) })
            .ok()?
            .checked_mul(1000)?
    };
    #[cfg(windows)]
    let ms = {
        use windows::Win32::{
            Foundation::{FILETIME, SYSTEMTIME},
            System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime},
        };
        let t = SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDay: day,
            wHour: hour,
            wMinute: minute,
            ..Default::default()
        };
        let mut utc = SYSTEMTIME::default();
        let mut file = FILETIME::default();
        unsafe {
            TzSpecificLocalTimeToSystemTime(None, &t, &mut utc).ok()?;
            SystemTimeToFileTime(&utc, &mut file).ok()?;
        }
        ((u64::from(file.dwHighDateTime) << 32) | u64::from(file.dwLowDateTime))
            .checked_sub(116444736000000000)?
            / 10000
    };
    (local(UNIX_EPOCH.checked_add(Duration::from_millis(ms))?) == s).then_some(ms)
}
pub(super) fn save(config: &Path, rows: &[Recent]) -> io::Result<()> {
    fs::create_dir_all(config)?;
    works::save_settings(&config.join("works.json"), &rows)
}
pub(super) fn load(config: &Path) -> io::Result<(Vec<Recent>, String)> {
    let file = config.join("works.json");
    if file.try_exists()? || config.join("works.json.old").try_exists()? {
        let (mut rows, backup) = works::load_settings::<Vec<Recent>>(&file)?;
        if backup.is_some() || !file.try_exists()? {
            save(config, &rows)?;
        }
        for r in &mut rows {
            if r.opened.is_empty()
                && r.last != 0
                && let Some(t) = UNIX_EPOCH.checked_add(Duration::from_millis(r.last))
            {
                r.opened = local(t);
            }
        }
        let message = if backup.is_some() {
            "最近開いた作品の一覧を読み込めません。"
        } else {
            ""
        };
        return Ok((rows, message.into()));
    }
    #[derive(Deserialize)]
    struct Old {
        name: String,
        path: PathBuf,
        opened: String,
    }
    let old = config.join("recent.json");
    if !old.try_exists()? {
        return Ok(Default::default());
    }
    let data: Vec<Old> = serde_json::from_slice(&fs::read(old)?)?;
    let rows: Vec<_> = data
        .into_iter()
        .map(|r| {
            let entry = Entry {
                name: r.name,
                path: r.path,
                last: millis(&r.opened).unwrap_or_default(),
            };
            Recent::new(entry, r.opened)
        })
        .collect();
    save(config, &rows)?;
    Ok((rows, String::new()))
}

type CopyResult = io::Result<(PathBuf, String)>;
enum Job {
    Copy(thread::JoinHandle<CopyResult>),
    Move(MoveJob, u64),
}
struct Pending {
    entry: Entry,
    job: Job,
}
type Restore = Box<dyn Fn() -> Result<(), MoveIssue> + Send>;
struct Removed {
    card: Recent,
    index: usize,
    restore: Option<Restore>,
}
impl Drop for Gallery {
    fn drop(&mut self) {
        for pending in self.jobs.drain(..) {
            match pending.job {
                Job::Copy(handle) => {
                    let _ = handle.join();
                }
                Job::Move(job, _) => {
                    let _ = wait(&job);
                }
            }
        }
    }
}
pub(super) struct Menu {
    entry: Entry,
    button: Id,
    at: Pos2,
    choice: usize,
    missing: bool,
    /// 開いたキーで、そのまま項目まで決めない。
    fresh: bool,
}
#[derive(Default)]
pub(super) struct Gallery {
    pub(super) menu: Option<Menu>,
    pub(super) focus: Option<PathBuf>,
    pub(super) failure: Option<(PathBuf, String)>,
    jobs: Vec<Pending>,
    serial: u64,
    removed: Option<Removed>,
}
pub(super) fn actions(missing: bool) -> &'static [&'static str] {
    if missing {
        &["場所を選び直す", "一覧から外す"]
    } else {
        &[
            "名前を変える",
            "同じ場所に作品を複製",
            "作品の場所を表示",
            "ごみ箱に移動",
        ]
    }
}
impl Gallery {
    pub(super) fn reset(&mut self) {
        self.serial += 1;
        self.removed = None;
        self.menu = None;
        self.focus = None;
    }
    pub(super) fn busy(&self, path: &Path) -> Option<&'static str> {
        self.jobs
            .iter()
            .find(|p| p.entry.path == path)
            .map(|p| match p.job {
                Job::Copy(_) => "複製しています…",
                Job::Move(..) => "ごみ箱に移動しています…",
            })
    }
    pub(super) fn card(&mut self, ui: &Ui, card: &Response, b: &Response, r: &Recent) {
        if self.focus.as_ref() == Some(&r.path) {
            b.request_focus();
            self.focus = None;
        }
        // 右クリックは押した所、「…」とキーはボタンの下に出す。
        let right = card
            .contains_pointer()
            .then(|| {
                ui.input(|i| {
                    i.pointer
                        .secondary_clicked()
                        .then(|| i.pointer.interact_pos())
                })
            })
            .flatten()
            .flatten();
        if right.is_some() || b.clicked() {
            self.menu = Some(Menu {
                entry: r.entry.clone(),
                button: b.id,
                at: right.unwrap_or(b.rect.left_bottom()),
                choice: 0,
                missing: r.missing(&["project.json"]),
                fresh: true,
            });
        }
    }
}
pub(super) fn reveal(path: &Path) -> io::Result<()> {
    use std::process::Command;
    #[cfg(windows)]
    let child = Command::new("explorer").arg("/select,").arg(path).spawn()?;
    #[cfg(target_os = "macos")]
    let child = Command::new("open").arg("-R").arg(path).spawn()?;
    #[cfg(all(unix, not(target_os = "macos")))]
    let child = Command::new("xdg-open")
        .arg(path.parent().ok_or(io::ErrorKind::InvalidInput)?)
        .spawn()?;
    thread::spawn(move || {
        let mut child = child;
        let _ = child.wait();
    });
    Ok(())
}
/// 知らせの一行に収まるように、長い作品名を縮める。
fn short(name: &str) -> String {
    let mut rest = name.chars();
    let head: String = rest.by_ref().take(15).collect();
    match rest.next() {
        Some(last) if rest.next().is_none() => format!("{head}{last}"),
        Some(_) => format!("{head}…"),
        None => head,
    }
}
fn move_error(name: &str, e: MoveIssue) -> String {
    let why = match e {
        MoveIssue::Other(e) if e.kind() == io::ErrorKind::WouldBlock => {
            return locked(name, "ごみ箱に移動");
        }
        MoveIssue::TooBig(_) => "ごみ箱に入る大きさを超えています。",
        MoveIssue::TooLong(_) => "ファイルの場所が深すぎます。",
        MoveIssue::Denied(_) => "保存先に書き込めません。",
        MoveIssue::Other(e) => &reason(&e),
        _ => "この場所ではごみ箱が使えません。",
    };
    let name = short(name);
    format!("「{name}」をごみ箱に移せません。{why}")
}
fn locked(name: &str, action: &str) -> String {
    let name = short(name);
    format!("「{name}」を別のウィンドウで閉じてから{action}してください。")
}
fn wait(job: &MoveJob) -> works::Outcome {
    loop {
        if let Some(result) = job.wait(Duration::from_secs(1)) {
            return result;
        }
    }
}
fn move_job(path: PathBuf, send: impl FnOnce(&Path) -> works::Outcome + Send + 'static) -> MoveJob {
    MoveJob::with(path, move |path| {
        storage::check_move(path)?;
        send(path)
    })
}
impl Studio {
    pub(super) fn register(&mut self, path: PathBuf, name: String, old: Option<PathBuf>) {
        let last = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let entry = Entry {
            path: path.clone(),
            name: name.clone(),
            last,
        };
        self.change_entries(|entries| {
            if let Some(old) = old {
                works::relocate(entries, &old, entry)
            } else {
                works::opened(entries, entry)
            }
            works::update(entries, &path, name, last);
        });
        self.recent[0].opened = date();
        self.save_recents();
    }
    fn change_entries(&mut self, change: impl FnOnce(&mut Vec<Entry>)) {
        let mut entries = self.recent.iter().map(|r| r.entry.clone()).collect();
        change(&mut entries);
        let mut cards: std::collections::HashMap<_, _> =
            self.recent.drain(..).map(|r| (r.path.clone(), r)).collect();
        self.recent = entries
            .into_iter()
            .map(|entry| {
                if let Some(mut card) = cards.remove(&entry.path) {
                    card.entry = entry;
                    card
                } else {
                    Recent::new(entry, String::new())
                }
            })
            .collect();
    }
    fn remove_card(&mut self, path: &Path) -> Option<(usize, Recent)> {
        let index = self.recent.iter().position(|r| r.path == path)?;
        let card = self.recent[index].clone();
        self.change_entries(|entries| works::remove(entries, path));
        self.save_recents();
        Some((index, card))
    }
    pub(super) fn gallery_menu(&mut self, ui: &mut Ui) {
        let Some(m) = &mut self.gallery.menu else {
            return;
        };
        let items = actions(m.missing);
        let ctx = ui.ctx();
        let mut action = None;
        let mut close = false;
        let fresh = std::mem::take(&mut m.fresh);
        ctx.input_mut(|i| {
            if fresh {
                return;
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                m.choice = (m.choice + 1) % items.len()
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                m.choice = (m.choice + items.len() - 1) % items.len()
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                action = Some(items[m.choice])
            }
            close = i.consume_key(Modifiers::NONE, Key::Escape);
        });
        let popup = Area::new(Id::unique("work-menu"))
            .order(Order::Foreground)
            .fixed_pos(m.at)
            .constrain_to(ctx.content_rect())
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(165.);
                    // 印も押せる所も、行の端から端まで。
                    ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                        for (n, &label) in items.iter().enumerate() {
                            let b = ui.choice(n == m.choice, label);
                            if n == m.choice {
                                b.request_focus()
                            }
                            if b.clicked() {
                                action = Some(label)
                            }
                        }
                    });
                });
            });
        if close
            || action.is_some()
            || popup.response.clicked_elsewhere()
                && ctx.input(|i| i.pointer.primary_clicked())
                && !ctx.read_response(m.button).is_some_and(|b| b.clicked())
        {
            let menu = self.gallery.menu.take().unwrap();
            ctx.memory_mut(|mem| mem.request_focus(menu.button));
            if let Some(action) = action {
                self.card_action(menu.entry, action)
            }
        }
    }
    pub(super) fn card_action(&mut self, entry: Entry, action: &str) {
        self.error.clear();
        self.gallery.failure = None;
        let path = entry.path.clone();
        match action {
            "名前を変える" => self.title.begin(path, entry.name),
            "作品の場所を表示" => {
                if let Err(e) = reveal(&path) {
                    self.error = format!("作品の場所を表示できません。{}", reason(&e));
                    self.gallery.failure = Some((path, self.error.clone()));
                }
            }
            "場所を選び直す" => {
                self.missing = Some((path, entry.name));
                self.dialog = Some(Dialog::Open);
                self.pick_open()
            }
            "一覧から外す" => {
                self.remove_card(&path);
            }
            "同じ場所に作品を複製" => {
                let name = entry.name.clone();
                match thread::Builder::new().spawn(move || storage::duplicate(&path, &name)) {
                    Ok(handle) => self.gallery.jobs.push(Pending {
                        entry,
                        job: Job::Copy(handle),
                    }),
                    Err(e) => {
                        self.error =
                            format!("「{}」を複製できません。{}", short(&entry.name), reason(&e))
                    }
                }
            }
            "ごみ箱に移動" => {
                self.gallery.reset();
                let job = move_job(path, |p| wait(&MoveJob::start(p.into())));
                self.gallery.jobs.push(Pending {
                    entry,
                    job: Job::Move(job, self.gallery.serial),
                });
            }
            _ => unreachable!(),
        }
    }
    pub(super) fn poll_gallery(&mut self, ctx: &Context, closing: bool) {
        for pending in std::mem::take(&mut self.gallery.jobs) {
            let Pending { entry, job } = pending;
            match job {
                Job::Copy(h) if closing || h.is_finished() => {
                    match h
                        .join()
                        .unwrap_or_else(|_| Err(io::Error::other("複製を中断しました")))
                    {
                        Ok((path, name)) => {
                            let idle = self.title.editing.is_none() && self.gallery.menu.is_none();
                            if self.doc.is_none() && self.dialog.is_none() && idle {
                                self.gallery.focus = Some(path.clone());
                            }
                            self.register(path, name, None);
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            self.error = locked(&entry.name, "同じ場所に作品を複製");
                            self.gallery.failure = Some((entry.path, self.error.clone()));
                        }
                        Err(e) => {
                            self.error = format!(
                                "「{}」を複製できません。{}",
                                short(&entry.name),
                                reason(&e)
                            );
                            self.gallery.failure = Some((entry.path, self.error.clone()));
                        }
                    }
                }
                Job::Move(job, serial) => {
                    let result = if closing {
                        Some(wait(&job))
                    } else {
                        job.poll()
                    };
                    match result {
                        None => self.gallery.jobs.push(Pending {
                            entry,
                            job: Job::Move(job, serial),
                        }),
                        Some(Err(e)) => {
                            self.error = move_error(&entry.name, e);
                            self.gallery.failure = Some((entry.path, self.error.clone()));
                        }
                        Some(Ok(ticket)) => {
                            if let Some((index, card)) = self.remove_card(&entry.path)
                                && serial == self.gallery.serial
                            {
                                self.gallery.removed = Some(Removed {
                                    card,
                                    index,
                                    restore: ticket.map(|t| {
                                        Box::new(move || t.restore(&["project.json"])) as Restore
                                    }),
                                })
                            }
                        }
                    }
                }
                job => self.gallery.jobs.push(Pending { entry, job }),
            }
        }
        if !self.gallery.jobs.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(20))
        }
    }
    /// 見出しと一覧の間のすき間に、知らせと「元に戻す」を出す。出ても消えても絵は動かない。
    pub(super) fn notice_row(&mut self, ui: &mut Ui, margin: f32) {
        // 知らせが出ても消えても、下の絵の位置を変えない。
        const HEIGHT: f32 = 31.;
        let mut area = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), HEIGHT));
        ui.add_space(HEIGHT);
        area = area.shrink2(vec2(margin, 0.));
        let removed = self.gallery.removed.as_ref();
        let (color, text) = if !self.error.is_empty()
            && self.dialog.is_none()
            && !self
                .gallery
                .failure
                .as_ref()
                .is_some_and(|(_, msg)| msg == &self.error)
        {
            (RED, self.error.clone())
        } else if self.list_error {
            let text = "最近開いた作品の一覧を読み込めません。";
            (RED, text.into())
        } else if let Some(r) = removed {
            let text = format!("ごみ箱　「{}」", short(&r.card.name));
            (ui.visuals().text_color(), text)
        } else {
            return;
        };
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(area)
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.scope(|ui| {
            ui.set_max_width(area.width() - 80.);
            ui.add(Label::new(RichText::new(&text).color(color)).truncate())
                .on_hover_text(&text);
        });
        if removed.is_some_and(|r| r.restore.is_some()) && row.button("元に戻す").clicked() {
            self.restore_work();
        }
    }
    fn restore_work(&mut self) {
        let Some(r) = &self.gallery.removed else {
            return;
        };
        let Some(restore) = &r.restore else { return };
        match restore() {
            Ok(()) => {
                self.error.clear();
                let mut r = self.gallery.removed.take().unwrap();
                r.card.unavailable = false;
                self.recent.insert(r.index.min(self.recent.len()), r.card);
                self.save_recents();
            }
            Err(MoveIssue::Occupied) => {
                self.error = format!(
                    "元の場所に同名の「{}」があります。先にそちらの名前を変えてください。",
                    short(&r.card.name)
                )
            }
            Err(_) => self.error = "ごみ箱から元の場所に戻せません。".into(),
        }
    }
}
