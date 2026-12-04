//! Pinned optional model downloads shared by the caption and background removal setups.
//!
//! A download fetches exactly the pinned files of one publisher into a fresh owned
//! staging folder, checks every byte count and SHA-256, and publishes the complete
//! folder with one same-volume no-replace rename into a parent folder the person
//! chose. Nothing starts without an explicit request; opening a setup contacts
//! nothing. Failures are reported as message keys (`cap-model-download-*`) that each
//! setup maps to its own wording, or as short I/O descriptions.
#![cfg_attr(not(windows), allow(dead_code))]
#[cfg(windows)]
mod http;
#[cfg(windows)]
mod transfer;
#[cfg(all(test, windows))]
pub(crate) use http::parse_url;
#[cfg(windows)]
pub(crate) use transfer::download;

/// One file with its exact size and SHA-256.
#[derive(Clone, Debug)]
pub(crate) struct Pin {
    pub(crate) name: &'static str,
    pub(crate) url: String,
    pub(crate) bytes: u64,
    pub(crate) sha: String,
}

/// The hosts a publisher's files and redirects may come from (HTTPS on port 443).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Publisher {
    /// `huggingface.co`, its subdomains and the `*.hf.co` CDN.
    HuggingFace,
    /// A GitHub release asset: `github.com` and its release asset hosts.
    GitHubRelease,
}

impl Publisher {
    pub(crate) fn allows(self, host: &str) -> bool {
        match self {
            Self::HuggingFace => {
                host == "huggingface.co"
                    || host.ends_with(".huggingface.co")
                    || host.ends_with(".hf.co")
            }
            Self::GitHubRelease => matches!(
                host,
                "github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
            ),
        }
    }
}

/// What one download fetches and where it publishes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Request<'a> {
    /// Name of the new folder created in the chosen parent folder.
    pub(crate) directory: &'static str,
    /// Name prefix of the owned staging folder next to it.
    pub(crate) stage_prefix: &'static str,
    pub(crate) user_agent: &'static str,
    pub(crate) publisher: Publisher,
    pub(crate) pins: &'a [Pin],
    /// Tests only: also accepts plain HTTP from 127.0.0.1.
    #[cfg(test)]
    pub(crate) loopback: bool,
}

#[derive(Debug)]
pub(crate) enum Failure {
    Cancelled,
    Other(String),
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Self::Other(error.to_string().chars().take(512).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::Publisher;

    #[test]
    fn publishers_accept_only_their_hosts() {
        for host in [
            "huggingface.co",
            "cdn-lfs.huggingface.co",
            "cas-bridge.xethub.hf.co",
        ] {
            assert!(Publisher::HuggingFace.allows(host), "{host}");
            assert!(!Publisher::GitHubRelease.allows(host), "{host}");
        }
        for host in [
            "github.com",
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        ] {
            assert!(Publisher::GitHubRelease.allows(host), "{host}");
            assert!(!Publisher::HuggingFace.allows(host), "{host}");
        }
        for host in [
            "evil-github.com",
            "github.com.example",
            "raw.githubusercontent.com",
            "gist.github.com",
            "huggingface.co.example",
            "",
        ] {
            assert!(!Publisher::GitHubRelease.allows(host), "{host}");
            assert!(!Publisher::HuggingFace.allows(host), "{host}");
        }
    }
}
