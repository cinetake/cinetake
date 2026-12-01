//! Windows-only owned process containment.
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};

pub(super) struct Job(OwnedHandle);

impl Job {
    /// Create/configure before spawn. Null security attributes make the handle
    /// non-inheritable; the child must not retain the parent's kill authority.
    pub(super) fn new() -> io::Result<Self> {
        // SAFETY: Both optional pointers are null; the returned unique handle is
        // checked and immediately owned. No global/named Job is opened.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: CreateJobObjectW returned one unique, non-null owned handle.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The structure has the exact Windows ABI layout and lifetime
        // for this synchronous call; Job still owns a valid handle.
        let success = unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Call immediately after the parent installs its ordinary Child guard,
    /// before pipe setup or readiness. Assignment refusal is fatal; callers
    /// must kill/wait using that guard and must not fall back to an unowned run.
    pub(super) fn assign(&self, child: &Child) -> io::Result<()> {
        // SAFETY: Both handles remain owned/alive throughout this call. Only the
        // Child just spawned for this request is assigned, never a queried PID.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
