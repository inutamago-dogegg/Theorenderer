use super::{Doc, compare, folder, local};
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use theo_core::{Addr, Id, Kind, Project, Value, fields};
use theocore::{
    bridge::{self, Call, Error, Lock, Mode, Operation, Owner, Record, Request, Result, Tool},
    state::{Confirmation, RequestStatus},
};
mod picture;
mod read;
mod variants;
use theo_core::Editor;
#[cfg(test)]
mod tests;

pub(crate) fn config() -> PathBuf {
    env::var_os("THEORENDERER_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| folder::native::settings().join("Theorenderer"))
}
const FILE: &str = "connection.json";
#[derive(Serialize, Deserialize)]
struct Ticket {
    project: String,
    key: String,
}

pub(crate) fn command(args: Vec<std::ffi::OsString>) -> i32 {
    let Some(args) = args.iter().map(|a| a.to_str()).collect::<Option<Vec<_>>>() else {
        return 2;
    };
    let mut call: Vec<String> = match args.as_slice() {
        ["mcp"] => vec!["mcp".into()],
        ["cli", "operations"] => return bridge::cli::<Reader>(&["operations".into()]).unwrap_or(2),
        [
            "cli",
            op @ ("inspect_selection" | "read_fields" | "render_preview" | "compare_variants"
            | "create_variant"),
            "--json",
            v,
        ] => vec![op.to_string(), "--json".into(), v.to_string()],
        ["cli", "status", "--request", number] => {
            vec!["status".into(), "--request".into(), number.to_string()]
        }
        ["cli", "render_preview"] => vec!["render_preview".into(), "--json".into(), "{}".into()],
        ["cli", "inspect_selection"] => {
            vec!["inspect_selection".into(), "--json".into(), "{}".into()]
        }
        _ => {
            eprintln!(
                "使い方: theorenderer cli operations / cli inspect_selection / cli <操作> --json <入力> / cli status --request <番号> / mcp"
            );
            return 2;
        }
    };
    let dir = config();
    let Some(path) = dir.to_str() else { return 2 };
    // MCP 起動後も同じ受付を使い、依頼のたびに今の鍵を読む。
    if !dir.is_dir() && fs::create_dir_all(&dir).is_err() {
        eprintln!("設定フォルダーを作れません。書き込み権限を確認してください。");
        return 8;
    }
    call.extend(["--work".into(), path.into()]);
    bridge::cli::<Reader>(&call).unwrap_or(2)
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    whole: bool,
    allow: bool,
    pub(super) arrived: Option<Id>,
    session: Option<Session>,
    notice: String,
}
#[derive(Default)]
struct Connection {
    picture: RefCell<Option<picture::Picture>>,
    drawing: std::sync::Arc<()>,
    records: std::collections::VecDeque<(String, String, Confirmation)>,
    /// 届いた案の分だけ進んだ番号（画面、作品）。絵は変わらないので、base から除く。
    placed: (u64, u64),
}
struct Session {
    connection: Connection,
    cache: RefCell<theo_core::Cache>,
    owner: Option<Owner>,
    lock: Lock,
    file: PathBuf,
    generation: String,
    last: RefCell<Option<String>>,
    /// 保存を待って、受付を後回しにし始めた時刻。
    held: Option<Instant>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.lock.deny();
        let _ = fs::remove_file(&self.file);
        // Owner の終了待ちは描画を止めない。
        if let Some(owner) = self.owner.take() {
            std::thread::spawn(move || drop(owner));
        }
    }
}
fn random() -> std::result::Result<String, &'static str> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|_| "鍵を作れません。端末を再起動してからお試しください。")?;
    Ok(theo_core::digest(&bytes))
}
#[cfg(unix)]
fn private(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}
impl Session {
    fn connect(
        dir: &Path,
        p: &Project,
        ctx: egui::Context,
    ) -> std::result::Result<Self, &'static str> {
        const IO: &str =
            "接続設定を保存できません。設定フォルダーの権限と空き容量を確認してください。";
        fs::create_dir_all(dir).map_err(|_| IO)?;
        let ticket = Ticket {
            project: p.project_id.clone(),
            key: random()?,
        };
        let generation = random()?;
        let lock = Lock::new();
        let owner =
            Owner::acquire_for::<Reader>(dir, Duration::ZERO, Some(lock.clone()), move || {
                ctx.request_repaint()
            })
            .map_err(|e| match e {
                Error::Busy => "ほかの作品で使用中です。そちらを切断してからつないでください。",
                _ => "受付を開けません。設定フォルダーの権限を確認してから再度つないでください。",
            })?;
        let file = dir.join(FILE);
        if let Err(e) = fs::remove_file(&file)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(IO);
        }
        let mut out = private(&file).map_err(|_| IO)?;
        let session = Self {
            connection: Default::default(),
            cache: Default::default(),
            owner: Some(owner),
            lock,
            file,
            generation,
            last: Default::default(),
            held: None,
        };
        let result = serde_json::to_writer(&mut out, &ticket).is_ok() && out.flush().is_ok();
        drop(out);
        if !result {
            return Err(IO);
        }
        session.lock.allow(&ticket.key);
        Ok(session)
    }
}

