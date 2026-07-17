use std::any::Any;
use std::borrow::Cow;

use regex::Regex;
use tracing::error;

use crate::core::physical_expr::{Literal, PhysicalExpr, TernaryExpr};
use crate::core::{DataType, GenericRow, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct RegExpReplace {
    subject: Box<dyn PhysicalExpr>,
    regexp: Box<dyn PhysicalExpr>,
    replacement: Box<dyn PhysicalExpr>,
    regexp_static: Option<Regex>,
    data_type: DataType,
}

impl RegExpReplace {
    pub fn new(subject: Box<dyn PhysicalExpr>, regexp: Box<dyn PhysicalExpr>, replacement: Box<dyn PhysicalExpr>) -> Self {
        let regexp_static = compile_literal_regexp(regexp.as_ref());
        Self {
            subject,
            regexp,
            replacement,
            regexp_static,
            data_type: DataType::String,
        }
    }
}

impl TernaryExpr for RegExpReplace {
    fn child1(&self) -> &dyn PhysicalExpr {
        self.subject.as_ref()
    }

    fn child2(&self) -> &dyn PhysicalExpr {
        self.regexp.as_ref()
    }

    fn child3(&self) -> &dyn PhysicalExpr {
        self.replacement.as_ref()
    }

    fn null_safe_eval(&self, subject: Value, regexp: Value, replacement: Value) -> Result<Value> {
        let source = subject.get_string()?;
        let replacement = replacement.get_string()?;

        if let Some(regexp) = &self.regexp_static {
            return Ok(replace_all(regexp, source, replacement, &subject));
        }

        match Regex::new(regexp.get_string()?) {
            Ok(regexp) => Ok(replace_all(&regexp, source, replacement, &subject)),
            Err(err) => {
                error!("failed to compile regexp: {err}");
                Ok(Value::Null)
            }
        }
    }
}

impl PhysicalExpr for RegExpReplace {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        self.eval_ternary(input)
    }
}

fn compile_literal_regexp(regexp: &dyn PhysicalExpr) -> Option<Regex> {
    let literal = regexp.as_any().downcast_ref::<Literal>()?;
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
        Ok(regexp) => Some(regexp),
        Err(err) => {
            error!("{err}");
            None
        }
    }
}

fn replace_all(regexp: &Regex, source: &str, replacement: &str, subject: &Value) -> Value {
    match regexp.replace_all(source, replacement) {
        Cow::Borrowed(_) => subject.clone(),
        Cow::Owned(value) => Value::string(value),
    }
}
