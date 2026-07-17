use std::any::Any;

use crate::core::physical_expr::{PhysicalExpr, UnaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Length {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Length {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self {
            child,
            data_type: DataType::Int,
        }
    }
}

impl UnaryExpr for Length {
    fn child(&mut self) -> &mut dyn PhysicalExpr {
        self.child.as_mut()
    }

    fn null_safe_eval(&self, value: Value) -> Result<Value> {
        Ok(match self.child.data_type() {
            DataType::String => Value::Int(value.get_string()?.chars().count() as i32),
            DataType::Binary => Value::Int(value.get_binary()?.len() as i32),
            _ => Value::Null,
        })
    }
}

impl PhysicalExpr for Length {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_unary(input)
    }
}
