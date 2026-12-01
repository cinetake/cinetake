use super::{MAX_FRAMES, MAX_INDEX_BYTES, Profile, ProxyError, Result};
use ct_model::Time;

pub(super) const HEADER_BYTES: usize = 48;

/// Immutable checked index. The storage video must belong to this index; callers
/// retain a bundle lease and validate their complete original-source identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyIndex {
    pub(super) alpha: bool,
    pub(super) profile: Profile,
    pub(super) source_stream: usize,
    pub(super) source_size: [u32; 2],
    pub(super) proxy_size: [u32; 2],
    pub(super) tolerance: Time,
    pub(super) video_bytes: u64,
    pub(super) pts: Vec<Time>,
}

impl ProxyIndex {
    pub fn profile(&self) -> Profile {
        self.profile
    }
    /// Whether the storage contract permits non-opaque straight RGBA. Legacy V1
    /// remains strictly opaque; V2 does not change PTS layout or byte limits.
    pub fn allows_alpha(&self) -> bool {
        self.alpha
    }

    pub fn original_stream_index(&self) -> usize {
        self.source_stream
    }
    pub fn source_size(&self) -> (u32, u32) {
        (self.source_size[0], self.source_size[1])
    }
    pub fn proxy_size(&self) -> (u32, u32) {
        (self.proxy_size[0], self.proxy_size[1])
    }
    pub fn frame_count(&self) -> usize {
        self.pts.len()
    }
    pub fn tolerance(&self) -> Time {
        self.tolerance
    }
    pub fn video_bytes(&self) -> u64 {
        self.video_bytes
    }
    pub fn timestamps(&self) -> &[Time] {
        &self.pts
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self.pts.is_empty() || self.pts.len() > MAX_FRAMES {
            return Err(ProxyError::Index("frame count"));
        }
        if self.source_stream > u32::MAX as usize
            || self.tolerance < Time::ZERO
            || self.video_bytes == 0
        {
            return Err(ProxyError::Index("header"));
        }
        let max_size = self.profile.max_size();
        if self.source_size.contains(&0)
            || self.proxy_size.contains(&0)
            || u64::from(self.source_size[0]) * u64::from(self.source_size[1]) > 64 * 1024 * 1024
            || self.proxy_size[0] > max_size[0]
            || self.proxy_size[1] > max_size[1]
            || self.proxy_size[0] > self.source_size[0]
            || self.proxy_size[1] > self.source_size[1]
            || self.proxy_size != fit(self.source_size, max_size)
            || self.pts.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(ProxyError::Index("dimensions or timestamp order"));
        }
        Ok(())
    }

    /// Checked bounded binary index; no unchecked file length controls allocation.
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(HEADER_BYTES + self.pts.len() * 8)
            .map_err(|_| ProxyError::Allocation)?;
        bytes.extend_from_slice(self.profile.magic(self.alpha));
        bytes.extend_from_slice(&(self.source_stream as u32).to_le_bytes());
        for value in self.source_size.into_iter().chain(self.proxy_size) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&self.tolerance.0.to_le_bytes());
        bytes.extend_from_slice(&self.video_bytes.to_le_bytes());
        bytes.extend_from_slice(&(self.pts.len() as u32).to_le_bytes());
        for time in &self.pts {
            bytes.extend_from_slice(&time.0.to_le_bytes());
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HEADER_BYTES || bytes.len() > MAX_INDEX_BYTES {
            return Err(ProxyError::Index("size or version"));
        }
        let (profile, alpha) = Profile::ALL
            .into_iter()
            .flat_map(|profile| [false, true].map(|alpha| (profile, alpha)))
            .find(|(profile, alpha)| bytes[..8] == *profile.magic(*alpha))
            .ok_or(ProxyError::Index("size or version"))?;
        let u32_at = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let count = u32_at(44) as usize;
        if count == 0
            || count > MAX_FRAMES
            || HEADER_BYTES.checked_add(count * 8) != Some(bytes.len())
        {
            return Err(ProxyError::Index("length"));
        }
        let mut pts = Vec::new();
        pts.try_reserve_exact(count)
            .map_err(|_| ProxyError::Allocation)?;
        for chunk in bytes[HEADER_BYTES..].as_chunks::<8>().0 {
            pts.push(Time(i64::from_le_bytes(*chunk)));
        }
        let index = Self {
            alpha,
            profile,
            source_stream: u32_at(8) as usize,
            source_size: [u32_at(12), u32_at(16)],
            proxy_size: [u32_at(20), u32_at(24)],
            tolerance: Time(i64::from_le_bytes(bytes[28..36].try_into().unwrap())),
            video_bytes: u64::from_le_bytes(bytes[36..44].try_into().unwrap()),
            pts,
        };
        index.validate()?;
        Ok(index)
    }

    pub(super) fn ordinal(&self, time: Time) -> usize {
        let boundary = i128::from(time.0) + i128::from(self.tolerance.0);
        self.pts
            .partition_point(|pts| i128::from(pts.0) <= boundary)
            .saturating_sub(1)
    }
}

fn fit(size: [u32; 2], max_size: [u32; 2]) -> [u32; 2] {
    let scale = (f64::from(max_size[0]) / f64::from(size[0]))
        .min(f64::from(max_size[1]) / f64::from(size[1]))
        .min(1.0);
    size.map(|side| (f64::from(side) * scale).round().max(1.0) as u32)
}
