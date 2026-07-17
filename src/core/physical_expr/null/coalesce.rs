use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Coalesce {
    children: Vec<Box<dyn PhysicalExpr>>,
    data_type: DataType,
}

impl Coalesce {
    pub fn new(children: Vec<Box<dyn PhysicalExpr>>) -> Self {
        let data_type = children
            .first()
            .map(|child| child.data_type().clone())
            .unwrap_or(DataType::Null);
        Self { children, data_type }
    }
}

impl PhysicalExpr for Coalesce {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        for child in &mut self.children {
            let value = child.eval(input)?;
            if !value.is_null() {
                return Ok(value);
            }
        }
        Ok(Value::Null)
    }
}
