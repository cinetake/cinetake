use std::ffi::c_void;
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError, bounded};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_INSUFFICIENT_BUFFER, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    LocalFree, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, IsValidSid, SECURITY_ATTRIBUTES, SID_AND_ATTRIBUTES, TOKEN_GROUPS,
    TOKEN_QUERY, TokenGroups,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES,
    FILE_READ_DATA, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    READ_CONTROL, ReadFile, SECURITY_ANONYMOUS, SECURITY_SQOS_PRESENT, SYNCHRONIZE, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
};
use windows_sys::Win32::System::SystemServices::SE_GROUP_LOGON_ID;
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject,
};

use super::Incoming;
use crate::automation::protocol::{MAX_MESSAGE_BYTES, MAX_REPLY_BYTES};

const PREFIX: &str = r"\\.\pipe\cinetake-g8-";
const QUEUE: usize = 8;
const IO_CHUNK: usize = 64 * 1024;
const AUTH_BYTES: usize = 4096;
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
const FRAME_TIMEOUT: Duration = Duration::from_secs(30);
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);
const MAX_AUTH_ATTEMPTS: usize = 8;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid local automation frame")
}
fn cancelled() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        "local automation session revoked",
    )
}
fn timeout() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "local automation operation timed out",
    )
}
fn raw(handle: &OwnedHandle) -> HANDLE {
    handle.as_raw_handle()
}

fn owned(value: HANDLE) -> io::Result<OwnedHandle> {
    if value.is_null() || value == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: success returns a new, exclusively owned Win32 handle.
        Ok(unsafe { OwnedHandle::from_raw_handle(value) })
    }
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: an unnamed, non-inheritable manual-reset event; no borrowed pointers retained.
    owned(unsafe { CreateEventW(null(), 1, 0, null()) })
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

struct LocalAllocation(*mut c_void);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // SAFETY: these allocations come from Convert* APIs requiring LocalFree.
        unsafe {
            LocalFree(self.0);
        }
    }
}

/// No default DACL and no fallback to Everyone, the user SID or another logon.
fn logon_sid() -> io::Result<String> {
    let mut token = null_mut();
    // SAFETY: token is an output pointer; the pseudo process handle is not closed.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = owned(token)?;
    let mut needed = 0;
    // SAFETY: sizing query with a null zero-sized output buffer.
    let first =
        unsafe { GetTokenInformation(raw(&token), TokenGroups, null_mut(), 0, &mut needed) };
    if first != 0
        || unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER
        || needed < size_of::<TOKEN_GROUPS>() as u32
        || needed > 64 * 1024
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "cannot identify current logon",
        ));
    }
    // usize storage supplies TOKEN_GROUPS/SID_AND_ATTRIBUTES alignment.
    let mut buffer = vec![0_usize; (needed as usize).div_ceil(size_of::<usize>())];
    // SAFETY: allocated aligned storage is at least needed bytes and remains live below.
    if unsafe {
        GetTokenInformation(
            raw(&token),
            TokenGroups,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let groups = buffer.as_ptr().cast::<TOKEN_GROUPS>();
    // SAFETY: successful query wrote the header, bounded by the allocation.
    let count = unsafe { (*groups).GroupCount as usize };
    let required = count
        .checked_mul(size_of::<SID_AND_ATTRIBUTES>())
        .and_then(|bytes| bytes.checked_add(offset_of!(TOKEN_GROUPS, Groups)))
        .ok_or_else(invalid)?;
    if required > needed as usize || needed as usize > buffer.len() * size_of::<usize>() {
        return Err(invalid());
    }
    // SAFETY: the checked trailing array belongs to the still-live query buffer.
    let entries = unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!((*groups).Groups).cast::<SID_AND_ATTRIBUTES>(),
            count,
        )
    };
    let mut selected = entries
        .iter()
        .filter(|entry| entry.Attributes & SE_GROUP_LOGON_ID as u32 == SE_GROUP_LOGON_ID as u32);
    let entry = selected.next().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "current token has no logon SID",
        )
    })?;
    if selected.next().is_some() || unsafe { IsValidSid(entry.Sid) } == 0 {
        return Err(invalid());
    }
    let mut text = null_mut();
    // SAFETY: the SID is from the live token buffer; conversion owns its output allocation.
    if unsafe { ConvertSidToStringSidW(entry.Sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let allocation = LocalAllocation(text.cast());
    let mut length = 0;
    // A valid string SID is bounded by Windows' maximum SID size. The conversion
    // returns a null-terminated string; stop conservatively before 184 UTF-16 units.
    while length < 184 && unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    if length == 184 {
        return Err(invalid());
    }
    let result = String::from_utf16(unsafe { std::slice::from_raw_parts(text, length) })
        .map_err(|_| invalid())?;
    drop(allocation);
    Ok(result)
}

fn new_pipe(name: &str) -> io::Result<OwnedHandle> {
    // Explicit protected DACL: only this logon SID, read/write/synchronize rights.
    // FIRST_PIPE_INSTANCE and max_instances=1 exclude additional server instances.
    let descriptor = wide(&format!("D:P(A;;0x0012019F;;;{})", logon_sid()?));
    let mut security = null_mut();
    // SAFETY: null-terminated SDDL input; output is LocalFree-owned.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            descriptor.as_ptr(),
            SDDL_REVISION_1,
            &mut security,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let allocation = LocalAllocation(security);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security,
        bInheritHandle: 0,
    };
    let name = wide(name);
    // SAFETY: CreateNamedPipe copies the security descriptor; strings/attributes
    // remain live through the call. The resulting handle is not inheritable.
    let result = owned(unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            IO_CHUNK as u32,
            IO_CHUNK as u32,
            5000,
            &attributes,
        )
    });
    drop(allocation);
    result
}

