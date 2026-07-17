use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Bin {
    child: Box<dyn PhysicalExpr>,
    padding: bool,
    data_type: DataType,
}

impl Bin {
    pub fn new(child: Box<dyn PhysicalExpr>, padding: bool) -> Self {
        Self {
            child,
            padding,
            data_type: DataType::String,
        }
    }
}

impl PhysicalExpr for Bin {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        Ok(match self.child.eval(input)? {
            Value::Null => Value::Null,
            Value::Int(value) => Value::string(i32_to_binary_string(value, self.padding)),
            Value::Long(value) => Value::string(i64_to_binary_string(value, self.padding)),
            _ => Value::Null,
        })
    }
}

fn i32_to_binary_string(value: i32, pad_to_32: bool) -> String {
    if value == 0 {
        return if pad_to_32 { "0".repeat(32) } else { "0".to_string() };
    }

    let num = value as u32;
    let mut result = String::with_capacity(32);
    let mut started = pad_to_32;
    for index in (0..32).rev() {
        let bit = (num >> index) & 1;
        if pad_to_32 || bit == 1 || started {
            result.push(if bit == 1 { '1' } else { '0' });
            started |= bit == 1;
        }
    }
    if result.is_empty() { "0".to_string() } else { result }
}

fn i64_to_binary_string(value: i64, pad_to_64: bool) -> String {
    if value == 0 {
        return if pad_to_64 { "0".repeat(64) } else { "0".to_string() };
    }

    let num = value as u64;
    let mut result = String::with_capacity(64);
    let mut started = pad_to_64;
    for index in (0..64).rev() {
        let bit = (num >> index) & 1;
        if pad_to_64 || bit == 1 || started {
            result.push(if bit == 1 { '1' } else { '0' });
            started |= bit == 1;
        }
    }
    if result.is_empty() { "0".to_string() } else { result }
}
