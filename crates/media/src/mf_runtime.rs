use std::{io, sync::OnceLock};
use windows::Win32::{Media::MediaFoundation::*, System::Com::*};

/// このスレッドで Media Foundation を使う間だけ持つ。
pub struct Runtime(());
impl Runtime {
    pub fn new() -> io::Result<Self> {
        // 読み終わりと別の動画の読み始めが重なると、MFShutdown から戻らないことがある。
        // 始めるのは一度だけにして、終了はプロセスに任せる。
        static START: OnceLock<windows::core::Result<()>> = OnceLock::new();
        let started = START.get_or_init(|| unsafe {
            CoIncrementMTAUsage()?;
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
        });
        if let Err(e) = started {
            return Err(io::Error::other(format!("MFStartup {e}")));
        }
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(Self(()))
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
