//! Transform operators such as query, router, execute, lookup, and aggregate.

use crate::core::RowRef;
use crate::error::Result;

pub mod passthrough;
pub mod query;
pub mod router;

pub use passthrough::*;
pub use query::*;
pub use router::*;

pub trait Transform: Send {
    fn open(&mut self) -> Result<()> {
        Ok(())
    }

    fn process(&mut self, row: RowRef, collector: &mut dyn Collector) -> Result<()>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}

pub trait Collector {
    fn collect(&mut self, output: Option<&str>, row: RowRef) -> Result<()>;
}
