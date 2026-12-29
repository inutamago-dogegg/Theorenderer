use super::*;
use doc::Tab;

#[derive(PartialEq, Debug, Clone, Copy)]
pub enum Kind {
    Glb,
    Image,
    Video,
    Song,
    Folder,
    Text,
}
#[cfg_attr(not(test), allow(dead_code))]
pub enum Input {
    Asset(theo_core::Id),
    File(PathBuf),
    Image(Arc<ColorImage>),
    Text(String),
}
pub(super) fn is_svg(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("svg"))
}
pub(super) fn is_psd(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("psd") || s.eq_ignore_ascii_case("psb"))
}
impl Input {
    pub fn kind(&self) -> Option<Kind> {
        Some(match self {
            Self::Asset(_) => return None,
            Self::Image(_) => Kind::Image,
            Self::Text(_) => Kind::Text,
            Self::File(p) if p.is_dir() => Kind::Folder,
            Self::File(p) => match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
                "glb" => Kind::Glb,
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "exr" | "tiff" | "tif"
                | "avif" | "psd" | "psb" | "svg" => Kind::Image,
                "mp4" | "webm" | "mov" | "avi" | "mkv" | "m4v" => Kind::Video,
                "wav" | "mp3" | "flac" | "ogg" | "opus" | "m4a" => Kind::Song,
                "txt" => Kind::Text,
                _ => return None,
            },
        })
    }
}
pub(super) fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
/// 取り込めないファイルの名前と、読めない理由と、次にできること。
pub(super) fn refused(
    path: &std::path::Path,
    kind: Option<Kind>,
    e: Option<&std::io::Error>,
) -> String {
    use std::io::ErrorKind::*;
    let name = file_name(path);
    match e.map(std::io::Error::kind) {
        Some(NotFound) => {
            return format!("「{name}」が見つかりません。ファイルの場所を確認してください。");
        }
        Some(PermissionDenied) => {
            return format!("「{name}」を開く許可がありません。ファイルの権限を確認してください。");
        }
        Some(StorageFull) => {
            return format!(
                "空き容量が足りず、「{name}」を取り込めません。空きを増やしてください。"
            );
        }
        _ => {}
    }
    let next = match kind {
        Some(Kind::Image) => "PNGかJPEGで保存し直してください。",
        Some(Kind::Video) => "MP4(H.264)に変換してください。",
        Some(Kind::Song) => "WAVかMP3に変換してください。",
        Some(Kind::Folder) => {
            return format!("フォルダ「{name}」を取り込めません。中の画像か動画を選んでください。");
        }
        _ => {
            return format!(
                "「{name}」は開けない形式です。画像、動画、曲、立体(GLB)を選んでください。"
            );
        }
    };
    format!("「{name}」の中身を読めません。{next}")
}
#[derive(PartialEq)]
pub enum Target {
    Screen(&'static str),
    Pane(Tab),
}
pub type Receive = fn(&mut Doc, Input, Pos2);
pub struct Receiver {
    pub target: Target,
    pub kind: Kind,
    pub run: Receive,
}
impl Registry {
    pub fn route(&self, d: &mut Doc, target: &Target, item: Input, pos: Pos2) -> bool {
        if let Input::File(path) = &item
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("hdr"))
            && matches!(target, Target::Screen("canvas" | "scene"))
        {
            scene::drop_environment(d, path.clone());
            return true;
        }
        if let Input::File(path) = &item
            && (is_psd(path) || is_svg(path))
            && *target != Target::Screen("canvas")
        {
            return false;
        }
        let kind = item.kind();
        let drawn = matches!(target, Target::Screen("canvas" | "scene"));
        if let Input::File(path) = &item
            && kind.is_none()
            && (drawn || *target == Target::Pane(references::tab()))
        {
            d.error = refused(path, None, None);
            return true;
        }
        if kind == Some(Kind::Song) || kind == Some(Kind::Video) && drawn {
            // 描いている絵を隠さず、右の欄で聴いたり見たりできるようにする。
            if *target != Target::Screen("references") {
                d.state.references.open_beside();
            }
            references::receive_song(d, item, pos);
            return true;
        }
        if let Some(r) = self
            .receivers
            .iter()
            .find(|r| &r.target == target && Some(r.kind) == kind)
        {
            if *target == Target::Pane(references::tab()) || *target == Target::Screen("references")
            {
                (r.run)(d, item, pos);
                return true;
            }
            match (item, r.kind) {
                (Input::File(path), Kind::Video) => d.import_file(path, "video", r.run, pos),
                (input, _) => (r.run)(d, input, pos),
            }
            true
        } else {
            false
        }
    }
}
impl Doc {
    pub(super) fn receive(&mut self, ui: &mut Ui, t: &Tab) {
        if REG.receivers.is_empty()
            || !ui.is_enabled()
            || self.composing
            || Popup::is_any_open(ui.ctx())
            || self.export.open
            || self.state.compare.ask.open
            || self.state.drawing.window_open()
            || self.state.nodes.searching()
        {
            return;
        }
        let target = if *t == Tab::Canvas {
            Target::Screen(self.screen_id())
        } else {
            Target::Pane(t.clone())
        };
        let rect = ui.max_rect().intersect(ui.clip_rect());
        let pos = ui.input(|i| i.pointer.latest_pos());
        if pos.is_none_or(|p| !rect.contains(p)) && !(pos.is_none() && *t == Tab::Canvas) {
            return;
        }
        let pos = pos.unwrap_or(rect.center());
        let files = ui.input(|i| i.raw.dropped_files.clone());
        if target == Target::Screen("canvas")
            && !files.is_empty()
            && self.drop_sequence(files.iter().map(|f| f.path().to_owned()).collect())
        {
            ui.input_mut(|i| i.raw.dropped_files.clear());
            return;
        }
        let mut handled = vec![];
        for f in files {
            let p = f.path().to_owned();
            if REG.route(self, &target, Input::File(p.clone()), pos) {
                handled.push(p)
            }
        }
        if !handled.is_empty() {
            ui.input_mut(|i| {
                i.raw
                    .dropped_files
                    .retain(|f| !handled.iter().any(|p| p == f.path()))
            })
        }
        if ui
            .memory(|m| m.focused())
            .is_some_and(|id| egui_text_focused(ui.ctx(), id))
        {
            return;
        }
        let pastes = ui.input(|i| {
            i.events
                .iter()
                .enumerate()
                .filter_map(|(n, e)| {
                    Some((
                        n,
                        match e {
                            Event::Paste(s) => Input::Text(s.clone()),
                            Event::PasteImage(img) => Input::Image(img.clone()),
                            _ => return None,
                        },
                    ))
                })
                .collect::<Vec<_>>()
        });
        for (n, item) in pastes.into_iter().rev() {
            if REG.route(self, &target, item, pos) {
                ui.input_mut(|i| i.events.remove(n));
            }
        }
    }
}

