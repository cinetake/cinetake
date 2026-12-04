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

/// Package version for a portable build, or the workspace version in development.
pub const APP_VERSION: &str = match option_env!("CINETAKE_PACKAGE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Label for unpackaged development builds.
pub const APP_CHANNEL: Option<&str> = match option_env!("CINETAKE_PACKAGE_VERSION") {
    Some(_) => None,
    None => Some("alpha"),
};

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
    match APP_CHANNEL {
        Some(channel) => format!("{APP_NAME} {APP_VERSION} ({channel})"),
        None => format!("{APP_NAME} {APP_VERSION}"),
    }
}

/// Application icon as a Windows ICO file with PNG-compressed images
/// (16 to 256 pixels). The design source lives in `docs/design/cinetake-schnitt-c`.
pub const APP_ICON_ICO: &[u8] = include_bytes!("../assets/app-icon.ico");

/// One image of an ICO file, as stored in its directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconImage<'a> {
    /// Edge length in pixels (the directory stores 256 as 0).
    pub size: u32,
    /// Bits per pixel.
    pub bit_count: u16,
    /// The stored image: PNG or a DIB without its file header.
    pub data: &'a [u8],
}

/// Lists the square images of an ICO file, or `None` when the directory is invalid.
pub fn icon_images(ico: &[u8]) -> Option<Vec<IconImage<'_>>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    if u16_at(0)? != 0 || u16_at(2)? != 1 {
        return None;
    }
    let count = usize::from(u16_at(4)?);
    let mut images = Vec::with_capacity(count);
    for index in 0..count {
        let entry = 6 + 16 * index;
        let edge = |at: usize| match *ico.get(at)? {
            0 => Some(256),
            size => Some(u32::from(size)),
        };
        let (width, height) = (edge(entry)?, edge(entry + 1)?);
        let length = usize::try_from(u32_at(entry + 8)?).ok()?;
        let offset = usize::try_from(u32_at(entry + 12)?).ok()?;
        let data = ico.get(offset..offset.checked_add(length)?)?;
        if width != height || data.is_empty() {
            return None;
        }
        images.push(IconImage {
            size: width,
            bit_count: u16_at(entry + 6)?,
            data,
        });
    }
    (!images.is_empty()).then_some(images)
}

/// The PNG of the application icon closest to `size` pixels, preferring larger images.
pub fn app_icon_png(size: u32) -> &'static [u8] {
    let images = icon_images(APP_ICON_ICO).expect("embedded application icon is valid");
    images
        .iter()
        .filter(|image| image.size >= size)
        .min_by_key(|image| image.size)
        .or_else(|| images.iter().max_by_key(|image| image.size))
        .expect("embedded application icon has images")
        .data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_holds_png_images_from_16_to_256_pixels() {
        let images = icon_images(APP_ICON_ICO).unwrap();
        let sizes: Vec<u32> = images.iter().map(|image| image.size).collect();
        assert!(sizes.contains(&16) && sizes.contains(&32) && sizes.contains(&256));
        for image in &images {
            assert!(
                image.data.starts_with(b"\x89PNG\r\n\x1a\n"),
                "{}",
                image.size
            );
            assert_eq!(image.bit_count, 32);
        }
        assert_eq!(app_icon_png(256).len(), images.last().unwrap().data.len());
        assert!(app_icon_png(4096).starts_with(b"\x89PNG"));
    }

    #[test]
    fn icon_directory_refuses_truncated_or_foreign_data() {
        assert_eq!(icon_images(b""), None);
        assert_eq!(icon_images(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(icon_images(&APP_ICON_ICO[..40]), None);
        let mut cursor = APP_ICON_ICO.to_vec();
        cursor[2] = 2;
        assert_eq!(icon_images(&cursor), None);
    }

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
