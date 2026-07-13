use crate::core::RowRef;
use crate::error::Result;

pub trait Source: Send {
    fn open(&mut self) -> Result<()> {
        Ok(())
    }

    fn poll_next(&mut self) -> Result<Option<RowRef>>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
