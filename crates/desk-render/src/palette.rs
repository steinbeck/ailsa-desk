//! Colours of the interface in its light form; pictures are for paper.

/// Colours as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub paper: &'static str,
    pub ink: &'static str,
    pub ink_soft: &'static str,
    pub rule: &'static str,
    pub rule_strong: &'static str,
    /// Measured: traces and positive contours.
    pub sea: &'static str,
    /// Inside of positive contours.
    pub shallow: &'static str,
    /// Negative contours, and what needs attention.
    pub sand: &'static str,
    pub beach: &'static str,
    /// Chosen or entered.
    pub mark: &'static str,
    /// Behind what is chosen.
    pub mark_soft: &'static str,
}

impl Palette {
    pub const CHART: Self = Self {
        paper: "#ffffff",
        ink: "#14242c",
        ink_soft: "#47606c",
        rule: "#cbd7db",
        rule_strong: "#7d9099",
        sea: "#0d5876",
        shallow: "#d3e8ef",
        sand: "#85560a",
        beach: "#f6e8c4",
        mark: "#9c1f68",
        mark_soft: "#f5dcea",
    };

    /// For journals that print without colour: everything measured and entered is black, areas are light grey.
    pub const BLACK: Self = Self {
        paper: "#ffffff",
        ink: "#000000",
        ink_soft: "#444444",
        rule: "#d0d0d0",
        rule_strong: "#808080",
        sea: "#000000",
        shallow: "#e2e2e2",
        sand: "#000000",
        beach: "#eeeeee",
        mark: "#000000",
        mark_soft: "#eeeeee",
    };
}
