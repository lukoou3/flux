use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Floor {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Floor {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self {
            child,
            data_type: DataType::Long,
        }
    }
}

impl PhysicalExpr for Floor {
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
            Value::Double(value) => Value::Long(value.floor() as i64),
            _ => Value::Null,
        })
    }
}
