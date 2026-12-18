//! Ties a child process and all its descendants together, so killing it kills everything.
//!
//! yt-dlp.exe is a launcher that starts a second yt-dlp process (and ffmpeg, and Deno):
//! killing only the launcher would leave the real download running in the background.

#[cfg(windows)]
mod imp {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject,
    };

    /// A Windows Job Object. Dropping it (or ytools crashing) kills every process inside.
    pub struct ProcessTree(OwnedHandle);

    impl ProcessTree {
        pub fn attach(child: &tokio::process::Child) -> std::io::Result<Self> {
            let process = child.raw_handle().ok_or_else(|| std::io::Error::other("process already finished"))?;
            // SAFETY: plain Win32 calls; every handle is valid for the duration of the call and the
            // job handle is owned by `OwnedHandle` from the moment it is created.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let job = OwnedHandle::from_raw_handle(job);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
                let info = (&raw const info).cast();
                if SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, info, size) == 0
                    || AssignProcessToJobObject(job.as_raw_handle(), process) == 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(Self(job))
            }
        }

        pub fn kill(&self) {
            // SAFETY: the job handle is valid while `self` is alive.
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
        }
    }
}

#[cfg(unix)]
mod imp {
    /// The process group led by the child (see `process::command`). Dropping it kills every
    /// process still in the group; unlike on Windows, a crash of ytools does not.
    pub struct ProcessTree(libc::pid_t);

    impl ProcessTree {
        pub fn attach(child: &tokio::process::Child) -> std::io::Result<Self> {
            let pid = child.id().ok_or_else(|| std::io::Error::other("process already finished"))?;
            Ok(Self(pid as libc::pid_t))
        }

        pub fn kill(&self) {
            // SAFETY: plain syscall without pointers; an empty group is just an ESRCH error.
            unsafe { libc::killpg(self.0, libc::SIGKILL) };
        }
    }

    impl Drop for ProcessTree {
        fn drop(&mut self) {
            self.kill();
        }
    }
}

pub use imp::ProcessTree;
