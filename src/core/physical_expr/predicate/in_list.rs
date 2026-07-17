use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct In {
    value: Box<dyn PhysicalExpr>,
    list: Vec<Box<dyn PhysicalExpr>>,
}

impl In {
    pub fn new(value: Box<dyn PhysicalExpr>, list: Vec<Box<dyn PhysicalExpr>>) -> Self {
        Self { value, list }
    }
}

impl PhysicalExpr for In {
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

        let mut has_null = false;
        for item in &mut self.list {
            let item = item.eval(input)?;
            if item.is_null() {
                has_null = true;
            } else if item == value {
                return Ok(Value::Boolean(true));
            }
        }

        Ok(if has_null { Value::Null } else { Value::Boolean(false) })
    }
}
