//! Stored ZIP entries stream the rendered video with a fixed copy buffer.
use super::{document::Documents, *};
use std::{fs::File, io::Read, io::Seek, io::Write, path::Path, sync::atomic::AtomicBool};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub(super) const BUFFER_BYTES: usize = 1024 * 1024;
pub(super) const CSS: &str = include_str!("player.css");
pub(super) const SCRIPT: &str = include_str!("player.js");
const TRAINING_CSS: &str = include_str!("training.css");
const TRAINING_SCRIPT: &str = include_str!("training.js");

pub(super) fn write(
    target: &mut (impl Write + Seek),
    documents: &Documents,
    video: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    if documents.scorm.is_some() {
        return write_scorm(target, documents, video, cancel, progress);
    }
    publish::check_cancel(cancel)?;
    let mut source = File::open(video)?;
    let size = source.metadata()?.len();
    if size > MAX_VIDEO_BYTES {
        return Err(HtmlError::VideoLimit);
    }
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut writer = ZipWriter::new(target);
    for (name, content) in [
        ("index.html", documents.html.as_bytes()),
        ("player.css", CSS.as_bytes()),
        ("player.js", SCRIPT.as_bytes()),
    ] {
        publish::check_cancel(cancel)?;
        writer.start_file(name, options)?;
        writer.write_all(content)?;
    }
    if documents.training {
        for (name, content) in [
            ("training.css", TRAINING_CSS),
            ("training.js", TRAINING_SCRIPT),
        ] {
            publish::check_cancel(cancel)?;
            writer.start_file(name, options)?;
            writer.write_all(content.as_bytes())?;
        }
    }
    writer.start_file("video.mp4", options.large_file(size >= u32::MAX as u64))?;
    copy_video(&mut source, &mut writer, size, cancel, progress)?;
    writer.finish()?;
    publish::check_cancel(cancel)
}

fn write_scorm(
    target: &mut (impl Write + Seek),
    documents: &Documents,
    video: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    use sha2::{Digest, Sha256};
    publish::check_cancel(cancel)?;
    let scorm_document = documents.scorm.as_ref().unwrap();
    let expected_digest = scorm_document
        .video_sha256
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let mut source = File::open(video)?;
    let size = source.metadata()?.len();
    scorm::check_sizes(documents, size)?;
    let mut bounded = Zip32Writer {
        inner: target,
        position: 0,
    };
    if bounded.inner.stream_position()? != 0 {
        return Err(io::Error::from(io::ErrorKind::InvalidInput).into());
    }
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(false);
    let mut writer = ZipWriter::new(&mut bounded);
    let controls = scorm_document
        .controls
        .iter()
        .flat_map(|controls| controls.entries());
    for (name, content) in std::iter::once(("imsmanifest.xml", scorm_document.manifest.as_bytes()))
        .chain(controls)
        .chain(std::iter::once(("index.html", documents.html.as_bytes())))
        .chain(
            scorm::ASSETS
                .into_iter()
                .map(|(name, text)| (name, text.as_bytes())),
        )
    {
        publish::check_cancel(cancel)?;
        writer.start_file(name, options)?;
        writer.write_all(content)?;
    }
    writer.start_file("video.mp4", options)?;
    struct HashReader<'a> {
        source: &'a mut File,
        digest: Sha256,
    }
    impl Read for HashReader<'_> {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            let count = self.source.read(bytes)?;
            self.digest.update(&bytes[..count]);
            Ok(count)
        }
    }
    let mut reader = HashReader {
        source: &mut source,
        digest: Sha256::new(),
    };
    copy_video(&mut reader, &mut writer, size, cancel, progress)?;
    let actual_digest: [u8; 32] = reader.digest.finalize().into();
    if actual_digest != expected_digest {
        return Err(io::Error::from(io::ErrorKind::InvalidData).into());
    }
    writer.finish()?;
    publish::check_cancel(cancel)
}

struct Zip32Writer<'a, T> {
    inner: &'a mut T,
    position: u64,
}
impl<T: Write + Seek> Write for Zip32Writer<'_, T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let end = self
            .position
            .checked_add(bytes.len() as u64)
            .filter(|end| *end <= scorm::MAX_ZIP_BYTES)
            .ok_or_else(|| io::Error::other("SCORM ZIP32 size limit"))?;
        let count = self.inner.write(bytes)?;
        self.position = end - (bytes.len() - count) as u64;
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
impl<T: Write + Seek> Seek for Zip32Writer<'_, T> {
    fn seek(&mut self, from: io::SeekFrom) -> io::Result<u64> {
        let next = match from {
            io::SeekFrom::Start(value) => Some(value),
            io::SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            io::SeekFrom::End(delta) => {
                self.position = self.inner.seek(io::SeekFrom::End(0))?;
                self.position.checked_add_signed(delta)
            }
        }
        .filter(|value| *value <= scorm::MAX_ZIP_BYTES)
        .ok_or_else(|| io::Error::other("SCORM ZIP32 seek limit"))?;
        self.position = self.inner.seek(io::SeekFrom::Start(next))?;
        Ok(self.position)
    }
}

fn copy_video(
    source: &mut impl Read,
    target: &mut impl Write,
    size: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    let mut buffer = vec![0; BUFFER_BYTES];
    let mut completed = 0u64;
    progress(Progress::Packaging {
        completed_bytes: 0,
        total_bytes: size,
    });
    loop {
        publish::check_cancel(cancel)?;
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        completed = completed
            .checked_add(count as u64)
            .ok_or(HtmlError::VideoLimit)?;
        if completed > size || completed > MAX_VIDEO_BYTES {
            return Err(io::Error::from(io::ErrorKind::InvalidData).into());
        }
        target.write_all(&buffer[..count])?;
        progress(Progress::Packaging {
            completed_bytes: completed,
            total_bytes: size,
        });
    }
    if completed != size {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    publish::check_cancel(cancel)
}

#[cfg(test)]
#[path = "tests/copy.rs"]
mod tests;
