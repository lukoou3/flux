use std::any::Any;

use regex::Regex;
use tracing::error;

use crate::core::physical_expr::{Literal, PhysicalExpr};
use crate::core::{DataType, GenericRow, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct RLike {
    expr: Box<dyn PhysicalExpr>,
    pattern: Box<dyn PhysicalExpr>,
    regex: Option<Regex>,
}

impl RLike {
    pub fn new(expr: Box<dyn PhysicalExpr>, pattern: Box<dyn PhysicalExpr>) -> Self {
        let regex = compile_literal_regexp(pattern.as_ref());
        Self { expr, pattern, regex }
    }
}

impl PhysicalExpr for RLike {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        let left_value = self.expr.eval(input)?;
        if left_value.is_null() {
            return Ok(Value::Null);
        }

        if let Some(regex) = &self.regex {
            return Ok(Value::Boolean(regex.is_match(left_value.get_string()?)));
        }

        let pattern = self.pattern.eval(input)?;
        if pattern.is_null() {
            return Ok(Value::Null);
        }

        match Regex::new(pattern.get_string()?) {
            Ok(regex) => Ok(Value::Boolean(regex.is_match(left_value.get_string()?))),
            Err(err) => {
                error!("failed to compile regexp: {err}");
                Ok(Value::Null)
            }
        }
    }
}

fn compile_literal_regexp(pattern: &dyn PhysicalExpr) -> Option<Regex> {
    let literal = pattern.as_any().downcast_ref::<Literal>()?;
    let value = match literal.eval(&GenericRow::new(Vec::new())) {
        Ok(value) => value,
        Err(err) => {
            error!("failed to evaluate regexp literal: {err}");
            return None;
        }
    };
    if value.is_null() {
        return None;
    }
    match value.get_string().and_then(|pattern| {
        Regex::new(pattern).map_err(|err| crate::error::Error::message(format!("failed to compile regexp: {err}")))
    }) {
        Ok(regex) => Some(regex),
        Err(err) => {
            error!("{err}");
            None
        }
    }
}
