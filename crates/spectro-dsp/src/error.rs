//! What can go wrong. Damaged or odd data never panic, they end here.

/// Reason why nothing could be computed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("the data set contains no points")]
    Empty,
    #[error("the number of values does not match the axes")]
    Inconsistent,
    #[error("data with {0} dimensions are not supported here")]
    Dimensions(usize),
    #[error("expected a signal over time, got a spectrum")]
    NotTime,
    #[error("expected a spectrum, got a signal over time")]
    NotFrequency,
    #[error("recorded with gaps in the indirect dimension; an ordinary transform would be wrong")]
    NonUniform,
    #[error("recorded with a single detector, which cannot tell the two sides of the carrier apart")]
    SingleDetector,
    #[error("unusable setting: {0}")]
    Setting(String),
    #[error("the result would have {points} points, the limit is {limit}")]
    TooLarge { points: u64, limit: u64 },
    #[error("no signal stands out from the noise")]
    NoSignal,
    #[error("the range contains no points of the spectrum")]
    OutOfRange,
}

pub type Result<T> = std::result::Result<T, Error>;
