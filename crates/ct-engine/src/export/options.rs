use ct_media::RateControl;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFit {
    #[default]
    Contain,
    Cover,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PassMode {
    #[default]
    Single,
    Two,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoEncoding {
    pub encoder: String,
    pub rate: RateControl,
    pub preset: Option<String>,
}
