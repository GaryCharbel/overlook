//! A Windows job object that ends a command's whole process tree.
//!
//! git and gh can start processes of their own (gh starts git, git can start
//! helpers). Killing only the direct child on a timeout would leave those
//! running, holding the output pipes open. Every command is put in its own
//! job with "kill on close": terminating the job, or dropping it when the
//! command is done, ends every process still in it.

use std::os::windows::io::AsRawHandle;
use std::process::Child;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};

pub struct Job(HANDLE);

// The handle is only used through the kernel calls below, which are safe to
// make from any thread.
unsafe impl Send for Job {}

impl Job {
    /// Creates a kill-on-close job and puts `child` in it. Returns `None` if
    /// Windows refuses (the command still runs; only the tree cleanup is
    /// lost, and the direct child is still killed on timeout).
    pub fn for_child(child: &Child) -> Option<Job> {
        // SAFETY: plain Win32 calls with valid arguments; the handle is owned
        // by the returned Job and closed exactly once in Drop.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return None;
            }
            let job = Job(handle);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if set == 0 {
                return None;
            }
            if AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0 {
                return None;
            }
            Some(job)
        }
    }

    /// Ends every process in the job now.
    pub fn terminate(&self) {
        // SAFETY: the handle is valid until Drop.
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: closed exactly once. Kill-on-close ends anything left.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
