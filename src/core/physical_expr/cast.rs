use std::any::Any;

use chrono::{Datelike, NaiveDate, NaiveDateTime};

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

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        cast_value(self.child.eval(input)?, &self.data_type)
    }
}

pub fn can_cast(from: &DataType, to: &DataType) -> bool {
    match (from, to) {
        (from, to) if from == to => true,
        (DataType::Null, _) => true,
        (_, DataType::String) => true,
        (DataType::String | DataType::Int, DataType::Date) => true,
        (DataType::String | DataType::Long, DataType::Timestamp) => true,
        (DataType::String | DataType::Binary, DataType::Binary) => true,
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
        DataType::Date => cast_to_date(value),
        DataType::Timestamp => cast_to_timestamp(value),
        DataType::Binary => cast_to_binary(value),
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
        Value::Binary(_) | Value::Array(_) | Value::Struct(_) => Value::Null,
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
        Value::Binary(_) | Value::Array(_) | Value::Struct(_) => Value::Null,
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
        Value::Binary(_) | Value::Array(_) | Value::Struct(_) => Value::Null,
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
        Value::Binary(_) | Value::Array(_) | Value::Struct(_) => Value::Null,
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
        Value::Binary(_) | Value::Array(_) | Value::Struct(_) => Value::Null,
    })
}

fn cast_to_date(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Int(value) => Value::Int(value),
        Value::String(value) => NaiveDate::parse_from_str(value.as_str(), "%Y-%m-%d")
            .map(|date| Value::Int(date.num_days_from_ce()))
            .unwrap_or(Value::Null),
        Value::Null => Value::Null,
        _ => Value::Null,
    })
}

fn cast_to_timestamp(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Long(value) => Value::Long(value),
        Value::String(value) => parse_timestamp(value.as_str()).map(Value::Long).unwrap_or(Value::Null),
        Value::Null => Value::Null,
        _ => Value::Null,
    })
}

fn cast_to_binary(value: Value) -> Result<Value> {
    Ok(match value {
        Value::Binary(value) => Value::Binary(value),
        Value::String(value) => Value::binary(value.as_str().as_bytes().to_vec()),
        Value::Null => Value::Null,
        _ => Value::Null,
    })
}

fn parse_timestamp(text: &str) -> Option<i64> {
    if let Ok(micros) = text.parse::<i64>() {
        return Some(micros);
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(timestamp) = NaiveDateTime::parse_from_str(text, format) {
            return Some(timestamp.and_utc().timestamp_micros());
        }
    }
    None
}

fn is_numeric(data_type: &DataType) -> bool {
    matches!(data_type, DataType::Int | DataType::Long | DataType::Float | DataType::Double)
}

#[cfg(test)]
mod tests {
    use chrono::{Datelike, NaiveDate, NaiveDateTime};

    use super::*;

    #[test]
    fn cast_date_timestamp_and_binary_values() {
        let expected_days = NaiveDate::from_ymd_opt(2024, 1, 2)
            .expect("valid test date")
            .num_days_from_ce();
        let expected_micros = NaiveDateTime::parse_from_str("2024-01-02 03:04:05", "%Y-%m-%d %H:%M:%S")
            .expect("valid test timestamp")
            .and_utc()
            .timestamp_micros();

        assert_eq!(
            cast_value(Value::string("2024-01-02"), &DataType::Date).unwrap(),
            Value::Int(expected_days)
        );
        assert_eq!(cast_value(Value::int(expected_days), &DataType::Date).unwrap(), Value::Int(expected_days));
        assert_eq!(
            cast_value(Value::string("2024-01-02 03:04:05"), &DataType::Timestamp).unwrap(),
            Value::Long(expected_micros)
        );
        assert_eq!(
            cast_value(Value::long(expected_micros), &DataType::Timestamp).unwrap(),
            Value::Long(expected_micros)
        );
        assert_eq!(
            cast_value(Value::string("abc"), &DataType::Binary).unwrap(),
            Value::binary(b"abc".to_vec())
        );
    }
}
