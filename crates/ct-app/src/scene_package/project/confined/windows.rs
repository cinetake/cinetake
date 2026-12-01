//! The launcher of the confined process on Windows.
//!
//! - An AppContainer without capabilities: no network, no user files. Its name is
//!   new for every run, so two runs cannot read each other's directories. Windows
//!   starts no process in a container that has no profile (error 2, "file not
//!   found", from any ordinary program), so a profile is registered for the
//!   instant of the start and removed again before the process runs its first
//!   instruction: nothing of a run stays registered. What a launcher that died in
//!   that instant left is removed at the start of the next run.
//! - Access rules on two directories this application created: the staged package
//!   may be read by that SID, the copies directory read and written. They are taken
//!   back when the process has ended.
//! - A job: the process dies with the launcher, may not start another process, and
//!   has a memory limit, whose refusals the job reports to the launcher. The
//!   launcher enforces the time limit and cancellation.
//! - The child inherits exactly three handles: its request, its answer, and the
//!   null device for its standard output.
//! - The copies the process wrote carry its low integrity label, as every file an
//!   AppContainer process creates. The label is taken off when the process has
//!   answered, so that the editor's media are no easier to change than any other
//!   file the editor wrote. Changing a label takes the right to write the owner of
//!   a file, which a folder often does not give the people who may change what is
//!   in it (outside a user's own folders "modify" is the usual grant). So for the
//!   length of a run the user has that one right on the copies directory, by a
//!   rule of the run like the container's: the editor created the directory and
//!   owns it, so it may give the rule whatever the folder above grants. Both rules
//!   are taken back, in the directory and in every copy, before a copy leaves it.
//! - The disk: the volume of the copies must have room before the process starts,
//!   and while it runs the launcher ends the job when the free space falls under
//!   its floor or the copies grow past what the declared media allow.
//!
//! Every refusal by Windows is an error of the check (SBX-001). Nothing here starts
//! the process any other way.

use super::{Limits, MESSAGE_LIMIT, RESULT_HANDLE, Runtime, refusal};
use crate::scene_package::project::{Issue, Report};
use std::{
    ffi::{OsStr, OsString, c_void},
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_SUCCESS, FILETIME, HANDLE, HANDLE_FLAG_INHERIT,
        INVALID_HANDLE_VALUE, LocalFree, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    Security::{
        ACL, ACL_REVISION,
        Authorization::{
            EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE,
            REVOKE_ACCESS, SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID,
            TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
        },
        CopySid, CreateWellKnownSid, DACL_SECURITY_INFORMATION, FreeSid, GetLengthSid,
        GetTokenInformation, InitializeAcl,
        Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile},
        LABEL_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES,
        SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY, TOKEN_USER, TokenUser,
        WinBuiltinAnyPackageSid,
    },
    Storage::FileSystem::{
        DELETE, FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        GetDiskFreeSpaceExW, WRITE_OWNER,
    },
    System::{
        IO::{CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED},
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
            JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_JOB_MEMORY,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectAssociateCompletionPortInformation,
            JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
            TerminateJobObject,
        },
        Pipes::CreatePipe,
        SystemServices::JOB_OBJECT_MSG_JOB_MEMORY_LIMIT,
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
            DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
            GetExitCodeProcess, GetProcessTimes, InitializeProcThreadAttributeList, OpenProcess,
            OpenProcessToken, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION,
            PROCESS_QUERY_LIMITED_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW,
            TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
};

/// What the confined process may do with the staged package: read it.
const READ: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
/// What it may do with the copies directory: also create, write and remove files.
const WRITE: u32 = READ | FILE_GENERIC_WRITE | DELETE | FILE_DELETE_CHILD;
/// What the user needs on a copy beyond what the folder gives, to take its label
/// off: nothing else of a file's security can be changed with it but its owner.
const RELABEL: u32 = WRITE_OWNER;

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn refused(what: &str, error: io::Error) -> Report {
    // The error is in the words of Windows, which are the person's language.
    let said = Issue::error("SBX-001", "", format!("{what}: {error}")).with([error.to_string()]);
    Report::blocked(said)
}

/// A security identifier Windows allocated for this process to free.
pub(super) struct Sid(PSID);

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: the SID came from CreateAppContainerProfile, which documents
        // FreeSid as its release.
        unsafe { FreeSid(self.0) };
    }
}

/// The registration of an AppContainer under a name of this run. It is removed as
/// soon as the process exists, and at the latest when the run ends.
struct Profile {
    name: Vec<u16>,
    registered: bool,
}

