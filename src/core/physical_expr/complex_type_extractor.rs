use std::any::Any;

use crate::core::physical_expr::PhysicalExpr;
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct GetStructField {
    child: Box<dyn PhysicalExpr>,
    ordinal: usize,
    data_type: DataType,
}

impl GetStructField {
    pub fn new(child: Box<dyn PhysicalExpr>, ordinal: usize, data_type: DataType) -> Self {
        Self {
            child,
            ordinal,
            data_type,
        }
    }
}

impl PhysicalExpr for GetStructField {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        match self.child.eval(input)? {
            Value::Null => Ok(Value::Null),
            Value::Struct(row) => {
                if self.ordinal >= row.len() {
                    Ok(Value::Null)
                } else {
                    Ok(row.get(self.ordinal).clone())
                }
            }
            value => Err(Error::message(format!("get_struct_field expects struct value, got {value:?}"))),
        }
    }
}

#[derive(Debug)]
pub struct GetArrayItem {
    child: Box<dyn PhysicalExpr>,
    ordinal: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl GetArrayItem {
    pub fn new(child: Box<dyn PhysicalExpr>, ordinal: Box<dyn PhysicalExpr>, data_type: DataType) -> Self {
        Self {
            child,
            ordinal,
            data_type,
        }
    }
}

impl PhysicalExpr for GetArrayItem {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let array = self.child.eval(input)?;
        if array.is_null() {
            return Ok(Value::Null);
        }

        let ordinal = self.ordinal.eval(input)?;
        if ordinal.is_null() {
            return Ok(Value::Null);
        }

        let Value::Array(values) = array else {
            return Err(Error::message(format!("get_array_item expects array value, got {array:?}")));
        };
        let Value::Int(ordinal) = ordinal else {
            return Err(Error::message(format!("get_array_item expects int index, got {ordinal:?}")));
        };
        let Ok(ordinal) = usize::try_from(ordinal) else {
            return Ok(Value::Null);
        };

        Ok(values.get(ordinal).cloned().unwrap_or(Value::Null))
    }
}
