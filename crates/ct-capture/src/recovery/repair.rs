use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::{Publication, PublishedRecording, RecoveryError, RecoveryWarning, Session, Stage};
use super::{copy_cursor_prefix, storage};

impl Session {
    pub fn recover(&self, cancel: &AtomicBool) -> Result<PublishedRecording, RecoveryError> {
        storage::cancelled(cancel)?;
        let mut state = self.lock()?;
        if let Some(published) = self.published(&state)? {
            return Ok(published);
        }
        if !self.0.abandoned || state.stage == Stage::Acknowledged {
            return Err(
                io::Error::new(io::ErrorKind::WouldBlock, "session is not abandoned").into(),
            );
        }
        let directory = storage::working(&self.0.descriptor)
            .join(format!("recovered-{}", storage::identifier()));
        std::fs::create_dir(&directory)?;
        let media = directory.join("capture.mkv");
        let report = ct_media::repair_recording(&self.paths().media, &media, cancel)?;
        validate_media(&media)?;
        let mut warnings = Vec::new();
        if report.interrupted {
            warnings.push(RecoveryWarning::MediaInterrupted);
        }
        let cursor = recover_cursor(
            &self.paths().cursor,
            &directory.join("capture.ctcursor"),
            cancel,
            &mut warnings,
        )?;
        storage::cancelled(cancel)?;
        let requested = &self.0.descriptor.output;
        let stem = requested.file_stem().unwrap_or_default().to_string_lossy();
        let path =
            requested.with_file_name(format!("{stem} recovered-{}.mkv", storage::identifier()));
        let publication = Publication {
            cursor_path: cursor.as_ref().map(|_| path.with_extension("ctcursor")),
            path,
            webcam: None,
            warnings,
        };
        Ok(self.publish(&mut state, publication, &media, cursor.as_deref(), cancel)?)
    }
}

fn recover_cursor(
    source: &Path,
    destination: &Path,
    cancel: &AtomicBool,
    warnings: &mut Vec<RecoveryWarning>,
) -> io::Result<Option<std::path::PathBuf>> {
    let input = match File::open(source) {
        Ok(input) => input,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            warnings.push(RecoveryWarning::SidecarMissing);
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let mut output = BufWriter::new(file);
    match copy_cursor_prefix(BufReader::new(input), &mut output, cancel) {
        Ok(prefix) => {
            output.flush()?;
            output.get_ref().sync_all()?;
            if prefix.truncated {
                warnings.push(RecoveryWarning::SidecarTruncated);
            }
            Ok(Some(destination.to_owned()))
        }
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            warnings.push(RecoveryWarning::SidecarInvalid);
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub(super) fn validate_media(path: &Path) -> ct_media::Result<()> {
    let info = ct_media::probe(path)?;
    let screen = info
        .video
        .iter()
        .find(|video| video.title.as_deref() == Some(ct_model::media::stream_title::SCREEN))
        .or_else(|| info.video.first())
        .ok_or(ct_media::MediaError::NoStream("video"))?;
    let mut decoder = ct_media::VideoDecoder::open(path, Some(screen.index))?;
    decoder.set_max_output_size(Some((320, 240)));
    if decoder.next_frame()?.is_none() {
        return Err(ct_media::MediaError::Unsupported(
            "recording has no decodable video frame".into(),
        ));
    }
    Ok(())
}
