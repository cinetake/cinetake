//! Commit-time opaque identities from the operating system, never project counters.
use ct_model::transcript::{TranscriptId, TranscriptSegmentId, TranscriptWordId};

fn random() -> Result<[u8; 16], ()> {
    let mut bytes = [0; 16];
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{
            BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
        };
        // SAFETY: a valid initialized buffer and the system RNG provider.
        if unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                bytes.as_mut_ptr(),
                16,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        } < 0
        {
            return Err(());
        }
    }
    #[cfg(unix)]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut bytes))
            .map_err(|_| ())?;
    }
    #[cfg(not(any(windows, unix)))]
    return Err(());
    Ok(bytes)
}

pub(super) fn allocate(
    count: usize,
    words: usize,
) -> Result<
    (
        TranscriptId,
        Vec<TranscriptSegmentId>,
        Vec<TranscriptWordId>,
    ),
    (),
> {
    let id = TranscriptId::from_bytes(random()?).map_err(|_| ())?;
    let segments = (0..count)
        .map(|_| TranscriptSegmentId::from_bytes(random()?).map_err(|_| ()))
        .collect::<Result<Vec<_>, _>>()?;
    let words = (0..words)
        .map(|_| TranscriptWordId::from_bytes(random()?).map_err(|_| ()))
        .collect::<Result<Vec<_>, _>>()?;
    // The model rejects every internal/existing/replaced-record collision. Do
    // not wrap, reuse an old identity or retry randomness to conceal a collision.
    Ok((id, segments, words))
}
