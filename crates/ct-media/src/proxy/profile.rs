//! Closed preview representations. Profile 1 is the original 720p contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    P360,
    #[default]
    P720,
    P1080,
}

impl Profile {
    pub const ALL: [Self; 3] = [Self::P360, Self::P720, Self::P1080];

    pub fn max_size(self) -> [u32; 2] {
        match self {
            Self::P360 => [640, 360],
            Self::P720 => [1280, 720],
            Self::P1080 => [1920, 1080],
        }
    }

    pub fn cache_id(self) -> u32 {
        match self {
            Self::P720 => 1,
            Self::P360 => 2,
            Self::P1080 => 3,
        }
    }

    pub fn from_cache_id(id: u32) -> Option<Self> {
        match id {
            1 => Some(Self::P720),
            2 => Some(Self::P360),
            3 => Some(Self::P1080),
            _ => None,
        }
    }

    pub(super) fn magic(self, alpha: bool) -> &'static [u8; 8] {
        match (self, alpha) {
            (Self::P720, false) => b"CTPXIDX1",
            (Self::P720, true) => b"CTPXIDX2",
            (Self::P360, false) => b"CTPXIDX3",
            (Self::P360, true) => b"CTPXIDX4",
            (Self::P1080, false) => b"CTPXIDX5",
            (Self::P1080, true) => b"CTPXIDX6",
        }
    }
}