fn credentials() -> io::Result<(String, String)> {
    let mut bytes = [0_u8; 48];
    // SAFETY: system RNG fills the owned fixed-size output; no provider handle.
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(io::Error::other("system random generator failed"));
    }
    fn hex(bytes: &[u8]) -> String {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        bytes
            .iter()
            .flat_map(|byte| {
                [
                    DIGITS[(byte >> 4) as usize] as char,
                    DIGITS[(byte & 15) as usize] as char,
                ]
            })
            .collect()
    }
    Ok((format!("{PREFIX}{}", hex(&bytes[..16])), hex(&bytes[16..])))
}

fn stop_requested(stop: &OwnedHandle) -> bool {
    // SAFETY: valid event handle, nonblocking observation.
    unsafe { WaitForSingleObject(raw(stop), 0) == WAIT_OBJECT_0 }
}

/// Cancel and observe final completion before freeing OVERLAPPED/event/buffers.
fn cancel_reap(pipe: &OwnedHandle, operation: &mut OVERLAPPED) {
    let mut transferred = 0;
    // SAFETY: operation and its borrowed buffers remain live until this blocking
    // completion observation returns. ERROR_NOT_FOUND can mean it just completed.
    unsafe {
        CancelIoEx(raw(pipe), operation);
        GetOverlappedResult(raw(pipe), operation, &mut transferred, 1);
    }
}

fn complete(
    pipe: &OwnedHandle,
    stop: &OwnedHandle,
    operation: &mut OVERLAPPED,
    submitted: i32,
    error: u32,
    deadline: Option<Instant>,
) -> io::Result<u32> {
    if submitted == 0 && error != ERROR_IO_PENDING {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    if submitted == 0 {
        let handles = [operation.hEvent, raw(stop)];
        let millis = deadline.map_or(INFINITE, |end| {
            end.saturating_duration_since(Instant::now())
                .as_millis()
                .min(u128::from(u32::MAX - 1)) as u32
        });
        // SAFETY: both events and operation stay alive throughout this wait.
        let result = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, millis) };
        if result != WAIT_OBJECT_0 || stop_requested(stop) {
            let failure = if result == WAIT_TIMEOUT {
                timeout()
            } else if result == WAIT_FAILED {
                io::Error::last_os_error()
            } else {
                cancelled()
            };
            cancel_reap(pipe, operation);
            return Err(failure);
        }
    }
    let mut transferred = 0;
    // SAFETY: operation either completed synchronously or its event is signaled.
    if unsafe { GetOverlappedResult(raw(pipe), operation, &mut transferred, 0) } == 0 {
        // A successful event wait should imply completion; reap defensively if a
        // driver reports an inconsistent state rather than abandon the buffers.
        let failure = io::Error::last_os_error();
        cancel_reap(pipe, operation);
        return Err(failure);
    }
    if stop_requested(stop) {
        return Err(cancelled());
    }
    Ok(transferred)
}

