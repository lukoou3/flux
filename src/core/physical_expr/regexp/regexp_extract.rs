use std::any::Any;

use regex::Regex;
use tracing::error;

use crate::core::physical_expr::{Literal, PhysicalExpr, TernaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct RegExpExtract {
    subject: Box<dyn PhysicalExpr>,
    regexp: Box<dyn PhysicalExpr>,
    idx: Box<dyn PhysicalExpr>,
    regexp_static: Option<Regex>,
    data_type: DataType,
}

impl RegExpExtract {
    pub fn new(subject: Box<dyn PhysicalExpr>, regexp: Box<dyn PhysicalExpr>, idx: Box<dyn PhysicalExpr>) -> Self {
        let regexp_static = compile_literal_regexp(regexp.as_ref());
        Self {
            subject,
            regexp,
            idx,
            regexp_static,
            data_type: DataType::String,
        }
    }
}

impl TernaryExpr for RegExpExtract {
    fn child1(&mut self) -> &mut dyn PhysicalExpr {
        self.subject.as_mut()
    }

    fn child2(&mut self) -> &mut dyn PhysicalExpr {
        self.regexp.as_mut()
    }

    fn child3(&mut self) -> &mut dyn PhysicalExpr {
        self.idx.as_mut()
    }

    fn null_safe_eval(&self, subject: Value, regexp: Value, idx: Value) -> Result<Value> {
        let source = subject.get_string()?;
        let idx = idx.get_int()?;
        if idx < 0 {
            return Ok(Value::Null);
        }
        let idx = idx as usize;

        if let Some(regexp) = &self.regexp_static {
            return Ok(extract_match(regexp, source, idx));
        }

        match Regex::new(regexp.get_string()?) {
            Ok(regexp) => Ok(extract_match(&regexp, source, idx)),
            Err(err) => {
                error!("failed to compile regexp: {err}");
                Ok(Value::Null)
            }
        }
    }
}

impl PhysicalExpr for RegExpExtract {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_ternary(input)
    }
}

fn compile_literal_regexp(regexp: &dyn PhysicalExpr) -> Option<Regex> {
    let literal = regexp.as_any().downcast_ref::<Literal>()?;
    let value = literal.value();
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

fn extract_match(regexp: &Regex, source: &str, idx: usize) -> Value {
    match regexp.captures(source) {
        Some(captures) => captures
            .get(idx)
            .map(|matched| Value::string(matched.as_str()))
            .unwrap_or(Value::Null),
        None => Value::string(""),
    }
}
