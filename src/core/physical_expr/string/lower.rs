use std::any::Any;

use crate::core::physical_expr::{PhysicalExpr, UnaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Lower {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Lower {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self {
            child,
            data_type: DataType::String,
        }
    }
}

impl UnaryExpr for Lower {
    fn child(&self) -> &dyn PhysicalExpr {
        self.child.as_ref()
    }

    fn null_safe_eval(&self, value: Value) -> Result<Value> {
        Ok(Value::string(value.get_string()?.to_lowercase()))
    }
}

impl PhysicalExpr for Lower {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        self.eval_unary(input)
    }
}
