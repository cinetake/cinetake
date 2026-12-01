//! Product identity.
//!
//! Every user-visible name, identifier and file extension derives from the constants
//! below, so a rename touches only this file (plus the binary names in
//! `ct-app/Cargo.toml` and the package name in `tools/package.ps1`).

/// Human-readable product name.
pub const APP_NAME: &str = "Cinetake";

/// Lower-case identifier used for config/data directories and the executable.
pub const APP_ID: &str = "cinetake";

/// Qualifier/organization used by platform directory conventions.
pub const APP_QUALIFIER: &str = "org";
pub const APP_ORGANIZATION: &str = "Cinetake";

/// Earlier (organization, name) pairs of the product, newest first. Settings and
/// autosaves left in their platform folders are taken over.
pub const PREVIOUS_NAMES: &[(&str, &str)] = &[("Camtopia", "Camtopia")];

/// Product version (taken from the workspace manifest).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Release channel shown in the UI until the first stable release.
pub const APP_CHANNEL: &str = "alpha";

/// Project file extension (without the dot).
pub const PROJECT_EXT: &str = "ctproj";

/// Cursor/input sidecar file written next to every recording (without the dot).
pub const CURSOR_EXT: &str = "ctcursor";

/// Packed project archive (project + media) extension (without the dot).
pub const PACKAGE_EXT: &str = "ctpack";

/// Companion product whose scene packages this application imports. Shown in the
/// About dialog; the package format itself stays brand-neutral.
pub const COMPANION_NAME: &str = "Cineplot";

/// Website of the companion product (opened only when the user clicks the link).
pub const COMPANION_URL: &str = "https://cineplot.ai";

/// SPDX license identifier of the application.
pub const LICENSE_SPDX: &str = "GPL-3.0-or-later";

/// Full display title, e.g. "Cinetake 0.1.0 (alpha)".
pub fn display_title() -> String {
    format!("{APP_NAME} {APP_VERSION} ({APP_CHANNEL})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_have_no_leading_dot() {
        for ext in [PROJECT_EXT, CURSOR_EXT, PACKAGE_EXT] {
            assert!(!ext.starts_with('.'), "{ext}");
            assert!(ext.chars().all(|c| c.is_ascii_lowercase()), "{ext}");
        }
    }

    #[test]
    fn app_id_is_lowercase_ascii() {
        assert!(APP_ID.chars().all(|c| c.is_ascii_lowercase()));
        assert_eq!(APP_ID, APP_NAME.to_ascii_lowercase());
    }

    #[test]
    fn previous_names_differ_from_the_current_one() {
        for (organization, name) in PREVIOUS_NAMES {
            assert_ne!((*organization, *name), (APP_ORGANIZATION, APP_NAME));
        }
    }

    #[test]
    fn companion_url_is_https_and_differs_from_the_product() {
        assert!(COMPANION_URL.starts_with("https://"), "{COMPANION_URL}");
        assert_ne!(COMPANION_NAME, APP_NAME);
    }

    #[test]
    fn display_title_contains_version() {
        assert!(display_title().contains(APP_VERSION));
    }
}
