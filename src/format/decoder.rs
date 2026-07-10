use crate::core::RowRef;
use crate::error::Result;

pub trait Decoder: Send {
    fn decode(&mut self, bytes: &[u8]) -> Result<RowRef>;
}
