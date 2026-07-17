use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct CaseWhen {
    branches: Vec<(Box<dyn PhysicalExpr>, Box<dyn PhysicalExpr>)>,
    else_value: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl CaseWhen {
    pub fn new(branches: Vec<(Box<dyn PhysicalExpr>, Box<dyn PhysicalExpr>)>, else_value: Box<dyn PhysicalExpr>) -> Self {
        let data_type = else_value.data_type().clone();
        Self {
            branches,
            else_value,
            data_type,
        }
    }
}

impl PhysicalExpr for CaseWhen {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        for (condition, value) in &mut self.branches {
            if condition.eval(input)?.is_true() {
                return value.eval(input);
            }
        }
        self.else_value.eval(input)
    }
}
