use super::{Context, Dialog, PathBuf, Studio};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

#[cfg_attr(any(not(windows), test, feature = "replay"), allow(dead_code))]
pub(super) struct Pending {
    name: String,
    deadline: Arc<Instant>,
    result: mpsc::Receiver<bool>,
}

impl Studio {
    pub(super) fn open_elsewhere(&mut self, path: PathBuf, name: String) {
        self.error.clear();
        if self.dialog == Some(Dialog::Open) {
            self.dialog = None;
        }
        #[cfg(all(windows, not(any(test, feature = "replay"))))]
        {
            let deadline = Arc::new(Instant::now() + Duration::from_secs(2));
            let request = Arc::downgrade(&deadline);
            let (tx, result) = mpsc::channel();
            if std::thread::Builder::new()
                .spawn(move || {
                    let ok = win::activate(&path, || {
                        request.upgrade().is_some_and(|end| Instant::now() < *end)
                    });
                    let _ = tx.send(ok);
                })
                .is_ok()
            {
                self.elsewhere = Some(Pending {
                    name,
                    deadline,
                    result,
                });
                return;
            }
        }
        #[cfg(any(not(windows), test, feature = "replay"))]
        let _ = path;
        self.locked(&name);
    }

    pub(super) fn poll_elsewhere(&mut self, ctx: &Context) {
        let Some(pending) = &self.elsewhere else {
            return;
        };
        match pending.result.try_recv() {
            Ok(true) => self.elsewhere = None,
            Err(mpsc::TryRecvError::Empty) if Instant::now() < *pending.deadline => {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
            _ => {
                let pending = self.elsewhere.take().unwrap();
                self.locked(&pending.name);
                ctx.request_repaint();
            }
        }
    }

    fn locked(&mut self, name: &str) {
        self.dialog = Some(Dialog::Open);
        self.error =
            format!("「{name}」は別のウィンドウで開いています。閉じてから開いてください。");
    }
}

#[cfg(all(windows, any(test, not(feature = "replay"))))]
mod win {
    #![cfg_attr(test, allow(dead_code))]
    use std::{
        ffi::OsString,
        os::windows::{
            ffi::OsStringExt,
            io::{FromRawHandle, OwnedHandle},
        },
        path::Path,
    };
    use windows::{
        Win32::{
            Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME, HWND, LPARAM},
            System::{RestartManager::*, Threading::*},
            UI::WindowsAndMessaging::*,
        },
        core::{BOOL, HSTRING, PCWSTR, PWSTR},
    };

    struct Session(u32);
    impl Drop for Session {
        fn drop(&mut self) {
            unsafe {
                let _ = RmEndSession(self.0);
            }
        }
    }

    fn holders(root: &Path) -> Option<Vec<RM_PROCESS_INFO>> {
        let path = std::path::absolute(root.join(".edit.lock")).ok()?;
        let file = HSTRING::from(path.as_os_str());
        let mut key = [0; CCH_RM_SESSION_KEY as usize + 1];
        let mut id = 0;
        unsafe { RmStartSession(&mut id, None, PWSTR(key.as_mut_ptr())) }
            .ok()
            .ok()?;
        let _session = Session(id);
        unsafe { RmRegisterResources(id, Some(&[PCWSTR(file.as_ptr())]), None, None) }
            .ok()
            .ok()?;
        let (mut needed, mut count, mut reasons) = (0, 0, 0);
        let status = unsafe { RmGetList(id, &mut needed, &mut count, None, &mut reasons) };
        if status != ERROR_MORE_DATA {
            return (status == ERROR_SUCCESS).then(Vec::new);
        }
        count = needed;
        let mut list = vec![RM_PROCESS_INFO::default(); count as usize];
        unsafe {
            RmGetList(
                id,
                &mut needed,
                &mut count,
                Some(list.as_mut_ptr()),
                &mut reasons,
            )
        }
        .ok()
        .ok()?;
        list.truncate(count as usize);
        Some(list)
    }

    fn candidate(info: &RM_UNIQUE_PROCESS) -> Option<OwnedHandle> {
        if info.dwProcessId == std::process::id() {
            return None;
        }
        let handle =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, info.dwProcessId) }
                .ok()?;
        let process = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        unsafe { GetProcessTimes(handle, &mut start, &mut exit, &mut kernel, &mut user) }.ok()?;
        if start != info.ProcessStartTime {
            return None;
        }
        let mut size = 32768;
        let mut buf = vec![0u16; size as usize];
        unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut size,
            )
        }
        .ok()?;
        let image = OsString::from_wide(&buf[..size as usize]);
        (Path::new(&image).file_name()? == std::env::current_exe().ok()?.file_name()?)
            .then_some(process)
    }

    fn pid(window: HWND) -> u32 {
        let mut id = 0;
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut id));
        }
        id
    }

    struct Search {
        id: u32,
        found: Option<HWND>,
    }

    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        // EnumWindows は呼び出し中だけ Search を借りる。
        let search = unsafe { &mut *(data.0 as *mut Search) };
        if pid(window) == search.id
            && unsafe { IsWindowVisible(window).as_bool() && GetWindow(window, GW_OWNER).is_err() }
        {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }

    pub(super) fn activate(root: &Path, current: impl Fn() -> bool) -> bool {
        let Some(list) = holders(root) else {
            return false;
        };
        for app in list {
            let Some(_process) = candidate(&app.Process) else {
                continue;
            };
            let mut search = Search {
                id: app.Process.dwProcessId,
                found: None,
            };
            unsafe {
                let _ = EnumWindows(Some(visit), LPARAM((&raw mut search) as isize));
            }
            let Some(window) = search.found else { continue };
            if !current()
                || pid(unsafe { GetForegroundWindow() }) != std::process::id()
                || pid(window) != search.id
                || unsafe { IsHungAppWindow(window) }.as_bool()
            {
                return false;
            }
            unsafe {
                if IsIconic(window).as_bool() {
                    // ShowWindow の戻り値は変更前の可視状態。
                    let _ = ShowWindow(window, SW_RESTORE);
                    if IsIconic(window).as_bool() {
                        return false;
                    }
                }
                return current()
                    && pid(window) == search.id
                    && SetForegroundWindow(window).as_bool();
            }
        }
        false
    }

    #[test]
    fn own_lock_is_not_a_target() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("elsewhere-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock = std::fs::File::create_new(dir.join(".edit.lock")).unwrap();
        lock.try_lock().unwrap();
        let list = holders(&dir).unwrap();
        let own = list
            .iter()
            .find(|p| p.Process.dwProcessId == std::process::id())
            .unwrap();
        assert!(candidate(&own.Process).is_none());
        drop(lock);
        std::fs::remove_file(dir.join(".edit.lock")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
