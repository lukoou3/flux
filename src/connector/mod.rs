//! External connectors: sources, sinks, and lookups.

pub mod file;
pub mod lookup;
pub mod print;
pub mod sink;
pub mod source;

pub use sink::Sink;
pub use source::{Source, SourcePollResult};
