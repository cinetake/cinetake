//! Scoped local still-image acquisition. No media-library publication or sidecars.
use std::path::PathBuf;
use std::sync::{Arc, atomic::AtomicBool};

use ct_model::MediaInfo;
use ct_render::ImageData;

#[cfg(any(windows, test))]
mod exif;

pub(super) struct Source {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) info: MediaInfo,
    /// Applied as an editable corner pin on each generated clip, not on media.
    pub(super) mirror_horizontal: bool,
    /// Premultiplied stored pixels, at most 384 by 384. The shared composition
    /// applies rotation and the clip's reflection, just as it does after Apply.
    pub(super) image: ImageData,
    #[cfg(windows)]
    pin: windows::Pin,
}

pub(super) fn load(path: PathBuf, cancel: &AtomicBool) -> Result<Arc<Source>, String> {
    #[cfg(windows)]
    {
        windows::load(path, cancel)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, cancel);
        Err("Screenshot tutorial source pinning currently requires Windows".into())
    }
}

impl Source {
    pub(super) fn validate(&self) -> Result<(), String> {
        #[cfg(windows)]
        {
            self.pin
                .validate()
                .map_err(|error| windows::detail("Source changed", error))
        }
        #[cfg(not(windows))]
        {
            Err("Screenshot tutorial source pinning currently requires Windows".into())
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use ct_media::VideoDecoder;
    use ct_model::MediaKind;
    use std::fs::{self, File, Metadata};
    use std::io::{self, Read};
    use std::os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    };
    use std::path::{Component, Path, Prefix};
    use std::sync::atomic::Ordering;
    use std::time::SystemTime;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DEVICE, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_DISK,
        GetDriveTypeW, GetFileType,
    };

    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    const MAX_EDGE: u32 = 8192;
    const MAX_PIXELS: u64 = 32_000_000;
    const PREVIEW: u32 = 384;
    const FORBIDDEN: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_DEVICE
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

