use std::any::Any;

use crate::core::physical_expr::{BinaryExpr, PhysicalExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct StringTrim {
    src_str: Box<dyn PhysicalExpr>,
    trim_str: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl StringTrim {
    pub fn new(src_str: Box<dyn PhysicalExpr>, trim_str: Box<dyn PhysicalExpr>) -> Self {
        Self {
            src_str,
            trim_str,
            data_type: DataType::String,
        }
    }
}

impl BinaryExpr for StringTrim {
    fn left(&self) -> &dyn PhysicalExpr {
        self.src_str.as_ref()
    }

    fn right(&self) -> &dyn PhysicalExpr {
        self.trim_str.as_ref()
    }

    fn null_safe_eval(&self, src_str: Value, trim_str: Value) -> Result<Value> {
        let src = src_str.get_string()?;
        let trim = trim_str.get_string()?;
        if trim.is_empty() {
            Ok(src_str)
        } else {
            let trimmed = src.trim_matches(|ch| trim.contains(ch));
            if trimmed.len() == src.len() {
                Ok(src_str)
            } else {
                Ok(Value::string(trimmed))
            }
        }
    }
}

impl PhysicalExpr for StringTrim {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        self.eval_binary(input)
    }
}
