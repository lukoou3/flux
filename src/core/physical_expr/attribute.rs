use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct BoundReference {
    ordinal: usize,
    data_type: DataType,
}

impl BoundReference {
    pub fn new(ordinal: usize, data_type: DataType) -> Self {
        Self { ordinal, data_type }
    }
}

impl PhysicalExpr for BoundReference {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        if self.ordinal >= input.len() {
            return Err(Error::message(format!(
                "bound reference index {} out of row length {}",
                self.ordinal,
                input.len()
            )));
        }
        Ok(input.get(self.ordinal).clone())
    }
}
