use std::cmp::Ordering;
use std::fmt::{Display, Formatter};
use std::hash::{Hash, Hasher};

use arcstr::ArcStr;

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
        }
    }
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
            _ => false,
        }
    }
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
        }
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
            _ => None,
        }
    }
}