impl Profile {
    /// Registers a container without capabilities and returns its identity.
    fn create(name: &str) -> io::Result<(Self, Sid)> {
        let name = wide(OsStr::new(name));
        let display = wide(OsStr::new("Cinetake media check"));
        let description = wide(OsStr::new(
            "Reads the media of a Scene Package without the network and without the user's files.",
        ));
        let mut sid: PSID = std::ptr::null_mut();
        // SAFETY: three terminated UTF-16 strings, no capabilities, a valid out
        // pointer whose SID is owned immediately.
        let result = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                display.as_ptr(),
                description.as_ptr(),
                std::ptr::null(),
                0,
                &mut sid,
            )
        };
        if result < 0 || sid.is_null() {
            return Err(io::Error::from_raw_os_error(result));
        }
        Ok((
            Self {
                name,
                registered: true,
            },
            Sid(sid),
        ))
    }
    fn remove(&mut self) -> io::Result<()> {
        if self.registered {
            // SAFETY: a terminated UTF-16 string.
            let result = unsafe { DeleteAppContainerProfile(self.name.as_ptr()) };
            if result < 0 {
                return Err(io::Error::from_raw_os_error(result));
            }
            self.registered = false;
        }
        Ok(())
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

/// The user this process runs as, in a caller-owned buffer.
fn user() -> io::Result<Vec<u8>> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle of this process and a valid out pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle was just opened and is owned from here.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // A TOKEN_USER and the SID it points to; u64 keeps the structure aligned.
    let mut buffer = [0u64; 16];
    let mut needed = 0u32;
    // SAFETY: the buffer is writable for the stated number of bytes.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            &mut needed,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: Windows wrote a TOKEN_USER at the start of the buffer, whose SID lies
    // inside the same buffer and is copied out of it before the buffer goes.
    unsafe {
        let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let mut copy = vec![0u8; GetLengthSid(sid) as usize];
        if CopySid(copy.len() as u32, copy.as_mut_ptr().cast(), sid) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(copy)
    }
}

/// The access rules of one run, on directories this application created. They are
/// taken back when the run is over, however it ends: in the directory, and with
/// that in everything the directory holds.
struct Rules<'a>(Vec<(PSID, &'a Path)>);

impl<'a> Rules<'a> {
    fn grant(&mut self, directory: &'a Path, sid: PSID, access: u32) -> io::Result<()> {
        rule(directory, sid, Some(access))?;
        self.0.push((sid, directory));
        Ok(())
    }
    /// Takes every rule back, the last one first, and says whether all went.
    fn take_back(&mut self) -> io::Result<()> {
        let mut result = Ok(());
        while let Some((sid, directory)) = self.0.pop() {
            if let Err(error) = rule(directory, sid, None)
                && result.is_ok()
            {
                result = Err(error);
            }
        }
        result
    }
}

impl Drop for Rules<'_> {
    fn drop(&mut self) {
        let _ = self.take_back();
    }
}