fn read_exact(
    pipe: &OwnedHandle,
    stop: &OwnedHandle,
    mut bytes: &mut [u8],
    deadline: Option<Instant>,
) -> io::Result<()> {
    while !bytes.is_empty() {
        if stop_requested(stop) {
            return Err(cancelled());
        }
        if deadline.is_some_and(|end| Instant::now() >= end) {
            return Err(timeout());
        }
        let event = event()?;
        let mut operation = OVERLAPPED {
            hEvent: raw(&event),
            ..Default::default()
        };
        let mut immediate = 0;
        let count = bytes.len().min(IO_CHUNK);
        // SAFETY: this buffer, event and OVERLAPPED are not dropped/moved/reused
        // until complete has either completed or cancelled AND reaped the I/O.
        let submitted = unsafe {
            ReadFile(
                raw(pipe),
                bytes.as_mut_ptr(),
                count as u32,
                &mut immediate,
                &mut operation,
            )
        };
        let error = if submitted == 0 {
            unsafe { GetLastError() }
        } else {
            0
        };
        let read = complete(pipe, stop, &mut operation, submitted, error, deadline)? as usize;
        if read == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "local automation connection ended",
            ));
        }
        if read > count {
            return Err(invalid());
        }
        bytes = &mut bytes[read..];
    }
    Ok(())
}

fn write_all(
    pipe: &OwnedHandle,
    stop: &OwnedHandle,
    mut bytes: &[u8],
    deadline: Instant,
) -> io::Result<()> {
    while !bytes.is_empty() {
        if stop_requested(stop) {
            return Err(cancelled());
        }
        if Instant::now() >= deadline {
            return Err(timeout());
        }
        let event = event()?;
        let mut operation = OVERLAPPED {
            hEvent: raw(&event),
            ..Default::default()
        };
        let mut immediate = 0;
        let count = bytes.len().min(IO_CHUNK);
        // SAFETY: same owned completion discipline as read_exact.
        let submitted = unsafe {
            WriteFile(
                raw(pipe),
                bytes.as_ptr(),
                count as u32,
                &mut immediate,
                &mut operation,
            )
        };
        let error = if submitted == 0 {
            unsafe { GetLastError() }
        } else {
            0
        };
        let written =
            complete(pipe, stop, &mut operation, submitted, error, Some(deadline))? as usize;
        if written == 0 || written > count {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "local automation write ended",
            ));
        }
        bytes = &bytes[written..];
    }
    Ok(())
}

fn read_frame(
    pipe: &OwnedHandle,
    stop: &OwnedHandle,
    maximum: usize,
    deadline: Option<Instant>,
) -> io::Result<Vec<u8>> {
    let mut header = [0_u8; 4];
    // An authenticated idle connection may wait indefinitely for the first byte;
    // once it starts a frame, all remaining header/body bytes share one deadline.
    read_exact(pipe, stop, &mut header[..1], deadline)?;
    let deadline = deadline.unwrap_or_else(|| Instant::now() + FRAME_TIMEOUT);
    read_exact(pipe, stop, &mut header[1..], Some(deadline))?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > maximum {
        return Err(invalid());
    }
    let mut bytes = vec![0; length];
    read_exact(pipe, stop, &mut bytes, Some(deadline))?;
    Ok(bytes)
}

fn write_frame(
    pipe: &OwnedHandle,
    stop: &OwnedHandle,
    bytes: &[u8],
    maximum: usize,
    deadline: Instant,
) -> io::Result<()> {
    if bytes.is_empty() || bytes.len() > maximum {
        return Err(invalid());
    }
    let length = u32::try_from(bytes.len())
        .map_err(|_| invalid())?
        .to_le_bytes();
    write_all(pipe, stop, &length, deadline)?;
    write_all(pipe, stop, bytes, deadline)
}