    pub(super) fn detail(context: &str, error: impl std::fmt::Display) -> String {
        // Native errors can include the full path; keep UI diagnostics bounded.
        format!("{context}: {error}").chars().take(512).collect()
    }
    fn invalid(message: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, message)
    }
    fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
        if cancel.load(Ordering::Relaxed) {
            Err("Screenshot analysis cancelled".into())
        } else {
            Ok(())
        }
    }

    #[derive(PartialEq, Eq)]
    struct Observation {
        bytes: u64,
        modified: SystemTime,
        created: SystemTime,
    }
    impl Observation {
        fn of(meta: &Metadata) -> io::Result<Self> {
            Ok(Self {
                bytes: meta.len(),
                modified: meta.modified()?,
                created: meta.created()?,
            })
        }
    }
    struct Ancestor {
        path: PathBuf,
        file: File,
        identity: same_file::Handle,
    }
    pub(super) struct Pin {
        supplied: PathBuf,
        canonical: PathBuf,
        file: File,
        identity: same_file::Handle,
        observed: Observation,
        ancestors: Vec<Ancestor>,
    }
    impl Pin {
        fn open(path: PathBuf, cancel: &AtomicBool) -> Result<Self, String> {
            let drive = check_path(&path).map_err(|e| detail("Source path", e))?;
            let parent = path.parent().ok_or("Source has no parent directory")?;
            let mut ancestors = Vec::new();
            for ancestor in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
                cancelled(cancel)?;
                let file =
                    open_node(ancestor, true).map_err(|e| detail("Pin source directory", e))?;
                require_kind(&file, true).map_err(|e| detail("Source directory", e))?;
                let identity = same_file::Handle::from_file(
                    file.try_clone()
                        .map_err(|e| detail("Pin directory identity", e))?,
                )
                .map_err(|e| detail("Directory identity", e))?;
                ancestors.push(Ancestor {
                    path: ancestor.to_owned(),
                    file,
                    identity,
                });
                cancelled(cancel)?;
            }
            let file = open_node(&path, false).map_err(|e| detail("Pin screenshot", e))?;
            let meta = require_kind(&file, false).map_err(|e| detail("Screenshot file", e))?;
            if meta.len() == 0 || meta.len() > MAX_BYTES {
                return Err("Screenshot must contain 1 byte to 32 MiB".into());
            }
            let observed = Observation::of(&meta).map_err(|e| detail("Screenshot metadata", e))?;
            let identity = same_file::Handle::from_file(
                file.try_clone()
                    .map_err(|e| detail("Pin file identity", e))?,
            )
            .map_err(|e| detail("File identity", e))?;
            cancelled(cancel)?;
            let canonical = fs::canonicalize(&path).map_err(|e| detail("Resolve screenshot", e))?;
            if check_path(&canonical).map_err(|e| detail("Resolved screenshot path", e))? != drive {
                return Err("Redirected source drives are unsupported".into());
            }
            let pin = Self {
                supplied: path,
                canonical,
                file,
                identity,
                observed,
                ancestors,
            };
            pin.validate().map_err(|e| detail("Verify source pin", e))?;
            cancelled(cancel)?;
            Ok(pin)
        }
        pub(super) fn validate(&self) -> io::Result<()> {
            // Recheck handles and names from root to leaf, including reparse flags.
            for ancestor in &self.ancestors {
                require_kind(&ancestor.file, true)?;
                let current = open_node(&ancestor.path, true)?;
                require_kind(&current, true)?;
                if same_file::Handle::from_file(current)? != ancestor.identity {
                    return Err(invalid("a source directory changed identity"));
                }
            }
            let meta = require_kind(&self.file, false)?;
            if Observation::of(&meta)? != self.observed {
                return Err(invalid("screenshot bytes or timestamps changed"));
            }
            for path in [&self.supplied, &self.canonical] {
                check_path(path)?;
                let current = open_node(path, false)?;
                require_kind(&current, false)?;
                if same_file::Handle::from_file(current)? != self.identity {
                    return Err(invalid("screenshot path changed identity"));
                }
            }
            Ok(())
        }
        fn read(&mut self, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
            let mut bytes = vec![0; self.observed.bytes as usize];
            for block in bytes.chunks_mut(64 * 1024) {
                cancelled(cancel)?;
                self.file
                    .read_exact(block)
                    .map_err(|e| detail("Read screenshot", e))?;
                cancelled(cancel)?;
            }
            let mut extra = [0];
            if self
                .file
                .read(&mut extra)
                .map_err(|e| detail("Read screenshot end", e))?
                != 0
            {
                return Err("Screenshot grew after admission".into());
            }
            cancelled(cancel)?;
            self.validate()
                .map_err(|e| detail("Verify screenshot read", e))?;
            Ok(bytes)
        }
    }

    pub(super) fn load(path: PathBuf, cancel: &AtomicBool) -> Result<Arc<Source>, String> {
        cancelled(cancel)?;
        let mut pin = Pin::open(path, cancel)?;
        let bytes = pin.read(cancel)?;
        let header = header(&pin.canonical, &bytes, cancel)?;
        dimensions(header.size)?;
        drop(bytes);
        cancelled(cancel)?;
        let mut info =
            ct_media::probe(&pin.canonical).map_err(|e| detail("Probe screenshot", e))?;
        cancelled(cancel)?;
        if info.kind() != Some(MediaKind::Image) || info.video.len() != 1 || !info.audio.is_empty()
        {
            return Err("Source must be one ordinary still image without audio".into());
        }
        let stream = &mut info.video[0];
        if stream.codec != header.codec
            || [stream.width, stream.height] != header.size
            || info.file_size != pin.observed.bytes
        {
            return Err(
                "Probed image dimensions or codec disagree with the bounded file header".into(),
            );
        }
        dimensions([stream.width, stream.height])?;
        if let Some(orientation) = header.orientation {
            // JPEG EXIF can exist only as decoded-frame side data. Retain it in
            // ordinary saved media metadata without changing the source bytes.
            stream.rotation = orientation.rotation;
        }
        pin.validate()
            .map_err(|e| detail("Source changed before decode", e))?;
        cancelled(cancel)?;
        let mut decoder = VideoDecoder::open(&pin.canonical, Some(stream.index))
            .map_err(|e| detail("Open screenshot decoder", e))?;
        cancelled(cancel)?;
        if decoder.source_size() != (stream.width, stream.height) {
            return Err("Image size changed between probe and decode".into());
        }
        decoder.set_max_output_size(Some((PREVIEW, PREVIEW)));
        decoder.set_premultiplied(true);
        let frame = decoder
            .next_frame()
            .map_err(|e| detail("Decode screenshot", e))?
            .ok_or("Screenshot contains no decoded frame")?;
        cancelled(cancel)?;
        if decoder
            .next_frame()
            .map_err(|e| detail("Check still-image end", e))?
            .is_some()
        {
            return Err("Animated or multiple-frame images are unsupported".into());
        }
        cancelled(cancel)?;
        drop(decoder);
        let (width, height, rgba) = thumbnail(frame, stream.rotation)?;
        pin.validate()
            .map_err(|e| detail("Source changed during analysis", e))?;
        cancelled(cancel)?;
        let name = pin
            .supplied
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        let serial = ImageData::next_serial();
        Ok(Arc::new(Source {
            path: pin.canonical.clone(),
            name,
            info,
            mirror_horizontal: header
                .orientation
                .is_some_and(|value| value.mirror_horizontal),
            image: ImageData {
                key: serial,
                serial,
                width,
                height,
                rgba: Arc::new(rgba),
            },
            pin,
        }))
    }

    fn thumbnail(
        frame: ct_media::VideoFrame,
        rotation: i32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let (w, h) = (frame.width, frame.height);
        if w == 0
            || h == 0
            || w > PREVIEW
            || h > PREVIEW
            || frame.rgba.len() != w as usize * h as usize * 4
        {
            return Err("Decoder returned an invalid or oversized screenshot preview".into());
        }
        if !matches!(rotation.rem_euclid(360), 0 | 90 | 180 | 270) {
            return Err("Unsupported screenshot orientation".into());
        }
        // Preview feeds these pixels to build_scene with the same media rotation
        // as the inserted clip. Rotating here as well would apply it twice.
        Ok((w, h, frame.rgba))
    }

    struct Header {
        size: [u32; 2],
        codec: &'static str,
        orientation: Option<super::exif::Orientation>,
    }
    fn dimensions([w, h]: [u32; 2]) -> Result<(), String> {
        if w == 0
            || h == 0
            || w > MAX_EDGE
            || h > MAX_EDGE
            || u64::from(w) * u64::from(h) > MAX_PIXELS
        {
            Err("Screenshot dimensions exceed 8192 per edge or 32 million pixels".into())
        } else {
            Ok(())
        }
    }
    fn header(path: &Path, bytes: &[u8], cancel: &AtomicBool) -> Result<Header, String> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (size, codec, orientation) = match ext.as_str() {
            "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => (png(bytes, cancel)?, "png", None),
            "jpg" | "jpeg" if bytes.starts_with(&[0xff, 0xd8, 0xff]) => {
                let (size, orientation) = jpeg(bytes, cancel)?;
                (size, "mjpeg", orientation)
            }
            "bmp" if bytes.starts_with(b"BM") => (bmp(bytes)?, "bmp", None),
            _ => {
                return Err(
                    "Choose a PNG, JPEG or BMP file with its matching image signature".into(),
                );
            }
        };
        Ok(Header {
            size,
            codec,
            orientation,
        })
    }
    fn png(b: &[u8], cancel: &AtomicBool) -> Result<[u32; 2], String> {
        let mut at = 8usize;
        let mut size = None;
        let mut data = false;
        while at < b.len() {
            cancelled(cancel)?;
            let head = b.get(at..at + 8).ok_or("Truncated PNG chunk")?;
            let length = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
            let end = at
                .checked_add(12)
                .and_then(|v| v.checked_add(length))
                .filter(|&v| v <= b.len())
                .ok_or("Truncated PNG payload")?;
            let kind = &head[4..8];
            if at == 8 && (kind != b"IHDR" || length != 13) {
                return Err("PNG must begin with a 13-byte IHDR".into());
            }
            match kind {
                b"IHDR" => {
                    if size.is_some() || length != 13 {
                        return Err("Duplicate or invalid PNG header".into());
                    }
                    let dims = [
                        u32::from_be_bytes(b[at + 8..at + 12].try_into().unwrap()),
                        u32::from_be_bytes(b[at + 12..at + 16].try_into().unwrap()),
                    ];
                    dimensions(dims)?;
                    size = Some(dims);
                }
                b"acTL" | b"fcTL" | b"fdAT" => return Err("Animated PNG is unsupported".into()),
                b"IDAT" => data = true,
                b"IEND" => {
                    if length != 0 || !data || end != b.len() {
                        return Err("Invalid PNG end".into());
                    }
                    return size.ok_or_else(|| "PNG has no dimensions".into());
                }
                _ => {}
            }
            at = end;
        }
        Err("PNG has no complete IEND".into())
    }
    fn jpeg(
        b: &[u8],
        cancel: &AtomicBool,
    ) -> Result<([u32; 2], Option<super::exif::Orientation>), String> {
        let mut at = 2usize;
        let mut size = None;
        let mut orientation = None;
        let mut scan = false;
        while at < b.len() {
            cancelled(cancel)?;
            if b[at] != 0xff {
                return Err("Invalid JPEG marker boundary".into());
            }
            while b.get(at) == Some(&0xff) {
                at += 1;
            }
            let marker = *b.get(at).ok_or("Truncated JPEG marker")?;
            at += 1;
            if marker == 0xd9 {
                if at != b.len() || !scan {
                    return Err("JPEG must end after one complete image".into());
                }
                return size
                    .map(|size| (size, orientation))
                    .ok_or_else(|| "JPEG has no dimensions".into());
            }
            if marker == 0 || marker == 0xd8 || matches!(marker, 0xd0..=0xd7 | 0x01 | 0xdc) {
                return Err("Unsupported JPEG marker or dynamic dimensions".into());
            }
            let raw = b.get(at..at + 2).ok_or("Truncated JPEG marker length")?;
            let length = u16::from_be_bytes(raw.try_into().unwrap()) as usize;
            let end = at
                .checked_add(length)
                .filter(|&v| length >= 2 && v <= b.len())
                .ok_or("Truncated JPEG marker payload")?;
            if marker == 0xe1
                && let Some(value) = super::exif::orientation(&b[at + 2..end])
                    .map_err(|_| "Unsupported screenshot orientation")?
            {
                if orientation.is_some_and(|known| known != value) {
                    return Err("Unsupported screenshot orientation".into());
                }
                orientation = Some(value);
            }
            if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                if !matches!(marker, 0xc0..=0xc2) || size.is_some() || length < 8 || b[at + 2] != 8
                {
                    return Err(
                        "Only one 8-bit baseline or progressive JPEG frame is supported".into(),
                    );
                }
                let dims = [
                    u16::from_be_bytes(b[at + 5..at + 7].try_into().unwrap()) as u32,
                    u16::from_be_bytes(b[at + 3..at + 5].try_into().unwrap()) as u32,
                ];
                dimensions(dims)?;
                size = Some(dims);
            }
            at = end;
            if marker == 0xda {
                if size.is_none() {
                    return Err("JPEG scan precedes bounded dimensions".into());
                }
                scan = true;
                while at < b.len() {
                    if at.is_multiple_of(65536) {
                        cancelled(cancel)?;
                    }
                    if b[at] != 0xff {
                        at += 1;
                        continue;
                    }
                    let start = at;
                    while b.get(at) == Some(&0xff) {
                        at += 1;
                    }
                    let code = *b.get(at).ok_or("Truncated JPEG entropy data")?;
                    if code == 0 || matches!(code, 0xd0..=0xd7) {
                        at += 1;
                    } else {
                        at = start;
                        break;
                    }
                }
            }
        }
        Err("JPEG has no complete end marker".into())
    }
    fn bmp(b: &[u8]) -> Result<[u32; 2], String> {
        let head = b.get(..26).ok_or("Truncated BMP header")?;
        let dib = u32::from_le_bytes(head[14..18].try_into().unwrap());
        if !matches!(dib, 12 | 40 | 52 | 56 | 108 | 124) {
            return Err("Unsupported BMP DIB header".into());
        }
        let offset = u32::from_le_bytes(head[10..14].try_into().unwrap()) as usize;
        if offset < 14 + dib as usize || offset >= b.len() {
            return Err("Invalid BMP pixel offset".into());
        }
        let dims = match dib {
            12 => [
                u16::from_le_bytes(head[18..20].try_into().unwrap()) as u32,
                u16::from_le_bytes(head[20..22].try_into().unwrap()) as u32,
            ],
            40 | 52 | 56 | 108 | 124 => {
                let h = b.get(..14 + dib as usize).ok_or("Truncated BMP DIB")?;
                let compression = u32::from_le_bytes(h[30..34].try_into().unwrap());
                if !matches!(compression, 0..=3 | 6) {
                    return Err("Embedded or unsupported BMP compression".into());
                }
                let w = i32::from_le_bytes(h[18..22].try_into().unwrap());
                let height = i32::from_le_bytes(h[22..26].try_into().unwrap());
                if w <= 0 {
                    return Err("BMP width must be positive".into());
                }
                [w as u32, height.unsigned_abs()]
            }
            _ => return Err("Unsupported BMP DIB header".into()),
        };
        dimensions(dims)?;
        Ok(dims)
    }

    fn check_path(path: &Path) -> io::Result<u8> {
        if !path.is_absolute()
            || path.as_os_str().encode_wide().count() > 32760
            || path.to_str().is_none()
        {
            return Err(invalid("expected an absolute local Unicode disk path"));
        }
        let mut parts = path.components();
        let drive = match parts.next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) if d.is_ascii_alphabetic() => {
                    d.to_ascii_uppercase()
                }
                _ => return Err(invalid("network and device paths are unsupported")),
            },
            _ => return Err(invalid("expected a local drive-letter path")),
        };
        if !matches!(parts.next(), Some(Component::RootDir)) {
            return Err(invalid("drive-relative path"));
        }
        for (index, part) in parts.enumerate() {
            let Component::Normal(name) = part else {
                return Err(invalid("parent traversal is unsupported"));
            };
            let name = name.to_str().ok_or_else(|| invalid("non-Unicode path"))?;
            if index >= 128 || name.is_empty() || name.ends_with(['.', ' '])
                // Native image2 opening exposes no pattern_type override here.
                // Refuse printf patterns rather than discover unselected files.
                || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*%".contains(c))
            {
                return Err(invalid("unsupported source path component"));
            }
            let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
            let numbered = stem
                .strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT"))
                .is_some_and(|s| {
                    let mut chars = s.chars();
                    matches!(
                        chars.next(),
                        Some('1'..='9' | '\u{00b9}' | '\u{00b2}' | '\u{00b3}')
                    ) && chars.next().is_none()
                });
            if numbered
                || matches!(
                    stem.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
            {
                return Err(invalid("device names are unsupported"));
            }
        }
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        // SAFETY: fixed NUL-terminated drive root. Reject remote/unknown drives.
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
            return Err(invalid("source drive is not an available local disk"));
        }
        Ok(drive)
    }
    fn open_node(path: &Path, directory: bool) -> io::Result<File> {
        // Directory WRITE sharing permits normal Save/Export child publication;
        // neither directory nor payload can be deleted/replaced while pinned.
        fs::OpenOptions::new()
            .read(true)
            .share_mode(if directory {
                FILE_SHARE_READ | FILE_SHARE_WRITE
            } else {
                FILE_SHARE_READ
            })
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }
    fn require_kind(file: &File, directory: bool) -> io::Result<Metadata> {
        // SAFETY: File owns this handle throughout the call.
        if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
            return Err(invalid("source must be a regular disk object"));
        }
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FORBIDDEN != 0
            || (directory && !metadata.is_dir())
            || (!directory && !metadata.is_file())
        {
            return Err(invalid(
                "reparse, device, offline or unexpected source object",
            ));
        }
        Ok(metadata)
    }
}
