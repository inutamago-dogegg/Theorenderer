use super::*;
use std::sync::mpsc;
#[derive(Clone, Copy)]
pub(super) enum Purpose {
    Open,
    Create,
    Copy,
}
type Answer = Result<Option<PathBuf>, String>;
#[derive(Default)]
pub(super) struct Picker {
    pending: Option<(Purpose, mpsc::Receiver<Answer>)>,
    #[cfg(test)]
    pub answers: std::collections::VecDeque<Option<PathBuf>>,
}
impl Picker {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn start(&mut self, kind: Purpose, _initial: PathBuf) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some((kind, rx));
        #[cfg(test)]
        tx.send(Ok(self.answers.pop_front().expect("試験の選択結果")))
            .unwrap();
        #[cfg(not(test))]
        std::thread::spawn(move || {
            let _ = tx.send(
                native::choose(_initial)
                    .map_err(|_| "フォルダ選択画面を開けません。もう一度試してください。".into()),
            );
        });
    }
    pub fn poll(&mut self) -> Option<(Purpose, Answer)> {
        let (kind, rx) = self.pending.as_ref()?;
        let answer = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("フォルダ選択画面を開けません。もう一度試してください。".into()),
        };
        let kind = *kind;
        self.pending = None;
        Some((kind, answer))
    }
}
#[cfg(unix)]
pub(super) mod native {
    use super::*;
    pub fn settings() -> PathBuf {
        dirs::config_dir().expect("Home directory unavailable")
    }
    pub fn documents() -> Option<PathBuf> {
        dirs::document_dir()
    }
    #[cfg(not(test))]
    pub fn choose(initial: PathBuf) -> Result<Option<PathBuf>, ()> {
        Ok(rfd::FileDialog::new().set_directory(initial).pick_folder())
    }
}
#[cfg(windows)]
pub(super) mod native {
    pub fn settings() -> PathBuf {
        unsafe {
            SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None)
                .ok()
                .map(|p| take(p))
        }
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()).join("AppData/Local")
        })
    }
    use super::*;
    use windows::{
        Win32::{System::Com::*, UI::Shell::*},
        core::PWSTR,
    };
    // Shell が確保したパスはコピーした直後に解放する。
    unsafe fn take(p: PWSTR) -> PathBuf {
        unsafe {
            let path = PathBuf::from(
                <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(p.as_wide()),
            );
            CoTaskMemFree(Some(p.0.cast()));
            path
        }
    }
    pub fn documents() -> Option<PathBuf> {
        unsafe {
            SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None)
                .ok()
                .map(|p| take(p))
        }
    }
    #[cfg(not(test))]
    pub fn choose(initial: PathBuf) -> windows::core::Result<Option<PathBuf>> {
        // ダイアログと関連する COM オブジェクトを同じ STA 内で破棄する。
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = (|| {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                dialog.SetOptions(
                    dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR,
                )?;
                if let Some(dir) = initial.ancestors().find(|p| p.is_dir()) {
                    let item: IShellItem = SHCreateItemFromParsingName(
                        &windows::core::HSTRING::from(dir.as_os_str()),
                        None,
                    )?;
                    dialog.SetFolder(&item)?;
                }
                if let Err(e) = dialog.Show(None) {
                    if e.code() == windows::Win32::Foundation::ERROR_CANCELLED.to_hresult() {
                        return Ok(None);
                    }
                    return Err(e);
                }
                Ok(Some(take(
                    dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
                )))
            })();
            CoUninitialize();
            result
        }
    }
}
