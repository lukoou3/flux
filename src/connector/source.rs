use crate::core::RowRef;
use crate::error::Result;
use crate::runtime::RuntimeContext;

pub enum SourcePollResult {
    Data(RowRef),
    Idle,
    End,
}

pub trait Source: Send {
    fn open(&mut self, _context: &RuntimeContext) -> Result<()> {
        Ok(())
    }

    fn poll_next(&mut self) -> Result<SourcePollResult>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
