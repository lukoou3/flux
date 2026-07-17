use std::any::Any;

use crate::core::physical_expr::{PhysicalExpr, UnaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Upper {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Upper {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self {
            child,
            data_type: DataType::String,
        }
    }
}

impl UnaryExpr for Upper {
    fn child(&mut self) -> &mut dyn PhysicalExpr {
        self.child.as_mut()
    }

    fn null_safe_eval(&self, value: Value) -> Result<Value> {
        Ok(Value::string(value.get_string()?.to_uppercase()))
    }
}

impl PhysicalExpr for Upper {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_unary(input)
    }
}
