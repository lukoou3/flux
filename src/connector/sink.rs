use crate::core::Row;
use crate::error::Result;

pub trait Sink: Send {
    fn open(&mut self) -> Result<()> {
        Ok(())
    }

    fn invoke(&mut self, row: &dyn Row) -> Result<()>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
