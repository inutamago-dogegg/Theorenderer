use std::{
    io,
    process::{Child, Command},
};
#[cfg(unix)]
pub struct Tree(i32);
#[cfg(unix)]
impl Tree {
    pub fn spawn(cmd: &mut Command) -> io::Result<(Self, Child)> {
        use std::os::unix::process::CommandExt;
        let child = cmd.process_group(0).spawn()?;
        Ok((Self(child.id() as i32), child))
    }
}
#[cfg(unix)]
impl Drop for Tree {
    fn drop(&mut self) {
        // Only the private process group created above.
        unsafe {
            libc::kill(-self.0, libc::SIGKILL);
        }
    }
}
#[cfg(windows)]
pub use win::Tree;
#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        mem::{size_of_val, zeroed},
        os::windows::{io::AsRawHandle, process::CommandExt},
        ptr::null,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            JobObjects::*,
            Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED},
        },
    };
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(process: HANDLE) -> i32;
    }
    pub struct Tree(HANDLE);
    impl Tree {
        pub fn spawn(cmd: &mut Command) -> io::Result<(Self, Child)> {
            // Assign before any child code runs, so a fast grandchild cannot escape.
            unsafe {
                let h = CreateJobObjectW(null(), null());
                if h.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let job = Self(h);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of_val(&info) as u32,
                ) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                let mut child = cmd
                    .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
                    .spawn()?;
                let process = child.as_raw_handle();
                if AssignProcessToJobObject(h, process) == 0 || NtResumeProcess(process) < 0 {
                    let err = io::Error::last_os_error();
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(err);
                }
                Ok((job, child))
            }
        }
    }
    impl Drop for Tree {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
