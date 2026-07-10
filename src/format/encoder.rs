use crate::core::Row;
use crate::error::Result;

pub trait Encoder: Send {
    fn encode(&mut self, row: &dyn Row) -> Result<&[u8]>;
}