/// The group every AppContainer process belongs to, in a caller-owned buffer.
pub(super) fn every_container() -> io::Result<Vec<u8>> {
    let mut sid = vec![0u8; 68]; // SECURITY_MAX_SID_SIZE
    let mut size = sid.len() as u32;
    // SAFETY: the buffer is writable for `size` bytes.
    let done = unsafe {
        CreateWellKnownSid(
            WinBuiltinAnyPackageSid,
            std::ptr::null_mut(),
            sid.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(sid)
}

/// Adds or takes back one inherited access rule for `sid` on a directory this
/// application created. Every other rule of the directory stays as it is.
pub(super) fn rule(directory: &Path, sid: PSID, access: Option<u32>) -> io::Result<()> {
    let name = wide(directory.as_os_str());
    let mut current: *mut ACL = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: valid out pointers; the descriptor is released below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut current,
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: access.unwrap_or(0),
        grfAccessMode: if access.is_some() {
            GRANT_ACCESS
        } else {
            REVOKE_ACCESS
        },
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.cast(),
        },
    };
    let mut merged: *mut ACL = std::ptr::null_mut();
    // SAFETY: one entry, the directory's current list, and an out pointer whose
    // result is released below. The SID outlives both calls.
    let status = unsafe {
        let mut status = SetEntriesInAclW(1, &entry, current, &mut merged);
        if status == ERROR_SUCCESS {
            status = SetNamedSecurityInfoW(
                name.as_ptr().cast_mut(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                merged,
                std::ptr::null_mut(),
            );
        }
        LocalFree(merged.cast());
        LocalFree(descriptor);
        status
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

/// One end of a pipe the child inherits and the end the launcher keeps.
fn pipe(child_reads: bool) -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: valid out pointers; both handles are owned immediately.
    if unsafe {
        CreatePipe(
            &mut read,
            &mut write,
            std::ptr::null::<SECURITY_ATTRIBUTES>(),
            0,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreatePipe returned two unique handles.
    let (read, write) = unsafe {
        (
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        )
    };
    let (theirs, ours) = if child_reads {
        (read, write)
    } else {
        (write, read)
    };
    inheritable(&theirs)?;
    Ok((theirs, ours))
}

fn inheritable(handle: &impl AsRawHandle) -> io::Result<()> {
    // SAFETY: the handle is owned by the caller for the duration of the call.
    if unsafe {
        SetHandleInformation(
            handle.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A job that ends its process with the launcher, allows no second process, and
/// bounds committed memory. Its messages arrive at a port of its own.
struct Job(OwnedHandle, OwnedHandle);

impl Job {
    fn new(memory_bytes: u64) -> io::Result<Self> {
        // SAFETY: an unnamed job without security attributes; the handle is owned.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new completion port that belongs to no file.
        let port =
            unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, std::ptr::null_mut(), 0, 1) };
        if port.is_null() {
            // SAFETY: the job handle is closed exactly once, here.
            drop(unsafe { OwnedHandle::from_raw_handle(raw) });
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both calls returned one unique handle each.
        let job = unsafe {
            Self(
                OwnedHandle::from_raw_handle(raw),
                OwnedHandle::from_raw_handle(port),
            )
        };
        let messages = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: std::ptr::null_mut(),
            CompletionPort: job.1.as_raw_handle(),
        };
        // SAFETY: the structure has the layout and lifetime this call needs.
        let set = unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectAssociateCompletionPortInformation,
                (&raw const messages).cast(),
                size_of::<JOBOBJECT_ASSOCIATE_COMPLETION_PORT>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_JOB_MEMORY
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.JobMemoryLimit = usize::try_from(memory_bytes).unwrap_or(usize::MAX);
        // SAFETY: the structure has the layout and lifetime this call needs.
        let set = unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
    fn assign(&self, process: RawHandle) -> io::Result<()> {
        #[cfg(test)]
        if super::tests::fault() == Some(super::tests::Fault::Job) {
            // A real refusal by Windows: there is no job behind a null handle.
            // SAFETY: both arguments are plain handle values.
            return match unsafe { AssignProcessToJobObject(std::ptr::null_mut(), process) } {
                0 => Err(io::Error::last_os_error()),
                _ => Ok(()),
            };
        }
        // SAFETY: both handles are owned and alive.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    fn end(&self) {
        // SAFETY: the job handle is owned; ending an empty job does nothing.
        unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
    }
    /// Whether the job reported that its process asked for more memory than the
    /// limit allows. Reads every message that has arrived, without waiting.
    fn refused_memory(&self) -> bool {
        let mut refused = false;
        loop {
            let (mut message, mut key) = (0u32, 0usize);
            let mut process: *mut OVERLAPPED = std::ptr::null_mut();
            // SAFETY: valid out pointers; a job's messages carry no OVERLAPPED, the
            // pointer is a process identifier and is not dereferenced.
            let got = unsafe {
                GetQueuedCompletionStatus(
                    self.1.as_raw_handle(),
                    &mut message,
                    &mut key,
                    &mut process,
                    0,
                )
            };
            if got == 0 {
                return refused;
            }
            refused |= message == JOB_OBJECT_MSG_JOB_MEMORY_LIMIT;
        }
    }
    /// The most memory the job's process had committed.
    fn peak_memory(&self) -> u64 {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: a correctly sized, writable structure.
        let read = unsafe {
            QueryInformationJobObject(
                self.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw mut limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        };
        if read == 0 {
            0
        } else {
            limits.PeakJobMemoryUsed as u64
        }
    }
}

/// The attribute list of a process start: the container and the inherited handles.
struct Attributes {
    buffer: Vec<usize>,
}

impl Attributes {
    fn new(capabilities: &SECURITY_CAPABILITIES, handles: &[HANDLE]) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: the sizing call of the documented two-step protocol.
        unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 2, 0, &mut size) };
        let mut list = Self {
            buffer: vec![0usize; size.div_ceil(size_of::<usize>())],
        };
        // SAFETY: the buffer has the size Windows asked for and is pointer-aligned.
        // The capabilities and the handle array outlive the list (see `start`).
        let done = unsafe {
            InitializeProcThreadAttributeList(list.pointer(), 2, 0, &mut size) != 0
                && UpdateProcThreadAttribute(
                    list.pointer(),
                    0,
                    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                    (capabilities as *const SECURITY_CAPABILITIES).cast(),
                    size_of::<SECURITY_CAPABILITIES>(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                ) != 0
                && UpdateProcThreadAttribute(
                    list.pointer(),
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    handles.as_ptr().cast(),
                    size_of_val(handles),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                ) != 0
        };
        if !done {
            return Err(io::Error::last_os_error());
        }
        Ok(list)
    }
    fn pointer(&mut self) -> *mut c_void {
        self.buffer.as_mut_ptr().cast()
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: the list was initialized in `new`.
        unsafe { DeleteProcThreadAttributeList(self.pointer()) };
    }
}

/// A process created suspended; ended unless it was handed to its job and resumed.
struct Suspended {
    process: OwnedHandle,
    thread: OwnedHandle,
    released: bool,
}

impl Drop for Suspended {
    fn drop(&mut self) {
        if !self.released {
            // SAFETY: the process handle is owned. The process has not run a single
            // instruction of its own: it is ended, never resumed outside its job.
            unsafe { TerminateProcess(self.process.as_raw_handle(), 1) };
        }
    }
}

fn start(
    runtime: &Runtime,
    container: &Sid,
    request: &OwnedHandle,
    answer: &OwnedHandle,
    null: &File,
) -> io::Result<Suspended> {
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: container.0,
        Capabilities: std::ptr::null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let handles = [
        request.as_raw_handle(),
        answer.as_raw_handle(),
        null.as_raw_handle(),
    ];
    let mut attributes = Attributes::new(&capabilities, &handles)
        .map_err(|error| io::Error::other(format!("no attribute list: {error}")))?;
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = request.as_raw_handle();
    startup.StartupInfo.hStdOutput = null.as_raw_handle();
    startup.StartupInfo.hStdError = null.as_raw_handle();
    startup.lpAttributeList = attributes.pointer();

    // The command line: the executable and its fixed arguments, each quoted. None
    // of them comes from the package.
    let mut command = OsString::new();
    for part in std::iter::once(runtime.executable.as_os_str())
        .chain(runtime.arguments.iter().map(OsString::as_os_str))
    {
        if part.to_string_lossy().contains('"') {
            return Err(io::Error::other("a quote in the command line"));
        }
        if !command.is_empty() {
            command.push(" ");
        }
        command.push("\"");
        command.push(part);
        command.push("\"");
    }
    let mut command = wide(&command);
    // A small environment of its own: where Windows is, where the libraries are,
    // and where the answer goes. Nothing of the user's environment is passed on.
    // Windows starts no AppContainer process from an environment without
    // LOCALAPPDATA (error 203) and replaces the value with one of its own, so the
    // one given here only has to be there.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut path = runtime.directory.clone().into_os_string();
    path.push(";");
    path.push(&system);
    path.push("\\System32");
    let mut environment = Vec::new();
    for (name, value) in [
        (
            RESULT_HANDLE,
            (answer.as_raw_handle() as usize).to_string().into(),
        ),
        ("LOCALAPPDATA", runtime.directory.clone().into_os_string()),
        ("PATH", path),
        ("SystemRoot", system),
    ] {
        environment.extend(OsStr::new(name).encode_wide());
        environment.push(u16::from(b'='));
        environment.extend(value.encode_wide());
        environment.push(0);
    }
    environment.push(0);
    let executable = wide(runtime.executable.as_os_str());
    let directory = wide(runtime.directory.as_os_str());
    let mut created = PROCESS_INFORMATION::default();
    // SAFETY: every pointer is to a live, terminated buffer or structure of this
    // frame. Handle inheritance is on and narrowed to the three listed handles.
    let done = unsafe {
        CreateProcessW(
            executable.as_ptr(),
            command.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT
                | CREATE_SUSPENDED
                | CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT,
            environment.as_ptr().cast(),
            directory.as_ptr(),
            (&raw const startup).cast(),
            &mut created,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateProcessW returned two unique handles.
    Ok(unsafe {
        Suspended {
            process: OwnedHandle::from_raw_handle(created.hProcess),
            thread: OwnedHandle::from_raw_handle(created.hThread),
            released: false,
        }
    })
}

/// What every container name of this launcher begins with.
const NAME_PREFIX: &str = "scene-package-media.";

/// The name of a container: the launcher's process, its run, and the time the name
/// was made, in nanoseconds since 1970.
fn container_name(process: u32, run: u64, named: u128) -> String {
    format!("{NAME_PREFIX}{process}.{run}.{named:x}")
}

fn now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
}

/// A name no other run uses, from the clock and this process.
fn fresh_name() -> String {
    #[cfg(test)]
    if super::tests::fault() == Some(super::tests::Fault::Container) {
        // Longer than an AppContainer name may be: Windows refuses the profile.
        return "x".repeat(100);
    }
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUNS.fetch_add(1, Ordering::Relaxed);
    container_name(std::process::id(), run, now())
}

/// Removes the registrations of containers whose launcher is gone: a launcher that
/// was killed between registering its container and removing it again leaves one.
/// A registration is kept while the process its name gives still runs and was
/// already running when the name was made, so a live run of this or of another
/// instance is never touched; a process number that went to a later program does
/// not keep one alive. Windows keeps a folder per registration under the user's
/// `Packages` directory, named like the container, and that is where they are found.
fn sweep() {
    let Some(user) = directories::BaseDirs::new() else {
        return;
    };
    let Ok(entries) = fs::read_dir(user.data_local_dir().join("Packages")) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if launcher_of(name).is_some_and(|(process, named)| !runs_since(process, named)) {
            let name = wide(OsStr::new(name));
            // SAFETY: a terminated UTF-16 string. A registration that cannot be
            // removed now is tried again by the next run.
            unsafe { DeleteAppContainerProfile(name.as_ptr()) };
        }
    }
}

/// The launcher's process and the time of naming, from a container name of this
/// launcher; `None` for any other name.
fn launcher_of(name: &str) -> Option<(u32, u128)> {
    let mut parts = name.strip_prefix(NAME_PREFIX)?.split('.');
    let process = parts.next()?.parse().ok()?;
    let _run: u64 = parts.next()?.parse().ok()?;
    let named = u128::from_str_radix(parts.next()?, 16).ok()?;
    parts.next().is_none().then_some((process, named))
}

/// Whether process `id` runs and was already running at `named`.
fn runs_since(id: u32, named: u128) -> bool {
    // SAFETY: plain values; the handle is owned at once.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if handle.is_null() {
        // A process this user may not look at is not known to be gone.
        return io::Error::last_os_error().raw_os_error() == Some(ERROR_ACCESS_DENIED as i32);
    }
    // SAFETY: OpenProcess returned one unique handle.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut code = 0u32;
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: an owned handle and valid out pointers.
    let (running, timed) = unsafe {
        (
            GetExitCodeProcess(handle.as_raw_handle(), &mut code) != 0 && code == STILL_ACTIVE,
            GetProcessTimes(
                handle.as_raw_handle(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            ) != 0,
        )
    };
    if !running || !timed {
        return running;
    }
    // A file time counts 100 ns from 1601; 11,644,473,600 seconds later it is 1970.
    let created = u128::from(created.dwHighDateTime) << 32 | u128::from(created.dwLowDateTime);
    created.saturating_sub(116_444_736_000_000_000) * 100 <= named
}

/// The exit code Windows reports for a process that has not ended.
const STILL_ACTIVE: u32 = 259;

/// A registration as a dead launcher would leave it, for the test of [`sweep`].
#[cfg(test)]
pub(super) fn leave_registration(process: u32, named: u128) -> String {
    let name = container_name(process, 0, named);
    let (mut profile, _sid) = Profile::create(&name).expect("a container registration");
    profile.registered = false;
    name
}

/// Removes a registration the test of [`sweep`] expects to be kept.
#[cfg(test)]
pub(super) fn remove_registration(name: &str) {
    drop(Profile {
        name: wide(OsStr::new(name)),
        registered: true,
    });
}

/// The time a container name carries, as [`leave_registration`] takes it.
#[cfg(test)]
pub(super) fn naming_time() -> u128 {
    now()
}

/// Bytes a caller may still write on the volume that holds `directory`.
pub(super) fn free_space(directory: &Path) -> io::Result<u64> {
    let name = wide(directory.as_os_str());
    let mut available = 0u64;
    // SAFETY: a terminated UTF-16 path and a valid out pointer.
    let read = unsafe {
        GetDiskFreeSpaceExW(
            name.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(available)
}

/// The bytes of the files in `directory`, each asked for its own size: a listing
/// may show a file that is being written shorter than it is.
fn directory_bytes(directory: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(directory) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| fs::metadata(entry.path()).ok())
        .map(|metadata| metadata.len())
        .sum()
}

/// SBX-006 before the start (`started` is false) and while the process runs.
fn no_space(limits: Limits, available: u64, started: bool) -> Report {
    let message = if started {
        format!(
            "The disk ran short of space while the editing copies were written: {} bytes must stay free, {available} are available.",
            limits.disk_floor
        )
    } else {
        format!(
            "Not enough disk space for the editing copies before the start: {} bytes are needed ({} expected for the copies and {} that stay free), {available} are available.",
            limits.disk_floor.saturating_add(limits.disk_estimate),
            limits.disk_estimate,
            limits.disk_floor
        )
    };
    // What is needed and what is there, for a reader that says it in its own words.
    let needed = if started {
        limits.disk_floor
    } else {
        limits.disk_floor.saturating_add(limits.disk_estimate)
    };
    let gibibytes = |bytes: u64| format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64);
    let said = Issue::error("SBX-006", "", message).with([gibibytes(needed), gibibytes(available)]);
    Report::blocked(said)
}

/// Runs one confined process for one request and returns the bytes of its answer.
pub(super) fn run(
    runtime: &Runtime,
    package: &Path,
    copies: &Path,
    request: &[u8],
    limits: Limits,
    cancel: &AtomicBool,
) -> Result<Vec<u8>, Report> {
    sweep();
    // Room for the copies before anything is started: what they are expected to
    // need, and what has to stay free beside them.
    let available = free_space(copies).map_err(|e| refused("No free space reading", e))?;
    if available < limits.disk_floor.saturating_add(limits.disk_estimate) {
        return Err(no_space(limits, available, false));
    }
    let (mut profile, container) =
        Profile::create(&fresh_name()).map_err(|e| refused("No container", e))?;
    let user = user().map_err(|e| refused("No user identity", e))?;
    let mut rules = Rules(Vec::new());
    let mut granted = vec![(package, container.0, READ), (copies, container.0, WRITE)];
    #[cfg(test)]
    let relabel = super::tests::fault() != Some(super::tests::Fault::NoRelabelRule);
    #[cfg(not(test))]
    let relabel = true;
    if relabel {
        // Every copy the process creates inherits this: the user may take its
        // label off afterwards, also where the folder above lets them modify
        // files and no more.
        granted.push((copies, user.as_ptr().cast_mut().cast(), RELABEL));
    }
    for (directory, sid, access) in granted {
        rules
            .grant(directory, sid, access)
            .map_err(|e| refused("No access rule", e))?;
    }
    let job = Job::new(limits.memory_bytes).map_err(|e| refused("No job", e))?;
    let (their_request, our_request) = pipe(true).map_err(|e| refused("No request pipe", e))?;
    let (their_answer, our_answer) = pipe(false).map_err(|e| refused("No answer pipe", e))?;
    let null = File::options()
        .write(true)
        .open("NUL")
        .map_err(|e| refused("No null device", e))?;
    inheritable(&null).map_err(|e| refused("No null device", e))?;

    let started = start(runtime, &container, &their_request, &their_answer, &null);
    // The process exists, suspended, or it never will: either way the registration
    // has done what Windows needed it for.
    let removed = profile.remove();
    let mut child = started.map_err(|e| refused("The confined process did not start", e))?;
    removed.map_err(|e| refused("The container registration could not be removed", e))?;
    // Refusal is fatal: a process that is not in its job is ended, never resumed.
    job.assign(child.process.as_raw_handle())
        .map_err(|e| refused("The confined process was not accepted by its job", e))?;
    // SAFETY: the thread handle is owned; the process now runs inside the job.
    if unsafe { ResumeThread(child.thread.as_raw_handle()) } == u32::MAX {
        return Err(refused(
            "The confined process did not resume",
            io::Error::last_os_error(),
        ));
    }
    child.released = true;
    // The launcher's copies of the child's ends: without them the pipes end when
    // the child does.
    drop((their_request, their_answer));

    let started = Instant::now();
    let (answer, ended) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            let mut pipe = File::from(our_request);
            let _ = pipe.write_all(request);
        });
        let reader = scope.spawn(move || {
            let mut bytes = Vec::new();
            let read = File::from(our_answer)
                .take(MESSAGE_LIMIT as u64 + 1)
                .read_to_end(&mut bytes);
            read.map(|_| bytes)
        });
        let mut waits = 0u32;
        let ended = loop {
            // SAFETY: the process handle is owned for the whole wait.
            match unsafe { WaitForSingleObject(child.process.as_raw_handle(), 50) } {
                WAIT_OBJECT_0 => break End::Exited,
                WAIT_TIMEOUT if cancel.load(Ordering::Acquire) => break End::Cancelled,
                WAIT_TIMEOUT if started.elapsed() > limits.wall_time => break End::TimeLimit,
                WAIT_TIMEOUT => {
                    // Four times a second: what the process wrote, and what is
                    // left of the volume.
                    waits += 1;
                    if waits.is_multiple_of(5)
                        && let Some(end) = disk(copies, limits)
                    {
                        break end;
                    }
                }
                _ => break End::Lost(io::Error::last_os_error()),
            }
        };
        // Whatever happened, nothing of the job runs past this point; that also
        // closes the pipes and lets both threads finish.
        job.end();
        // SAFETY: as above.
        unsafe { WaitForSingleObject(child.process.as_raw_handle(), 5000) };
        let _ = writer.join();
        (
            reader
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("reader"))),
            ended,
        )
    });
    let mut code = 0u32;
    // SAFETY: the process handle is owned; `code` is a valid out pointer.
    unsafe { GetExitCodeProcess(child.process.as_raw_handle(), &mut code) };
    // Windows says so when it refused memory; a process that ended this close to
    // the limit without that message is counted the same way.
    let peak = job.peak_memory();
    let reported = job.refused_memory();
    let memory = reported || peak >= limits.memory_bytes - limits.memory_bytes / 16;
    let seconds = |time: Duration| time.as_secs_f64();
    // A process that ended by itself is measured once more: it may have written
    // too much, or failed for want of space, between two looks.
    let ended = match ended {
        End::Exited => disk(copies, limits).unwrap_or(End::Exited),
        other => other,
    };
    match ended {
        End::Space(available) => Err(no_space(limits, available, true)),
        End::Written(written) => Err(refusal(
            "SBX-007",
            format!(
                "The confined process wrote {written} bytes of editing copies; the declared media allow {}.",
                limits.copies_bytes
            ),
        )),
        End::Cancelled => Err(Report::blocked(
            crate::scene_package::project::Issue::refusal("CANCELLED", "", "Media check cancelled"),
        )),
        End::TimeLimit => Err(refusal(
            "SBX-003",
            format!(
                "The confined process exceeded its time limit of {:.0} s.",
                seconds(limits.wall_time)
            ),
        )),
        End::Lost(error) => Err(refused("The confined process was lost", error)),
        End::Exited => match answer {
            Ok(bytes) if code == 0 && !bytes.is_empty() && bytes.len() <= MESSAGE_LIMIT => {
                unlabel(copies).map_err(|e| {
                    refused("An editing copy kept the label of the confined process", e)
                })?;
                // The copies leave this directory for a project. Nothing of this
                // run's rules goes with them: taking a rule back here takes it
                // out of every copy as well.
                rules
                    .take_back()
                    .map_err(|e| refused("An access rule of the run could not be taken back", e))?;
                Ok(bytes)
            }
            _ if memory => Err(refusal(
                "SBX-002",
                format!(
                    "The confined process exceeded its memory limit of {} MiB ({}peak {} MiB, exit code {code:#x}).",
                    limits.memory_bytes / (1024 * 1024),
                    if reported {
                        "reported by its job, "
                    } else {
                        ""
                    },
                    peak / (1024 * 1024)
                ),
            )),
            _ => Err(refusal(
                "SBX-004",
                format!("The confined process ended without an answer (exit code {code:#x})."),
            )),
        },
    }
}

