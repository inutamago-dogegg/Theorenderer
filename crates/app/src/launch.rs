use std::{io, path::Path};

#[cfg(any(test, feature = "replay"))]
pub(crate) fn launch(path: &Path, _: &'static str) -> io::Result<()> {
    assert!(path.is_file());
    Ok(())
}
#[cfg(all(not(any(test, feature = "replay")), windows))]
pub(crate) fn launch(path: &Path, failure: &'static str) -> io::Result<()> {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, PCWSTR, w},
    };
    let file = HSTRING::from(path.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(io::Error::other(failure))
    }
}
#[cfg(all(not(any(test, feature = "replay")), unix))]
pub(crate) fn launch(path: &Path, failure: &'static str) -> io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    if std::process::Command::new(program)
        .arg(path)
        .status()?
        .success()
    {
        Ok(())
    } else {
        Err(io::Error::other(failure))
    }
}
