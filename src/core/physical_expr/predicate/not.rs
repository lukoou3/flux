use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct Not {
    child: Box<dyn PhysicalExpr>,
}

impl Not {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self { child }
    }
}

impl PhysicalExpr for Not {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        match self.child.eval(input)? {
            Value::Null => Ok(Value::Null),
            Value::Boolean(value) => Ok(Value::Boolean(!value)),
            value => Err(Error::message(format!("NOT expects boolean, got {value:?}"))),
        }
    }
}
