use ct_engine::transcription::RawSegment;

/// Literal native token bytes may split UTF-8; only their complete segment is text.
#[derive(Debug, Clone)]
pub(crate) struct RawTextToken {
    pub segment_index: usize,
    pub island_start_sample: u64,
    pub island_end_sample: u64,
    pub token_id: u32,
    pub native_point_cs: i64,
    pub bytes: Vec<u8>,
}

#[derive(Debug)]
pub(crate) struct NativeResult {
    pub segments: Vec<RawSegment>,
    pub tokens: Option<Vec<RawTextToken>>,
}
impl NativeResult {
    pub(super) fn segments_only(segments: Vec<RawSegment>) -> Self {
        Self {
            segments,
            tokens: None,
        }
    }
}
