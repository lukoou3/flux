mod explode;

use std::fmt::Debug;

use crate::core::{GenericRow, Row};
use crate::error::Result;

pub use explode::*;

pub trait PhysicalGenerator: Debug {
    fn generate(&mut self, input: &dyn Row) -> Result<&[GenericRow]>;
}
