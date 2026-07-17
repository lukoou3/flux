use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct ConcatWs {
    sep: Box<dyn PhysicalExpr>,
    str_args: Vec<Box<dyn PhysicalExpr>>,
    data_type: DataType,
}

impl ConcatWs {
    pub fn new(sep: Box<dyn PhysicalExpr>, str_args: Vec<Box<dyn PhysicalExpr>>) -> Self {
        Self {
            sep,
            str_args,
            data_type: DataType::String,
        }
    }
}

impl PhysicalExpr for ConcatWs {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let sep = self.sep.eval(input)?;
        if sep.is_null() {
            return Ok(Value::Null);
        }
        let sep = sep.get_string()?;

        let mut output = String::new();
        let mut first = true;
        for arg in &mut self.str_args {
            let value = arg.eval(input)?;
            if value.is_null() {
                continue;
            }
            if first {
                first = false;
            } else {
                output.push_str(sep);
            }
            output.push_str(value.get_string()?);
        }
        Ok(Value::string(output))
    }
}
