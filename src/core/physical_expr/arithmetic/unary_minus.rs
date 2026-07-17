use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct UnaryMinus {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl UnaryMinus {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        let data_type = child.data_type().clone();
        Self { child, data_type }
    }
}

impl PhysicalExpr for UnaryMinus {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        Ok(match self.child.eval(input)? {
            Value::Null => Value::Null,
            Value::Int(value) => Value::Int(-value),
            Value::Long(value) => Value::Long(-value),
            Value::Float(value) => Value::Float(-value),
            Value::Double(value) => Value::Double(-value),
            _ => Value::Null,
        })
    }
}
