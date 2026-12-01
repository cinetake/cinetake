//! Explicit ordinary file paths only; never a Windows device or alternate stream.

use std::{io, path::Path};

pub(super) fn validate(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::path::{Component, Prefix};
        for component in path.components() {
            match component {
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(_)
                    | Prefix::UNC(_, _)
                    | Prefix::VerbatimDisk(_)
                    | Prefix::VerbatimUNC(_, _) => {}
                    _ => return Err(invalid()),
                },
                Component::Normal(name) => {
                    let units: Vec<_> = name.encode_wide().collect();
                    if units.contains(&(b':' as u16))
                        || units
                            .last()
                            .is_some_and(|last| *last == b'.' as u16 || *last == b' ' as u16)
                    {
                        return Err(invalid());
                    }
                    let name = name.to_string_lossy().to_uppercase();
                    let stem = name.split('.').next().unwrap_or_default();
                    if matches!(stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                        || ["COM", "LPT"].iter().any(|prefix| {
                            stem.strip_prefix(*prefix).is_some_and(|suffix| {
                                matches!(
                                    suffix,
                                    "1" | "2"
                                        | "3"
                                        | "4"
                                        | "5"
                                        | "6"
                                        | "7"
                                        | "8"
                                        | "9"
                                        | "¹"
                                        | "²"
                                        | "³"
                                )
                            })
                        })
                    {
                        return Err(invalid());
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "an explicit absolute ordinary file path is required",
    )
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_device_names_and_alternate_streams_are_rejected_before_open() {
        for path in [
            r"C:\owned\base.txt:trace",
            r"C:\owned\NUL.log",
            r"C:\owned\COM1",
            r"C:\owned\LPT¹.txt",
            r"C:\owned\trace.log.",
            r"C:\owned\trace.log ",
            r"\\.\NUL",
            r"\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy1\log",
        ] {
            assert!(
                validate(Path::new(path)).is_err(),
                "device or stream path was accepted"
            );
        }
        for path in [
            r"C:\owned\Запись.log",
            r"\\server\share\stage.log",
            r"\\?\C:\owned\stage.log",
            r"\\?\UNC\server\share\stage.log",
        ] {
            assert!(validate(Path::new(path)).is_ok());
        }
    }

    #[test]
    fn alternate_stream_request_never_modifies_or_adds_to_the_owned_existing_file() {
        let directory = tempfile::tempdir().unwrap();
        let existing = directory.path().join("owned.txt");
        std::fs::write(&existing, b"original").unwrap();
        let mut alternate = existing.as_os_str().to_owned();
        alternate.push(":trace");
        let alternate = std::path::PathBuf::from(alternate);
        assert!(crate::diagnostic_log::writer::open(&alternate).is_err());
        assert_eq!(std::fs::read(&existing).unwrap(), b"original");
        assert!(!alternate.exists());
        directory.close().unwrap();
    }
}