#[cfg(windows)]
fn private(path: &Path) -> windows::core::Result<fs::File> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::{
        Win32::{
            Foundation::*,
            Security::{Authorization::*, *},
            Storage::FileSystem::*,
            System::Threading::*,
        },
        core::{HSTRING, PWSTR},
    };
    // ファイルを作る時点から継承を止め、実行中の利用者だけを許す。
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let _token = OwnedHandle::from_raw_handle(token.0);
        let mut n = 0;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut n);
        let mut buf = vec![0usize; (n as usize).div_ceil(size_of::<usize>())];
        GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), n, &mut n)?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut sid = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut sid)?;
        let text = sid.to_string();
        let _ = LocalFree(Some(HLOCAL(sid.0.cast())));
        let acl = HSTRING::from(format!("D:P(A;;FA;;;{})", text?));
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&acl, SDDL_REVISION_1, &mut sd, None)?;
        let attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let handle = CreateFileW(
            &HSTRING::from(path.as_os_str()),
            GENERIC_WRITE.0,
            FILE_SHARE_MODE(0),
            Some(&attrs),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        );
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        Ok(fs::File::from_raw_handle(handle?.0))
    }
}

impl Panel {
    pub(super) fn disconnect(&mut self) {
        self.session = None;
        self.allow = false;
        self.notice.clear();
    }
    pub(super) fn connected(&self) -> bool {
        self.session.is_some()
    }
}
pub(super) fn show(d: &mut Doc, ctx: &egui::Context, dir: &Path) {
    let panel = &mut d.outside;
    if !panel.open {
        return;
    }
    let p = d.editor.project();
    let mut open = true;
    let width = (ctx.content_rect().width() - 48.).clamp(100., 360.);
    let window = egui::Window::new("いつものAIソフトをつなぐ")
        .open(&mut open)
        .collapsible(false)
        // 中身の大きさに合わせ、題の帯の幅と下の空きをそろえる。
        .auto_sized()
        // 右端の依頼欄に寄せる。
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(ctx.content_rect().right_top() + egui::vec2(-12., 86.));
    let height = (ctx.content_rect().height() - 150.).max(80.);
    window.show(ctx, |ui| {
        ui.set_width(width);
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                ui.set_width(width);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                if let Some(s) = &panel.session {
                    ui.label(format!("作品　{}", p.name));
                    ui.label(if panel.whole {
                        "範囲　作品全体"
                    } else {
                        "範囲　選んだ物だけ"
                    });
                    ui.label(if panel.allow {
                        "見る、案を置く"
                    } else {
                        "見るだけ"
                    });
                    ui.label(s.last.borrow().as_deref().unwrap_or("まだ読まれていません"));
                    if ui.button("切断").clicked() {
                        panel.disconnect();
                    }
                } else {
                    ui.radio_value(&mut panel.whole, false, "選んだ物だけ");
                    ui.radio_value(&mut panel.whole, true, "作品全体");
                    ui.checkbox(&mut panel.allow, "案を置くことも許す");
                    if super::primary(ui, "この作品をつなぐ").clicked() {
                        match Session::connect(dir, p, ctx.clone()) {
                            Ok(s) => {
                                panel.session = Some(s);
                                panel.notice.clear();
                            }
                            Err(reason) => panel.notice = reason.into(),
                        }
                    }
                }
                ui.separator();
                if ui
                    .button("接続設定をコピー")
                    .on_hover_text(
                        "初回だけ、AIソフトのMCPサーバー設定で、このアプリの欄に貼り付けます。",
                    )
                    .clicked()
                {
                    if let Some(exe) = env::current_exe()
                        .ok()
                        .and_then(|p| p.into_os_string().into_string().ok())
                    {
                        ctx.copy_text(json!({"command":exe,"args":["mcp"]}).to_string());
                        panel.notice = "接続設定をコピーしました。".into();
                    } else {
                        panel.notice =
                            "実行ファイルの場所を取得できません。アプリを起動し直してください。"
                                .into();
                    }
                }

                if !panel.notice.is_empty() {
                    ui.label(&panel.notice);
                }
                if ui.button("閉じる").clicked() {
                    panel.open = false
                }
            });
    });
    panel.open &= open && !ctx.input(|i| i.key_pressed(egui::Key::Escape));
}