fn connect_pipe(pipe: &OwnedHandle, stop: &OwnedHandle) -> io::Result<()> {
    if stop_requested(stop) {
        return Err(cancelled());
    }
    let event = event()?;
    let mut operation = OVERLAPPED {
        hEvent: raw(&event),
        ..Default::default()
    };
    // SAFETY: connection completion uses a live OVERLAPPED and event, reaped below.
    let submitted = unsafe { ConnectNamedPipe(raw(pipe), &mut operation) };
    let error = if submitted == 0 {
        unsafe { GetLastError() }
    } else {
        0
    };
    if submitted == 0 && error == ERROR_PIPE_CONNECTED {
        return Ok(());
    }
    complete(pipe, stop, &mut operation, submitted, error, None).map(|_| ())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello {
    version: u32,
    token: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ack {
    version: u32,
    ok: bool,
}

fn token_matches(provided: &str, expected: &str) -> bool {
    provided.len() == 64
        && expected.len() == 64
        && provided
            .as_bytes()
            .iter()
            .zip(expected.as_bytes())
            .fold(0_u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

#[derive(Default)]
struct State {
    accepted: AtomicBool,
    connected: AtomicBool,
    disconnected: AtomicBool,
}
type Wake = Arc<dyn Fn() + Send + Sync>;
fn notify(wake: &Wake) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| wake()));
}

struct Retirement {
    state: Arc<State>,
    wake: Wake,
}
impl Drop for Retirement {
    fn drop(&mut self) {
        self.state.connected.store(false, Ordering::Release);
        if self.state.accepted.load(Ordering::Acquire) {
            self.state.disconnected.store(true, Ordering::Release);
        }
        notify(&self.wake);
    }
}

pub struct Server {
    endpoint: String,
    token: String,
    stop: Arc<OwnedHandle>,
    state: Arc<State>,
    incoming: Receiver<Incoming>,
    thread: Option<JoinHandle<io::Result<()>>>,
}

impl Server {
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let (endpoint, token) = credentials()?;
        let pipe = new_pipe(&endpoint)?;
        let stop = Arc::new(event()?);
        let state = Arc::new(State::default());
        let (sender, incoming) = bounded(QUEUE);
        let worker_stop = Arc::clone(&stop);
        let worker_state = Arc::clone(&state);
        let worker_token = token.clone();
        let wake: Wake = Arc::new(wake);
        let thread = thread::Builder::new()
            .name("ct-local-automation".into())
            .spawn(move || {
                let _retirement = Retirement {
                    state: Arc::clone(&worker_state),
                    wake: Arc::clone(&wake),
                };
                serve(
                    pipe,
                    worker_stop,
                    worker_state,
                    sender,
                    &worker_token,
                    &wake,
                )
            })?;
        Ok(Self {
            endpoint,
            token,
            stop,
            state,
            incoming,
            thread: Some(thread),
        })
    }
    pub fn credentials(&self) -> (&str, &str) {
        (&self.endpoint, &self.token)
    }
    pub fn incoming(&self) -> &Receiver<Incoming> {
        &self.incoming
    }
    pub fn connected(&self) -> bool {
        self.state.connected.load(Ordering::Acquire) && !stop_requested(&self.stop)
    }
    pub fn disconnected(&self) -> bool {
        self.state.disconnected.load(Ordering::Acquire)
    }
    pub fn stop(&mut self) {
        self.state.connected.store(false, Ordering::Release);
        // SAFETY: shared event stays owned until worker completion and Server drop.
        unsafe {
            SetEvent(raw(&self.stop));
        }
    }
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub fn join_finished(&mut self) -> io::Result<()> {
        if !self.is_finished() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "local automation is still retiring",
            ));
        }
        self.thread.take().map_or(Ok(()), |worker| {
            worker
                .join()
                .map_err(|_| io::Error::other("local automation worker failed"))?
        })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

fn peer_closed(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::UnexpectedEof
        || matches!(
            error.raw_os_error().map(|value| value as u32),
            Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED)
        )
}

fn serve(
    pipe: OwnedHandle,
    stop: Arc<OwnedHandle>,
    state: Arc<State>,
    sender: Sender<Incoming>,
    token: &str,
    wake: &Wake,
) -> io::Result<()> {
    for _ in 0..MAX_AUTH_ATTEMPTS {
        if let Err(error) = connect_pipe(&pipe, &stop) {
            return if stop_requested(&stop) {
                Ok(())
            } else {
                Err(error)
            };
        }
        let hello = read_frame(
            &pipe,
            &stop,
            AUTH_BYTES,
            Some(Instant::now() + AUTH_TIMEOUT),
        )
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Hello>(&bytes).ok());
        if stop_requested(&stop) {
            return Ok(());
        }
        if !hello.is_some_and(|hello| hello.version == 1 && token_matches(&hello.token, token)) {
            // No accepted session exists yet, so bounded failed authentication
            // can release this client and wait for the next attempt.
            unsafe {
                DisconnectNamedPipe(raw(&pipe));
            }
            continue;
        }
        // Consumed before ack: ack failure must never revive authentication.
        state.accepted.store(true, Ordering::Release);
        let ack = br#"{"version":1,"ok":true}"#;
        write_frame(&pipe, &stop, ack, AUTH_BYTES, Instant::now() + AUTH_TIMEOUT)?;
        state.connected.store(true, Ordering::Release);
        notify(wake);
        let result = serve_authenticated(&pipe, &stop, &sender, wake);
        return match result {
            Err(error) if stop_requested(&stop) || peer_closed(&error) => Ok(()),
            result => result,
        };
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "local automation authentication attempts exhausted",
    ))
}

