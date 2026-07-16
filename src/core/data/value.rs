use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use arcstr::ArcStr;

use super::row::{GenericRow, Row, RowRef};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Boolean(bool),
    String(ArcStr),
    Binary(Arc<[u8]>),
    Array(Arc<[Value]>),
    Struct(RowRef),
}

impl Value {
    pub fn null() -> Self {
        Value::Null
    }

    pub fn int(value: i32) -> Self {
        Value::Int(value)
    }

    pub fn long(value: i64) -> Self {
        Value::Long(value)
    }

    pub fn float(value: f32) -> Self {
        Value::Float(value)
    }

    pub fn double(value: f64) -> Self {
        Value::Double(value)
    }

    pub fn boolean(value: bool) -> Self {
        Value::Boolean(value)
    }

    pub fn string(value: impl Into<ArcStr>) -> Self {
        Value::String(value.into())
    }

    pub fn binary(value: impl Into<Arc<[u8]>>) -> Self {
        Value::Binary(value.into())
    }

    pub fn array(values: impl Into<Arc<[Value]>>) -> Self {
        Value::Array(values.into())
    }

    pub fn struct_value(row: RowRef) -> Self {
        Value::Struct(row)
    }

    pub fn struct_from_values(values: Vec<Value>) -> Self {
        Value::Struct(GenericRow::new(values).into_row_ref())
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    pub fn is_true(&self) -> bool {
        matches!(self, Value::Boolean(true))
    }

    pub fn is_false(&self) -> bool {
        matches!(self, Value::Boolean(false))
    }

    pub fn as_int(&self) -> Option<i32> {
        match self {
            Value::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_long(&self) -> Option<i64> {
        match self {
            Value::Long(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f32> {
        match self {
            Value::Float(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_double(&self) -> Option<f64> {
        match self {
            Value::Double(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_boolean(&self) -> Option<bool> {
        match self {
            Value::Boolean(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            Value::String(value) => Some(value.as_str()),
            _ => None,
        }
    }

    pub fn as_binary(&self) -> Option<&[u8]> {
        match self {
            Value::Binary(value) => Some(value.as_ref()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(values) => Some(values.as_ref()),
            _ => None,
        }
    }

    pub fn as_struct(&self) -> Option<&dyn Row> {
        match self {
            Value::Struct(row) => Some(row.as_ref()),
            _ => None,
        }
    }

    pub fn get_int(&self) -> Result<i32> {
        self.as_int().ok_or_else(|| Error::message(format!("{self:?} is not an int")))
    }

    pub fn get_long(&self) -> Result<i64> {
        self.as_long()
            .ok_or_else(|| Error::message(format!("{self:?} is not a long")))
    }

    pub fn get_float(&self) -> Result<f32> {
        self.as_float()
            .ok_or_else(|| Error::message(format!("{self:?} is not a float")))
    }

    pub fn get_double(&self) -> Result<f64> {
        self.as_double()
            .ok_or_else(|| Error::message(format!("{self:?} is not a double")))
    }

    pub fn get_boolean(&self) -> Result<bool> {
        self.as_boolean()
            .ok_or_else(|| Error::message(format!("{self:?} is not a boolean")))
    }

    pub fn get_string(&self) -> Result<&str> {
        self.as_string()
            .ok_or_else(|| Error::message(format!("{self:?} is not a string")))
    }

    pub fn get_binary(&self) -> Result<&[u8]> {
        self.as_binary()
            .ok_or_else(|| Error::message(format!("{self:?} is not binary")))
    }

    pub fn get_array(&self) -> Result<&[Value]> {
        self.as_array()
            .ok_or_else(|| Error::message(format!("{self:?} is not an array")))
    }

    pub fn get_struct(&self) -> Result<&dyn Row> {
        self.as_struct()
            .ok_or_else(|| Error::message(format!("{self:?} is not a struct")))
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Null => write!(f, "null"),
            Value::Int(value) => write!(f, "{value}"),
            Value::Long(value) => write!(f, "{value}"),
            Value::Float(value) => write!(f, "{value}"),
            Value::Double(value) => write!(f, "{value}"),
            Value::Boolean(value) => write!(f, "{value}"),
            Value::String(value) => write!(f, "'{value}'"),
            Value::Binary(value) => {
                write!(f, "[")?;
                for (index, byte) in value.iter().enumerate() {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{byte}")?;
                }
                write!(f, "]")
            }
            Value::Array(values) => write_values(f, values, "[", "]"),
            Value::Struct(row) => write_row_values(f, row.as_ref(), "struct(", ")"),
        }
    }
}

fn write_values(f: &mut Formatter<'_>, values: &[Value], prefix: &str, suffix: &str) -> std::fmt::Result {
    write!(f, "{prefix}")?;
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{value}")?;
    }
    write!(f, "{suffix}")
}

fn write_row_values(f: &mut Formatter<'_>, row: &dyn Row, prefix: &str, suffix: &str) -> std::fmt::Result {
    write!(f, "{prefix}")?;
    for index in 0..row.len() {
        if index > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{}", row.get(index))?;
    }
    write!(f, "{suffix}")
}

impl Eq for Value {}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Int(left), Value::Int(right)) => left == right,
            (Value::Long(left), Value::Long(right)) => left == right,
            (Value::Float(left), Value::Float(right)) => left == right,
            (Value::Double(left), Value::Double(right)) => left == right,
            (Value::Boolean(left), Value::Boolean(right)) => left == right,
            (Value::String(left), Value::String(right)) => left == right,
            (Value::Binary(left), Value::Binary(right)) => left == right,
            (Value::Array(left), Value::Array(right)) => left == right,
            (Value::Struct(left), Value::Struct(right)) => rows_equal(left.as_ref(), right.as_ref()),
            _ => false,
        }
    }
}

fn rows_equal(left: &dyn Row, right: &dyn Row) -> bool {
    left.len() == right.len() && (0..left.len()).all(|index| left.get(index) == right.get(index))
}

impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Value::Null => {}
            Value::Int(value) => value.hash(state),
            Value::Long(value) => value.hash(state),
            Value::Float(value) => value.to_bits().hash(state),
            Value::Double(value) => value.to_bits().hash(state),
            Value::Boolean(value) => value.hash(state),
            Value::String(value) => value.hash(state),
            Value::Binary(value) => value.hash(state),
            Value::Array(values) => values.hash(state),
            Value::Struct(row) => hash_row(row.as_ref(), state),
        }
    }
}

fn hash_row<H: Hasher>(row: &dyn Row, state: &mut H) {
    row.len().hash(state);
    for index in 0..row.len() {
        row.get(index).hash(state);
    }
}

impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Value::Null, Value::Null) => Some(Ordering::Equal),
            (Value::Int(left), Value::Int(right)) => left.partial_cmp(right),
            (Value::Long(left), Value::Long(right)) => left.partial_cmp(right),
            (Value::Float(left), Value::Float(right)) => Some(left.total_cmp(right)),
            (Value::Double(left), Value::Double(right)) => Some(left.total_cmp(right)),
            (Value::Boolean(left), Value::Boolean(right)) => left.partial_cmp(right),
            (Value::String(left), Value::String(right)) => left.partial_cmp(right),
            (Value::Binary(left), Value::Binary(right)) => left.partial_cmp(right),
            (Value::Array(left), Value::Array(right)) => left.partial_cmp(right),
            (Value::Struct(left), Value::Struct(right)) => row_partial_cmp(left.as_ref(), right.as_ref()),
            _ => None,
        }
    }
}

fn row_partial_cmp(left: &dyn Row, right: &dyn Row) -> Option<Ordering> {
    if left.len() != right.len() {
        return None;
    }

    for index in 0..left.len() {
        match left.get(index).partial_cmp(right.get(index))? {
            Ordering::Equal => {}
            ordering => return Some(ordering),
        }
    }
    Some(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_and_struct_values_hold_nested_values() {
        let array = Value::array(vec![Value::int(1), Value::string("a")]);
        let struct_value = Value::struct_from_values(vec![Value::long(2), array.clone()]);

        assert_eq!(array.get_array().unwrap(), &[Value::int(1), Value::string("a")]);
        let struct_row = struct_value.get_struct().unwrap();
        assert_eq!(struct_row.len(), 2);
        assert_eq!(struct_row.get(0), &Value::long(2));
        assert_eq!(struct_row.get(1), &array);
        assert_eq!(struct_value.to_string(), "struct(2, [1, 'a'])");
    }

    #[test]
    fn struct_values_with_different_lengths_are_not_orderable() {
        let left = Value::struct_from_values(vec![Value::int(1)]);
        let right = Value::struct_from_values(vec![Value::int(1), Value::int(2)]);

        assert_eq!(left.partial_cmp(&right), None);
    }
}
