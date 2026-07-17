use std::any::Any;

use crate::core::physical_expr::{BinaryExpr, PhysicalExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Pow {
    left: Box<dyn PhysicalExpr>,
    right: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Pow {
    pub fn new(left: Box<dyn PhysicalExpr>, right: Box<dyn PhysicalExpr>) -> Self {
        Self {
            left,
            right,
            data_type: DataType::Double,
        }
    }
}

impl BinaryExpr for Pow {
    fn left(&mut self) -> &mut dyn PhysicalExpr {
        self.left.as_mut()
    }

    fn right(&mut self) -> &mut dyn PhysicalExpr {
        self.right.as_mut()
    }

    fn null_safe_eval(&self, left: Value, right: Value) -> Result<Value> {
        Ok(Value::Double(left.get_double()?.powf(right.get_double()?)))
    }
}

impl PhysicalExpr for Pow {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_binary(input)
    }
}
