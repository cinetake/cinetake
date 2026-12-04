//! Optional background checks for newer Windows releases.
use crossbeam_channel::{Receiver, TryRecvError};
use ct_i18n::tr;
use egui::{Context, Id, Modal};

#[cfg(any(test, windows))]
use semver::Version;

#[cfg(windows)]
const FEED_URL: Option<&str> = option_env!("CINETAKE_UPDATE_FEED_URL");
#[cfg(not(windows))]
const FEED_URL: Option<&str> = None;

#[derive(Debug, PartialEq, Eq)]
struct Release {
    version: String,
    url: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Failure {
    Unconfigured,
    CheckFailed,
}

type Outcome = Result<Option<Release>, Failure>;

pub(crate) fn configured() -> bool {
    FEED_URL.is_some()
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) open: bool,
    attempted: bool,
    notify: bool,
    pending: Option<Receiver<Outcome>>,
    result: Option<Outcome>,
}

impl State {
    pub(crate) fn check_manually(&mut self, ctx: &Context) {
        self.open = true;
        self.notify = false;
        if self.pending.is_none() {
            self.start(ctx);
        }
    }

    /// Starts the one automatic check of this session. The caller checks the
    /// user's opt-in; a build without a feed never contacts anything.
    pub(crate) fn check_automatically(&mut self, ctx: &Context) {
        if configured() && !self.attempted {
            self.notify = true;
            self.start(ctx);
        }
    }

    fn start(&mut self, ctx: &Context) {
        self.start_from(ctx, FEED_URL);
    }

    fn start_from(&mut self, ctx: &Context, feed: Option<&'static str>) {
        self.attempted = true;
        self.result = None;
        let Some(url) = feed else {
            self.result = Some(Err(Failure::Unconfigured));
            return;
        };

        let (sender, receiver) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let result = check(url);
                let _ = sender.send(result);
                ctx.request_repaint();
            });
        match worker {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => {
                log::debug!("could not start update check: {error}");
                self.result = Some(Err(Failure::CheckFailed));
            }
        }
    }

    pub(crate) fn poll(&mut self) -> Option<&str> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(Failure::CheckFailed),
        };
        self.pending = None;
        self.result = Some(result);
        match &self.result {
            Some(Ok(Some(release))) if self.notify => Some(&release.version),
            _ => None,
        }
    }

    pub(crate) fn show(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        let mut close = false;
        let modal = Modal::new(Id::new("update_check")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.heading(tr("action-check-for-updates"));
            ui.label(ct_i18n::tr!(
                "about-version",
                version = ct_brand::APP_VERSION
            ));
            match &self.result {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("updates-checking"));
                    });
                }
                Some(Ok(Some(release))) => {
                    ui.label(ct_i18n::tr!(
                        "updates-available",
                        version = release.version.as_str()
                    ));
                    ui.hyperlink_to(tr("updates-open-release"), &release.url);
                }
                Some(Ok(None)) => {
                    ui.label(tr("updates-current"));
                }
                Some(Err(Failure::Unconfigured)) => {
                    ui.label(tr("updates-unconfigured"));
                }
                Some(Err(Failure::CheckFailed)) => {
                    ui.label(tr("updates-failed"));
                }
            }
            close = ui.button(tr("dialog-ok")).clicked();
        });
        if close || modal.should_close() {
            self.open = false;
        }
    }
}

#[cfg(any(test, windows))]
fn https_url(url: &str) -> bool {
    let Some((host, path)) = url
        .strip_prefix("https://")
        .and_then(|url| url.split_once('/'))
    else {
        return false;
    };
    url.len() <= 2048
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
        && path
            .bytes()
            .all(|c| c.is_ascii_graphic() && !matches!(c, b'\\' | b'#'))
}

#[cfg(any(test, windows))]
fn read_release(body: &[u8], current: &str) -> Outcome {
    #[derive(serde::Deserialize)]
    struct Manifest {
        version: String,
        release_url: String,
    }

    let manifest: Manifest = serde_json::from_slice(body).map_err(|_| Failure::CheckFailed)?;
    let candidate = Version::parse(&manifest.version).map_err(|_| Failure::CheckFailed)?;
    let current = Version::parse(current).map_err(|_| Failure::CheckFailed)?;
    if !https_url(&manifest.release_url) {
        return Err(Failure::CheckFailed);
    }
    if candidate.cmp_precedence(&current).is_le()
        || (current.pre.is_empty() && !candidate.pre.is_empty())
    {
        return Ok(None);
    }

    Ok(Some(Release {
        version: manifest.version,
        url: manifest.release_url,
    }))
}

#[cfg(windows)]
fn fetch_manifest(url: &crate::win_http::Url) -> std::io::Result<Vec<u8>> {
    use crate::win_http::Response;
    use std::io::{self, Read};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Networking::WinHttp::HTTP_STATUS_OK;

    const MAX_BODY: usize = 8192;
    let mut response = Response::open(url, "Cinetake-Updater/1", "application/json", [5000; 4])?;
    if response.status()? != HTTP_STATUS_OK {
        return Err(io::Error::other("update feed returned a non-200 response"));
    }

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut body = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "update response timed out",
            ));
        }
        let size = response.read(&mut buffer)?;
        if size == 0 {
            return Ok(body);
        }
        if body.len() + size > MAX_BODY {
            return Err(io::Error::other("update response is too large"));
        }
        body.extend_from_slice(&buffer[..size]);
    }
}

#[cfg(windows)]
fn check(url: &str) -> Outcome {
    if !https_url(url) {
        return Err(Failure::Unconfigured);
    }
    let url = crate::win_http::Url::parse(url).map_err(|_| Failure::Unconfigured)?;
    let body = fetch_manifest(&url).map_err(|error| {
        log::debug!("update check failed: {error}");
        Failure::CheckFailed
    })?;
    read_release(&body, ct_brand::APP_VERSION)
}

#[cfg(not(windows))]
fn check(_url: &str) -> Outcome {
    Err(Failure::Unconfigured)
}

#[cfg(test)]
mod tests;
