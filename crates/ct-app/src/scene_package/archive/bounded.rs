use super::*;

/// Bound both writes and seeks, including ZIP central-directory offsets.
/// The stored payload budget is checked separately; this allowance is structural.
pub(super) struct ArchiveWriter<'a, T> {
    inner: &'a mut T,
    position: u64,
}
impl<'a, T> ArchiveWriter<'a, T> {
    pub fn new(inner: &'a mut T) -> Self {
        Self { inner, position: 0 }
    }
}
const LIMIT: u64 = MAX_UNCOMPRESSED_BYTES + 1024 * 1024;
impl<T: Write + Seek> Write for ArchiveWriter<'_, T> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let end = self
            .position
            .checked_add(bytes.len() as u64)
            .filter(|n| *n <= LIMIT)
            .ok_or_else(|| manifest::invalid("archive write limit"))?;
        let n = self.inner.write(bytes)?;
        self.position = end - (bytes.len() - n) as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
impl<T: Write + Seek> Seek for ArchiveWriter<'_, T> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let next = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
            SeekFrom::End(delta) => self.inner.seek(SeekFrom::End(0))?.checked_add_signed(delta),
        }
        .filter(|n| *n <= LIMIT)
        .ok_or_else(|| manifest::invalid("archive seek limit"))?;
        self.position = self.inner.seek(SeekFrom::Start(next))?;
        Ok(self.position)
    }
}
