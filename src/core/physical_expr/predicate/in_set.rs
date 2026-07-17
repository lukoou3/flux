use std::any::Any;
use std::collections::HashSet;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct InSet {
    value: Box<dyn PhysicalExpr>,
    set: HashSet<Value>,
    has_null: bool,
}

impl InSet {
    pub fn new(value: Box<dyn PhysicalExpr>, set: HashSet<Value>) -> Self {
        let has_null = set.contains(&Value::Null);
        Self { value, set, has_null }
    }
}

impl PhysicalExpr for InSet {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let value = self.value.eval(input)?;
        if value.is_null() {
            return Ok(Value::Null);
        }

        Ok(if self.set.contains(&value) {
            Value::Boolean(true)
        } else if self.has_null {
            Value::Null
        } else {
            Value::Boolean(false)
        })
    }
}
