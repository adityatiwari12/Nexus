//! The search language and name matching.
//!
//! Everything here is a pure function of its input: no disk, clock or locale
//! is read, so the same text always means the same thing in tests.

mod date;
mod kind;
mod matcher;
mod parser;
mod size;
mod source;
mod tools;

pub use kind::Kind;
pub use matcher::Matcher;
pub use parser::{Context, From, MAX_QUERY_LENGTH, Place, Query, parse};
pub use source::{SOURCES, Source, is_host};
pub use tools::is_tool_name;

/// Milliseconds since the Unix epoch; the end is exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range<T> {
    pub start: Option<T>,
    pub end: Option<T>,
}

impl<T: Ord + Copy> Range<T> {
    pub fn is_open(&self) -> bool {
        self.start.is_none() && self.end.is_none()
    }

    pub fn contains(&self, value: T) -> bool {
        self.start.is_none_or(|start| value >= start) && self.end.is_none_or(|end| value < end)
    }

    /// Every filter must hold, so ranges narrow each other.
    fn narrow(&mut self, other: Self) {
        self.start = self.start.max(other.start);
        self.end = match (self.end, other.end) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
}
