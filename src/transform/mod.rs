//! Transform operators such as query, router, execute, lookup, and aggregate.

use crate::core::RowView;
use crate::error::Result;
use crate::runtime::RuntimeContext;

pub mod filter;
pub mod memory_table_upsert;
pub(crate) mod operator;
pub mod passthrough;
pub mod query;
pub mod router;
pub mod union;

pub use filter::*;
pub use memory_table_upsert::*;
pub use passthrough::*;
pub use query::*;
pub use router::*;
pub use union::*;

pub trait Transform {
    fn open(&mut self, _context: &RuntimeContext) -> Result<()> {
        Ok(())
    }

    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}

pub trait Collector {
    fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()>;
}
