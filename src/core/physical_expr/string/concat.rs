use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Concat {
    args: Vec<Box<dyn PhysicalExpr>>,
    data_type: DataType,
}

impl Concat {
    pub fn new(args: Vec<Box<dyn PhysicalExpr>>) -> Self {
        Self {
            args,
            data_type: DataType::String,
        }
    }
}

impl PhysicalExpr for Concat {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let mut output = String::new();
        for arg in &mut self.args {
            let value = arg.eval(input)?;
            if value.is_null() {
                return Ok(Value::Null);
            }
            output.push_str(value.get_string()?);
        }
        Ok(Value::string(output))
    }
}