fn serve_authenticated(
    pipe: &OwnedHandle,
    stop: &OwnedHandle,
    sender: &Sender<Incoming>,
    wake: &Wake,
) -> io::Result<()> {
    loop {
        let bytes = read_frame(pipe, stop, MAX_MESSAGE_BYTES, None)?;
        if stop_requested(stop) {
            return Err(cancelled());
        }
        let (reply, response) = bounded(1);
        match sender.try_send(Incoming { bytes, reply }) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "local automation queue is full",
                ));
            }
            Err(TrySendError::Disconnected(_)) => return Err(cancelled()),
        }
        notify(wake);
        let deadline = Instant::now() + REPLY_TIMEOUT;
        let bytes = loop {
            if stop_requested(stop) {
                return Err(cancelled());
            }
            if Instant::now() >= deadline {
                return Err(timeout());
            }
            match response.recv_timeout(POLL) {
                Ok(bytes) => break bytes,
                Err(RecvTimeoutError::Disconnected) => return Err(cancelled()),
                Err(RecvTimeoutError::Timeout) => {
                    // Detect a client which leaves while the UI is processing.
                    let mut available = 0;
                    if unsafe {
                        PeekNamedPipe(
                            raw(pipe),
                            null_mut(),
                            0,
                            null_mut(),
                            &mut available,
                            null_mut(),
                        )
                    } == 0
                    {
                        return Err(io::Error::last_os_error());
                    }
                }
            }
        };
        write_frame(
            pipe,
            stop,
            &bytes.bytes,
            MAX_REPLY_BYTES,
            Instant::now() + FRAME_TIMEOUT,
        )?;
        if bytes.close {
            return Ok(());
        }
    }
}

pub struct Client {
    pipe: Option<OwnedHandle>,
    stop: OwnedHandle,
}
impl Client {
    pub fn connect(endpoint: &str, token: &str) -> io::Result<Self> {
        let suffix = endpoint.strip_prefix(PREFIX).ok_or_else(invalid)?;
        if suffix.len() != 32
            || !suffix
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            || token.len() != 64
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(invalid());
        }
        let name = wide(endpoint);
        let deadline = Instant::now() + AUTH_TIMEOUT;
        let pipe = loop {
            // Individual client rights omit FILE_CREATE_PIPE_INSTANCE. SQOS
            // explicitly prevents impersonation beyond Anonymous by a server.
            let value = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    FILE_READ_DATA
                        | FILE_WRITE_DATA
                        | FILE_READ_ATTRIBUTES
                        | FILE_WRITE_ATTRIBUTES
                        | READ_CONTROL
                        | SYNCHRONIZE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
                    null_mut(),
                )
            };
            if value != INVALID_HANDLE_VALUE && !value.is_null() {
                break owned(value)?;
            }
            let error = unsafe { GetLastError() };
            if error != ERROR_PIPE_BUSY {
                return Err(io::Error::from_raw_os_error(error as i32));
            }
            if Instant::now() >= deadline {
                return Err(timeout());
            }
            // Bounded local wait; no remote server/path is admitted above.
            unsafe {
                WaitNamedPipeW(name.as_ptr(), 50);
            }
        };
        let mut client = Self {
            pipe: Some(pipe),
            stop: event()?,
        };
        let hello = serde_json::to_vec(&Hello {
            version: 1,
            token: token.to_owned(),
        })
        .map_err(|_| invalid())?;
        let result = (|| {
            let pipe = client.pipe.as_ref().ok_or_else(invalid)?;
            write_frame(pipe, &client.stop, &hello, AUTH_BYTES, deadline)?;
            let response = read_frame(pipe, &client.stop, AUTH_BYTES, Some(deadline))?;
            let ack: Ack = serde_json::from_slice(&response).map_err(|_| invalid())?;
            if ack.version != 1 || !ack.ok {
                return Err(invalid());
            }
            Ok(())
        })();
        if let Err(error) = result {
            client.pipe = None;
            return Err(error);
        }
        Ok(client)
    }

    /// Any failure closes/poisons the client. No reconnect or request replay.
    pub fn exchange(&mut self, bytes: &[u8]) -> io::Result<Vec<u8>> {
        let result = (|| {
            let pipe = self.pipe.as_ref().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotConnected,
                    "local automation connection ended",
                )
            })?;
            let deadline = Instant::now() + FRAME_TIMEOUT;
            write_frame(pipe, &self.stop, bytes, MAX_MESSAGE_BYTES, deadline)?;
            read_frame(pipe, &self.stop, MAX_REPLY_BYTES, Some(deadline))
        })();
        if result.is_err() {
            self.pipe = None;
        }
        result
    }
}

#[cfg(test)]
mod tests;
