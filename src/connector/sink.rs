use crate::core::Row;
use crate::error::Result;
use crate::runtime::RuntimeContext;

pub trait Sink: Send {
    fn open(&mut self, _context: &RuntimeContext) -> Result<()> {
        Ok(())
    }

    fn invoke(&mut self, row: &dyn Row) -> Result<()>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
