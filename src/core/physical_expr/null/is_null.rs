use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct IsNull {
    child: Box<dyn PhysicalExpr>,
}

impl IsNull {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self { child }
    }
}

impl PhysicalExpr for IsNull {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        Ok(Value::Boolean(self.child.eval(input)?.is_null()))
    }
}
