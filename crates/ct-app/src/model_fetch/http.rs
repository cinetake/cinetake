//! Publisher allowlists and bounded HTTPS redirects.
use super::{Failure, Request};
use crate::win_http::{Response, Url};
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Networking::WinHttp::HTTP_STATUS_OK;

const REDIRECTS: usize = 5;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "cap-model-download-network-error",
    )
}

pub(crate) fn parse_url(text: &str, request: &Request<'_>) -> io::Result<Url> {
    let url = Url::parse(text)?;
    let allowed = url.secure && url.port == 443 && request.publisher.allows(&url.host);
    #[cfg(test)]
    let allowed = allowed || (request.loopback && !url.secure && url.host == "127.0.0.1");
    if allowed { Ok(url) } else { Err(invalid()) }
}

pub(super) fn open(
    url: &str,
    request: &Request<'_>,
    cancel: &AtomicBool,
) -> Result<impl Read, Failure> {
    let mut next = url.to_owned();
    for hop in 0..=REDIRECTS {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let url = parse_url(&next, request)?;
        let response = Response::open(
            &url,
            request.user_agent,
            "application/octet-stream",
            [10_000, 10_000, 10_000, 15_000],
        )?;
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
