use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct If {
    predicate: Box<dyn PhysicalExpr>,
    true_value: Box<dyn PhysicalExpr>,
    false_value: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl If {
    pub fn new(predicate: Box<dyn PhysicalExpr>, true_value: Box<dyn PhysicalExpr>, false_value: Box<dyn PhysicalExpr>) -> Self {
        let data_type = true_value.data_type().clone();
        Self {
            predicate,
            true_value,
            false_value,
            data_type,
        }
    }
}

impl PhysicalExpr for If {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        match self.predicate.eval(input)? {
            Value::Boolean(true) => self.true_value.eval(input),
            _ => self.false_value.eval(input),
        }
    }
}
