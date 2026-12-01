//! Synchronous worker-only HTTPS. No ambient cookies, credentials or proxy discovery.
use super::{Failure, Plan};
use std::ffi::c_void;
use std::io::{self, Read};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Networking::WinHttp::*;

const MAX_URL: usize = 8192;
const REDIRECTS: usize = 5;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "cap-model-download-network-error",
    )
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
fn success(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(raw))
        }
    }
    fn option(&self, key: u32, value: u32) -> io::Result<()> {
        // SAFETY: the handle is live and the specified options consume one DWORD.
        success(unsafe { WinHttpSetOption(self.0, key, (&value as *const u32).cast(), 4) })
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: unique synchronous ownership; no callbacks were registered.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) struct Url {
    host: String,
    path: String,
    port: u16,
    secure: bool,
}

impl Url {
    pub(super) fn parse(text: &str, plan: &Plan) -> io::Result<Self> {
        if text.len() > MAX_URL || text.contains(['\0', '#', '\r', '\n']) {
            return Err(invalid());
        }
        let text = wide(text);
        let mut parts = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            dwHostNameLength: u32::MAX,
            dwUserNameLength: u32::MAX,
            dwPasswordLength: u32::MAX,
            dwUrlPathLength: u32::MAX,
            dwExtraInfoLength: u32::MAX,
            ..Default::default()
        };
        // SAFETY: input is bounded/NUL terminated; parts contains valid output slots.
        success(unsafe { WinHttpCrackUrl(text.as_ptr(), (text.len() - 1) as u32, 0, &mut parts) })?;
        let string = |ptr: *const u16, len: u32| -> io::Result<String> {
            if len == 0 {
                return Ok(String::new());
            }
            if ptr.is_null() || len as usize >= text.len() {
                return Err(invalid());
            }
            // SAFETY: CrackUrl returns slices into the still-live input for requested components.
            String::from_utf16(unsafe { std::slice::from_raw_parts(ptr, len as usize) })
                .map_err(|_| invalid())
        };
        let host = string(parts.lpszHostName, parts.dwHostNameLength)?.to_ascii_lowercase();
        let secure = parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let publisher = host == "huggingface.co"
            || host.ends_with(".huggingface.co")
            || host.ends_with(".hf.co");
        let allowed = secure && parts.nPort == 443 && publisher;
        #[cfg(test)]
        let allowed = allowed
            || (plan.loopback
                && parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTP
                && host == "127.0.0.1");
        #[cfg(not(test))]
        let _ = plan;
        if !allowed || parts.dwUserNameLength != 0 || parts.dwPasswordLength != 0 {
            #[cfg(test)]
            eprintln!(
                "refused URL host={host:?} scheme={} port={} user={} password={}",
                parts.nScheme, parts.nPort, parts.dwUserNameLength, parts.dwPasswordLength
            );
            return Err(invalid());
        }
        let mut path = string(parts.lpszUrlPath, parts.dwUrlPathLength)?;
        if path.is_empty() {
            path.push('/');
        }
        path.push_str(&string(parts.lpszExtraInfo, parts.dwExtraInfoLength)?);
        Ok(Self {
            host,
            path,
            port: parts.nPort,
            secure,
        })
    }

    fn redirect(&self, location: String) -> io::Result<String> {
        if location.starts_with('/') && !location.starts_with("//") {
            let scheme = if self.secure { "https" } else { "http" };
            Ok(format!("{scheme}://{}:{}{location}", self.host, self.port))
        } else if location.starts_with("https://") || location.starts_with("http://") {
            Ok(location)
        } else {
            Err(invalid())
        }
    }
}

struct Response {
    request: Handle,
    _connection: Handle,
    _session: Handle,
}

impl Response {
    fn open(url: &Url) -> io::Result<Self> {
        let agent = wide("CaptionModelSetup/1");
        // SAFETY: synchronous WinHTTP session, valid terminated strings, no proxy credentials.
        let session = Handle::new(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                null(),
                null(),
                0,
            )
        })?;
        session.option(
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
        )?;
        // SAFETY: timeouts belong to this live session and are finite milliseconds.
        success(unsafe { WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000) })?;
        let host = wide(&url.host);
        // SAFETY: host is terminated and the session outlives its connection.
        let connection =
            Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), url.port, 0) })?;
        let (get, path) = (wide("GET"), wide(&url.path));
        let flags = if url.secure { WINHTTP_FLAG_SECURE } else { 0 };
        // SAFETY: strings are terminated, optional pointers null; connection remains owned.
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                connection.0,
                get.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                flags,
            )
        })?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS,
        )?;
        request.option(
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
        )?;
        request.option(WINHTTP_OPTION_MAX_RESPONSE_HEADER_SIZE, 32 * 1024)?;
        if url.secure {
            request.option(WINHTTP_OPTION_ENABLE_FEATURE, WINHTTP_ENABLE_SSL_REVOCATION)?;
        }
        let headers = wide("Accept: application/octet-stream\r\nAccept-Encoding: identity\r\n");
        // SAFETY: no request body or context; synchronous send/receive on the worker only.
        success(unsafe {
            WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                null(),
                0,
                0,
                0,
            )
        })?;
        // SAFETY: synchronous receive on the same owned request, with no reserved state.
        success(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;
        Ok(Self {
            request,
            _connection: connection,
            _session: session,
        })
    }

    fn status(&self) -> io::Result<u32> {
        let (mut status, mut size) = (0u32, 4u32);
        // SAFETY: numeric status query writes into one DWORD and its size slot.
        success(unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut size,
                null_mut(),
            )
        })?;
        Ok(status)
    }

    fn location(&self) -> io::Result<String> {
        let mut buffer = [0u16; MAX_URL + 1];
        let mut bytes = std::mem::size_of_val(&buffer) as u32;
        // SAFETY: bounded UTF-16 output, no unbounded retry after an oversized header.
        success(unsafe {
            WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            )
        })?;
        if bytes as usize > std::mem::size_of_val(&buffer) || !bytes.is_multiple_of(2) {
            return Err(invalid());
        }
        let slice = &buffer[..bytes as usize / 2];
        let length = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        String::from_utf16(&slice[..length]).map_err(|_| invalid())
    }
}

impl Read for Response {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let mut read = 0u32;
        let len = u32::try_from(bytes.len()).map_err(|_| invalid())?;
        // SAFETY: synchronous call owns the writable buffer for the whole native read.
        success(unsafe {
            WinHttpReadData(self.request.0, bytes.as_mut_ptr().cast(), len, &mut read)
        })?;
        if read > len {
            return Err(invalid());
        }
        Ok(read as usize)
    }
}

pub(super) fn open(url: &str, plan: &Plan, cancel: &AtomicBool) -> Result<impl Read, Failure> {
    let mut next = url.to_owned();
    for hop in 0..=REDIRECTS {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let url = Url::parse(&next, plan)?;
        let response = Response::open(&url)?;
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let status = response.status()?;
        #[cfg(test)]
        eprintln!(
            "model response host={} path={} status={status}",
            url.host, url.path
        );
        match status {
            HTTP_STATUS_OK => return Ok(response),
            301 | 302 | 303 | 307 | 308 if hop < REDIRECTS => {
                next = url.redirect(response.location()?)?
            }
            _ => return Err(invalid().into()),
        }
    }
    Err(invalid().into())
}
