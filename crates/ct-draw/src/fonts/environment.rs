//! Fingerprint input from the renderer's actual shared font database.
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::PathBuf;

use cosmic_text::{Family, FontSystem, Style};
use fontdb::Source;

fn write_part(output: &mut impl Write, mut value: &[u8]) -> io::Result<()> {
    // Unlike Write::write_all, propagate Interrupted: a digest writer uses it
    // for explicit cancellation, and retrying it would never retire the work.
    while !value.is_empty() {
        let count = output.write(value)?;
        if count == 0 || count > value.len() {
            return Err(io::Error::from(io::ErrorKind::WriteZero));
        }
        value = &value[count..];
    }
    Ok(())
}

fn number(output: &mut impl Write, value: u64) -> io::Result<()> {
    write_part(output, &value.to_le_bytes())
}

fn bytes(output: &mut impl Write, value: &[u8]) -> io::Result<()> {
    number(output, value.len() as u64)?;
    write_part(output, value)
}

fn system_environment(system: &FontSystem, output: &mut impl Write) -> io::Result<Vec<PathBuf>> {
    bytes(output, b"ct-draw-font-environment-v1")?;
    bytes(output, system.locale().as_bytes())?;
    let database = system.db();
    for family in [
        Family::Serif,
        Family::SansSerif,
        Family::Cursive,
        Family::Fantasy,
        Family::Monospace,
    ] {
        bytes(output, database.family_name(&family).as_bytes())?;
    }
    number(output, database.len() as u64)?;
    let mut files = BTreeSet::new();
    // Database order matters when equally matching faces compete. Include all
    // candidates and their actual bytes, not only family names or file stamps.
    for face in database.faces() {
        number(output, u64::from(face.index))?;
        bytes(output, face.post_script_name.as_bytes())?;
        number(output, face.families.len() as u64)?;
        for (family, language) in &face.families {
            bytes(output, family.as_bytes())?;
            // The dependency's exact enum identity is tied to this renderer
            // build; retain distinctions such as Latin/Cyrillic locale variants.
            number(output, *language as u64)?;
        }
        number(output, u64::from(face.weight.0))?;
        number(output, u64::from(face.stretch.to_number()))?;
        number(
            output,
            match face.style {
                Style::Normal => 0,
                Style::Italic => 1,
                Style::Oblique => 2,
            },
        )?;
        number(output, u64::from(face.monospaced))?;
        match &face.source {
            Source::File(path) | Source::SharedFile(path, _) => {
                files.insert(path.clone());
            }
            Source::Binary(_) => {}
        }
        database
            .with_face_data(face.id, |data, index| {
                number(output, u64::from(index))?;
                bytes(output, data)
            })
            .ok_or_else(|| io::Error::other("renderer font bytes are unavailable"))??;
    }
    Ok(files.into_iter().collect())
}

/// Writes a versioned, length-framed description of all current renderer font
/// candidates and their actual data to a caller's digest writer. Returns file
/// sources the caller must pin/verify over its render. Memory-backed fonts are
/// included in the description without inventing a filesystem path.
///
/// This holds the renderer font lock while visiting. The writer may reject work
/// (for example cancellation); bytes are never sent to the outgoing package by
/// this API. File-backed and already-shared cached data use fontdb's own source.
pub fn write_font_environment(output: &mut impl Write) -> io::Result<Vec<PathBuf>> {
    super::with_fonts(|fonts| system_environment(&fonts.system, output))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_database_identity_retains_locale_and_generic_family_choices() {
        let mut system =
            FontSystem::new_with_locale_and_db("en-US".into(), fontdb::Database::new());
        let mut before = Vec::new();
        assert!(system_environment(&system, &mut before).unwrap().is_empty());
        let mut same = Vec::new();
        system_environment(&system, &mut same).unwrap();
        assert_eq!(before, same);
        system.db_mut().set_sans_serif_family("Owned fallback");
        let mut changed = Vec::new();
        system_environment(&system, &mut changed).unwrap();
        assert_ne!(before, changed);
        let other = FontSystem::new_with_locale_and_db("de-DE".into(), fontdb::Database::new());
        let mut locale = Vec::new();
        system_environment(&other, &mut locale).unwrap();
        assert_ne!(before, locale);
    }

    #[test]
    fn cancelled_digest_writer_does_not_report_a_complete_environment() {
        struct Cancelled;
        impl Write for Cancelled {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::from(io::ErrorKind::Interrupted))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let system = FontSystem::new_with_locale_and_db("en".into(), fontdb::Database::new());
        assert_eq!(
            system_environment(&system, &mut Cancelled)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
}
