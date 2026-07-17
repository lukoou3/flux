use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Ceil {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Ceil {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self {
            child,
            data_type: DataType::Long,
        }
    }
}

impl PhysicalExpr for Ceil {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        Ok(match self.child.eval(input)? {
            Value::Null => Value::Null,
            Value::Long(value) => Value::Long(value),
            Value::Double(value) => Value::Long(value.ceil() as i64),
            _ => Value::Null,
        })
    }
}
