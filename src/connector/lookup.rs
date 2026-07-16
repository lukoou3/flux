//! Lookup connector runtime traits.

use std::fmt::Debug;

use crate::core::{Row, RowRef};
use crate::error::Result;

pub trait LookupFunction: Debug {
    fn open(&mut self, _subtask_parallelism: u16, _subtask_index: u16) -> Result<()> {
        Ok(())
    }

    fn lookup<'a>(&'a mut self, key: &dyn Row) -> Result<Option<&'a [RowRef]>>;

    fn close(&mut self) -> Result<()> {
        Ok(())
    }
}