// egui の標準の貼り付けはファイル一覧を読み取らない。
pub fn native_shortcuts() -> bool {
    !REG.receivers.iter().any(|r| r.kind != Kind::Text)
}
pub fn clipboard(
    ctx: &Context,
    input: &mut RawInput,
    work: bool,
    bindings: &bindings::Bindings,
    doc: Option<&Doc>,
) {
    if native_shortcuts() {
        return;
    }
    let text = ctx
        .memory(|m| m.focused())
        .is_some_and(|id| egui_text_focused(ctx, id));
    let scopes = doc.map(|d| d.scopes(ctx)).unwrap_or_default();
    let files = &mut input.dropped_files;
    input.events.retain_mut(|e| {
        let editing = if text {
            bindings::Bindings::editing_clipboard(e)
        } else {
            None
        };
        let bound = bindings.find(e, &scopes, text, false);
        let Event::Key {
            key,
            pressed: true,
            modifiers: m,
            ..
        } = e
        else {
            return true;
        };
        let win = cfg!(windows);
        // 文字欄はOSの編集キーを使い、作品内のコピーと貼り付けは操作表に任せる。
        if work
            && !text
            && (bound == Some("copy")
                || bound == Some("paste")
                    && (scopes.contains(&"graph") || scopes.contains(&"clipboard")))
        {
            return true;
        }
        if *key == Key::Copy || editing == Some("copy") || win && m.ctrl && *key == Key::Insert {
            *e = Event::Copy
        } else if *key == Key::Cut
            || editing == Some("cut")
            || win && m.shift && *key == Key::Delete
        {
            *e = Event::Cut
        } else if *key == Key::Paste
            || editing == Some("paste")
            || work && !text && bound == Some("paste")
            || win && m.shift && *key == Key::Insert
        {
            if !work && !text {
                return false;
            }
            if work
                && !text
                && let Ok(paths) = arboard::Clipboard::new().and_then(|mut c| c.get().file_list())
                && !paths.is_empty()
            {
                files.extend(
                    paths
                        .into_iter()
                        .map(|p| Arc::new(Pasted(p)) as Arc<dyn DroppedFile + Send + Sync>),
                )
            } else {
                ctx.send_viewport_cmd(ViewportCommand::RequestPaste)
            }
            return false;
        }
        true
    });
}

#[derive(Debug)]
pub(super) struct Pasted(pub(super) PathBuf);
impl DroppedFile for Pasted {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}