/// Takes the integrity label off every file of `directory`. A file the confined
/// process created is labelled low, which lets any low-integrity program of this
/// user write to it; without a label it is protected like a file the editor wrote.
fn unlabel(directory: &Path) -> io::Result<()> {
    // An access control list without entries: eight bytes of header.
    let mut none = [0u32; 2];
    // SAFETY: the buffer is writable, aligned and as long as stated.
    if unsafe { InitializeAcl(none.as_mut_ptr().cast(), 8, ACL_REVISION) } == 0 {
        return Err(io::Error::last_os_error());
    }
    for entry in fs::read_dir(directory)? {
        let name = wide(entry?.path().as_os_str());
        // SAFETY: a terminated UTF-16 path and an initialized, empty list that
        // replaces the label of the file and nothing else of its security.
        let status = unsafe {
            SetNamedSecurityInfoW(
                name.as_ptr().cast_mut(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                none.as_mut_ptr().cast(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
    }
    Ok(())
}

/// Whether a file carries an integrity label, for the evidence of [`unlabel`].
#[cfg(test)]
pub(in crate::scene_package::project) fn labelled(path: &Path) -> io::Result<bool> {
    let name = wide(path.as_os_str());
    let mut label: *mut ACL = std::ptr::null_mut();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: valid out pointers; the descriptor is released below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut label,
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    // SAFETY: the list lives inside the descriptor until that is released.
    let labelled = !label.is_null() && unsafe { (*label).AceCount } > 0;
    unsafe { LocalFree(descriptor) };
    Ok(labelled)
}

/// What the copies directory and its volume say against going on, if anything.
fn disk(copies: &Path, limits: Limits) -> Option<End> {
    let written = directory_bytes(copies);
    if written > limits.copies_bytes {
        return Some(End::Written(written));
    }
    match free_space(copies) {
        Ok(available) if available < limits.disk_floor => Some(End::Space(available)),
        _ => None,
    }
}

enum End {
    Exited,
    Cancelled,
    TimeLimit,
    Lost(io::Error),
    /// The free space of the volume fell under the floor; what was left.
    Space(u64),
    /// The copies grew past what the declared media allow; their size.
    Written(u64),
}

/// Replaces the access rules of a directory a test created by two of its own,
/// inherited by everything in it and with nothing inherited from above: the user
/// may modify, the system may do everything. What a folder outside a user's own
/// folders typically grants the people who work in it.
#[cfg(test)]
pub(in crate::scene_package::project) fn modify_only(directory: &Path) -> io::Result<()> {
    use windows_sys::Win32::Security::{PROTECTED_DACL_SECURITY_INFORMATION, WinLocalSystemSid};
    use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
    let user = user()?;
    let mut system = vec![0u8; 68];
    let mut size = system.len() as u32;
    // SAFETY: the buffer is writable for `size` bytes.
    let known = unsafe {
        CreateWellKnownSid(
            WinLocalSystemSid,
            std::ptr::null_mut(),
            system.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if known == 0 {
        return Err(io::Error::last_os_error());
    }
    let modify = FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_GENERIC_EXECUTE | DELETE;
    let entry = |sid: &[u8], access| EXPLICIT_ACCESS_W {
        grfAccessPermissions: access,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.as_ptr().cast_mut().cast(),
        },
    };
    let entries = [entry(&user, modify), entry(&system, FILE_ALL_ACCESS)];
    let name = wide(directory.as_os_str());
    let mut list: *mut ACL = std::ptr::null_mut();
    // SAFETY: two entries whose SIDs outlive the calls, no list to merge with, and
    // an out pointer whose result is released below.
    let status = unsafe {
        let mut status = SetEntriesInAclW(2, entries.as_ptr(), std::ptr::null(), &mut list);
        if status == ERROR_SUCCESS {
            status = SetNamedSecurityInfoW(
                name.as_ptr().cast_mut(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                list,
                std::ptr::null_mut(),
            );
        }
        LocalFree(list.cast());
        status
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

/// The access rules of a file or directory in the notation of Windows (SDDL): one
/// text per rule, in their order. For the evidence of what a run leaves on files.
#[cfg(test)]
pub(in crate::scene_package::project) fn rules_of(path: &Path) -> io::Result<Vec<String>> {
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, SDDL_REVISION_1,
    };
    let name = wide(path.as_os_str());
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: valid out pointers; the descriptor is released below.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let mut text: *mut u16 = std::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: a descriptor Windows returned, and out pointers for a text that is
    // released below.
    let converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            &mut length,
        )
    };
    let result = if converted == 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: Windows wrote `length` UTF-16 units, the terminator included.
        let units = unsafe { std::slice::from_raw_parts(text, length as usize) };
        let sddl = String::from_utf16_lossy(units);
        // `D:AI(A;ID;FA;;;SY)(...)`: what stands in parentheses are the rules.
        Ok(sddl
            .trim_end_matches('\0')
            .split('(')
            .skip(1)
            .map(|rule| rule.trim_end_matches(')').to_owned())
            .collect())
    };
    // SAFETY: both were allocated by Windows for the caller to release.
    unsafe {
        LocalFree(text.cast());
        LocalFree(descriptor);
    }
    result
}
