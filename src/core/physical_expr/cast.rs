use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct Cast {
    child: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Cast {
    pub fn new(child: Box<dyn PhysicalExpr>, data_type: DataType) -> Self {
        Self { child, data_type }
    }
}

impl PhysicalExpr for Cast {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        cast_value(self.child.eval(input)?, &self.data_type)
    }
}

pub fn can_cast(from: &DataType, to: &DataType) -> bool {
    match (from, to) {
        (from, to) if from == to => true,
        (DataType::Null, _) => true,
        (_, DataType::String) => true,
        (DataType::String | DataType::Boolean, to) if is_numeric(to) => true,
        (from, to) if is_numeric(from) && is_numeric(to) => true,
        (_, DataType::Null) => false,
        _ => false,
    }
}

pub fn cast_value(value: Value, to: &DataType) -> Result<Value> {
    if value.is_null() {
        return Ok(Value::Null);
    }

    match to {
        DataType::Null => Err(Error::message(format!("cannot cast {value:?} to null"))),
        DataType::String => Ok(Value::string(value.to_string())),
        DataType::Int => cast_to_int(value),
        DataType::Long => cast_to_long(value),
        DataType::Float => cast_to_float(value),
        DataType::Double => cast_to_double(value),
        DataType::Boolean => cast_to_boolean(value),
        DataType::Array(_) | DataType::Struct(_) => Err(Error::message(format!("cannot cast {value:?} to complex type {to}"))),
    }
}

fn cast_to_int(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Int(value) => Value::Int(value),
        Value::Long(value) => Value::Int(value as i32),
        Value::Float(value) => Value::Int(value as i32),
        Value::Double(value) => Value::Int(value as i32),
        Value::Boolean(value) => Value::Int(if value { 1 } else { 0 }),
        Value::String(value) => value.parse::<i32>().map(Value::Int).unwrap_or(Value::Null),
        Value::Null => Value::Null,
    })
}

fn cast_to_long(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Int(value) => Value::Long(value as i64),
        Value::Long(value) => Value::Long(value),
        Value::Float(value) => Value::Long(value as i64),
        Value::Double(value) => Value::Long(value as i64),
        Value::Boolean(value) => Value::Long(if value { 1 } else { 0 }),
        Value::String(value) => value.parse::<i64>().map(Value::Long).unwrap_or(Value::Null),
        Value::Null => Value::Null,
    })
}

fn cast_to_float(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Int(value) => Value::Float(value as f32),
        Value::Long(value) => Value::Float(value as f32),
        Value::Float(value) => Value::Float(value),
        Value::Double(value) => Value::Float(value as f32),
        Value::Boolean(value) => Value::Float(if value { 1.0 } else { 0.0 }),
        Value::String(value) => value.parse::<f32>().map(Value::Float).unwrap_or(Value::Null),
        Value::Null => Value::Null,
    })
}

fn cast_to_double(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Int(value) => Value::Double(value as f64),
        Value::Long(value) => Value::Double(value as f64),
        Value::Float(value) => Value::Double(value as f64),
        Value::Double(value) => Value::Double(value),
        Value::Boolean(value) => Value::Double(if value { 1.0 } else { 0.0 }),
        Value::String(value) => value.parse::<f64>().map(Value::Double).unwrap_or(Value::Null),
        Value::Null => Value::Null,
    })
}

fn cast_to_boolean(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Boolean(value) => Value::Boolean(value),
        Value::Int(value) => Value::Boolean(value != 0),
        Value::Long(value) => Value::Boolean(value != 0),
        Value::Float(value) => Value::Boolean(value != 0.0),
        Value::Double(value) => Value::Boolean(value != 0.0),
        Value::String(value) => value.parse::<bool>().map(Value::Boolean).unwrap_or(Value::Null),
        Value::Null => Value::Null,
    })
}

fn is_numeric(data_type: &DataType) -> bool {
    matches!(data_type, DataType::Int | DataType::Long | DataType::Float | DataType::Double)
}
