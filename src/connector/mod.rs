//! External connectors: sources, sinks, and lookups.

pub mod file;
pub mod inline;
pub mod lookup;
pub mod print;
pub mod sink;
pub mod source;

pub use lookup::LookupFunction;
pub use sink::Sink;
pub use source::{Source, SourcePollResult};