struct Reader<'a> {
    cache: &'a RefCell<theo_core::Cache>,
    editor: &'a mut Editor,
    connection: &'a mut Connection,
    allow: bool,
    busy: Option<&'static str>,
    arrived: Option<Id>,
    selected: Vec<Id>,
    whole: bool,
    generation: &'a str,
    revision: u64,
    last: &'a RefCell<Option<String>>,
}
// 状態欄は暗いので、白い文字には暗い地を付ける。
pub(super) fn status(text: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(text).color(super::WHITE))
        .fill(egui::Color32::from_gray(76))
}
pub(super) fn arrival(d: &mut Doc, ui: &mut egui::Ui) {
    if let Some(id) = d.outside.arrived {
        if d.editor.project().variant(id).is_err() {
            d.outside.arrived = None;
        } else if ui.add(status("外部から案が届きました　見る")).clicked() {
            d.outside.arrived = None;
            d.state.compare.open_variant(id);
            d.visit("compare");
        }
    }
}
// 保存はたいていすぐ終わる。相手が受付を待つのは5秒なので、3秒までは断らずに待たせる。
const HOLD: Duration = Duration::from_secs(3);
fn hold(since: &mut Option<Instant>, saving: bool, now: Instant) -> bool {
    if !saving {
        *since = None;
        return false;
    }
    now.duration_since(*since.get_or_insert(now)) < HOLD
}
pub(super) fn poll(d: &mut Doc, ctx: &egui::Context, ime: bool) {
    if !d.outside.connected() {
        return;
    }
    let saving = d.saving() || d.waiting();
    if let Some(s) = &mut d.outside.session
        && hold(&mut s.held, saving, Instant::now())
    {
        ctx.request_repaint_after(Duration::from_millis(30));
        return;
    }
    let busy = if saving {
        Some("保存中です。数秒待ち、同じ内容をもう一度送ってください。")
    } else if ime
        || d.painting
        || d.previewing()
        || d.state.owner.is_some()
        || d.state.compare.dragging()
        || ctx.input(|i| {
            i.pointer.any_down() || i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)))
        })
    {
        Some("描いている途中です。手が止まってから、同じ内容をもう一度送ってください。")
    } else {
        None
    };
    let selected = if d.screen_id() == "references"
        || (d.screen_id() == "scene" && d.state.selection.is_empty())
    {
        vec![]
    } else {
        d.selection()
    };
    let Some(s) = &mut d.outside.session else {
        return;
    };
    let mut reader = Reader {
        cache: &s.cache,
        editor: &mut d.editor,
        connection: &mut s.connection,
        allow: d.outside.allow,
        busy,
        arrived: None,
        selected,
        whole: d.outside.whole,
        generation: &s.generation,
        revision: d.revision,
        last: &s.last,
    };
    reader.invalidate_picture();
    if s.owner.as_ref().unwrap().poll(&mut reader, Duration::ZERO) {
        ctx.request_repaint()
    }
    if let Some(id) = reader.arrived {
        d.outside.arrived = Some(id);
        d.changed();
    }
}
impl Tool for Reader<'_> {
    const APP_ONLY: bool = true;
    const LOCKED: bool = true;
    fn key() -> Option<String> {
        let ticket: Ticket =
            serde_json::from_reader(fs::File::open(config().join(FILE)).ok()?).ok()?;
        (!ticket.project.is_empty()).then_some(ticket.key)
    }
    fn operations() -> Vec<Operation> {
        read::operations()
    }
    fn message(error: &Error) -> String {
        match error {
            // 作品を開いていても、つないでいなければここへ来る。
            Error::AppRequired => {
                "アプリで作品を開き、「いつものAIソフトをつなぐ」でつないでください"
            }
            Error::Invalid { .. } => "入力を確認してください",
            Error::Unknown { .. } => "操作がありません",
            Error::Stale { .. } => "作品が変更されています",
            Error::Reused => "操作番号が使われています",
            Error::Missing => "作品がありません",
            Error::Busy => "使用中です",
            Error::Denied => "許可されていません",
            Error::Unsupported => "この反映方法は使えません",
            Error::Tool { message, .. } => message,
            Error::Disconnected => "接続が切れました",
            Error::Timeout => "応答がありません",
            Error::Pending { .. } => "変更の結果を操作番号で確認してください",
            Error::Failed { reason, .. } => return Self::message(reason),
        }
        .into()
    }
    fn open(_: &Path) -> Result<Self> {
        Err(Error::AppRequired)
    }
    fn policy(&self, r: &Request) -> Result<Mode> {
        match r {
            Request::Change { calls, request, .. }
                if !self.allow || calls.len() != 1 || request.len() > 256 =>
            {
                Err(Error::Denied)
            }
            _ => Ok(Mode::Diff),
        }
    }
    fn read(&self, c: &Call) -> Result<Json> {
        match c.name.as_str() {
            "render_preview" => self.picture(&c.input),
            "compare_variants" => self.compare(&c.input),
            _ => self.answer(c),
        }
    }
    fn status(&mut self, id: &str, _: Option<u64>) -> Result<RequestStatus> {
        Ok(self
            .connection
            .records
            .iter()
            .find(|r| r.0 == id)
            .map_or(RequestStatus::Unknown, |r| {
                RequestStatus::Confirmed(r.2.clone())
            }))
    }
    fn previous(&mut self, id: &str, body: &str) -> Result<Option<Confirmation>> {
        match self.connection.records.iter().find(|r| r.0 == id) {
            Some(r) if r.1 != body => Err(Error::Reused),
            Some(r) => Ok(Some(r.2.clone())),
            None => Ok(None),
        }
    }
    fn check(&self, base: &str) -> Result<()> {
        let current = self.base();
        if current != base {
            return Err(Error::Stale {
                current,
                changed: None,
            });
        }
        Ok(())
    }
    type Draft = Option<theo_assist::Proposal>;
    fn draft(&self) -> Result<Self::Draft> {
        if !self.allow {
            return Err(Error::Denied);
        }
        if let Some(message) = self.busy {
            return Err(problem("busy", message));
        }
        Ok(None)
    }
    fn stage(&self, draft: &mut Self::Draft, c: &Call) -> Result<()> {
        if draft.is_some() || c.name != "create_variant" {
            return Err(Error::Denied);
        }
        *draft = Some(self.proposal(&c.input)?);
        Ok(())
    }
    fn preview(&self, draft: &Self::Draft, _: Mode) -> Result<Json> {
        let id = draft.as_ref().ok_or(Error::Denied)?.0.id;
        Ok(json!({"variant":id,"base":self.base(),"status":"確認待ち"}))
    }
    fn commit(&mut self, draft: Self::Draft, _: Mode, r: Record) -> Result<Confirmation> {
        let (meta, batch, grant) = draft.ok_or(Error::Denied)?;
        let id = meta.id;
        let before = self.editor.project().revision;
        self.editor
            .propose(meta, batch, &grant)
            .map_err(|e| problem("proposal", e))?;
        self.arrived = Some(id);
        self.revision += 1;
        let placed = &mut self.connection.placed;
        placed.0 += 1;
        placed.1 += self.editor.project().revision - before;
        self.invalidate_picture();
        let reply = Confirmation {
            stamp: self.base(),
            result: r.result,
        };
        let records = &mut self.connection.records;
        if records.len() >= 128 {
            records.pop_front();
        }
        records.push_back((r.id, r.body, reply.clone()));
        Ok(reply)
    }
}
fn problem(code: &str, message: &str) -> Error {
    Error::Tool {
        code: code.into(),
        message: message.into(),
    }
}
fn invalid() -> Error {
    Error::Invalid {
        field: "input".into(),
    }
}
impl Reader<'_> {
    fn stage_id(&self) -> Id {
        let p = self.editor.project();
        self.selected
            .first()
            .and_then(|&i| p.stage_of(i).ok().flatten())
            .unwrap_or_else(|| p.selected_stage())
    }
    fn base(&self) -> String {
        let p = self.editor.project();
        let placed = self.connection.placed;
        theo_core::digest(
            &serde_json::to_vec(&(
                self.generation,
                self.revision.wrapping_sub(placed.0),
                p.revision.wrapping_sub(placed.1),
                self.stage_id(),
                p.workspace.time,
                &self.selected,
                self.whole,
            ))
            .unwrap(),
        )
    }
}
