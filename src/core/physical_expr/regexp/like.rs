use std::any::Any;
use std::iter::zip;

use memchr::memchr3;
use regex::{Regex, RegexBuilder};
use tracing::error;

use crate::core::physical_expr::{Literal, PhysicalExpr};
use crate::core::{DataType, GenericRow, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct Like {
    expr: Box<dyn PhysicalExpr>,
    pattern: Box<dyn PhysicalExpr>,
    predicate: Option<Predicate>,
}

impl Like {
    pub fn new(expr: Box<dyn PhysicalExpr>, pattern: Box<dyn PhysicalExpr>) -> Self {
        let predicate = compile_literal_predicate(pattern.as_ref());
        Self {
            expr,
            pattern,
            predicate,
        }
    }
}

impl PhysicalExpr for Like {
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

        if let Some(predicate) = &self.predicate {
            return Ok(Value::Boolean(predicate.eval(left_value.get_string()?)));
        }

        let right_value = self.pattern.eval(input)?;
        if right_value.is_null() {
            return Ok(Value::Null);
        }

        match Predicate::like(right_value.get_string()?) {
            Ok(predicate) => Ok(Value::Boolean(predicate.eval(left_value.get_string()?))),
            Err(err) => {
                error!("{err}");
                Ok(Value::Null)
            }
        }
    }
}

fn compile_literal_predicate(pattern: &dyn PhysicalExpr) -> Option<Predicate> {
    let literal = pattern.as_any().downcast_ref::<Literal>()?;
    let value = match literal.eval(&GenericRow::new(Vec::new())) {
        Ok(value) => value,
        Err(err) => {
            error!("failed to evaluate like literal: {err}");
            return None;
        }
    };
    if value.is_null() {
        return None;
    }
    match value.get_string().and_then(Predicate::like) {
        Ok(predicate) => Some(predicate),
        Err(err) => {
            error!("{err}");
            None
        }
    }
}

#[derive(Debug)]
enum Predicate {
    Eq(Box<str>),
    Contains(Box<str>),
    StartsWith(Box<str>),
    EndsWith(Box<str>),
    Regex(Regex),
}

impl Predicate {
    fn like(pattern: &str) -> Result<Self> {
        if !contains_like_pattern(pattern) {
            Ok(Self::Eq(Box::from(pattern)))
        } else if pattern.ends_with('%') && !contains_like_pattern(&pattern[..pattern.len() - 1]) {
            Ok(Self::StartsWith(Box::from(&pattern[..pattern.len() - 1])))
        } else if pattern.starts_with('%') && !contains_like_pattern(&pattern[1..]) {
            Ok(Self::EndsWith(Box::from(&pattern[1..])))
        } else if pattern.starts_with('%') && pattern.ends_with('%') && !contains_like_pattern(&pattern[1..pattern.len() - 1]) {
            Ok(Self::Contains(Box::from(&pattern[1..pattern.len() - 1])))
        } else {
            Ok(Self::Regex(regex_like(pattern)?))
        }
    }

    fn eval(&self, haystack: &str) -> bool {
        match self {
            Predicate::Eq(value) => value.as_ref() == haystack,
            Predicate::Contains(needle) => haystack.contains(needle.as_ref()),
            Predicate::StartsWith(value) => starts_with(haystack, value, equals_kernel),
            Predicate::EndsWith(value) => ends_with(haystack, value, equals_kernel),
            Predicate::Regex(regex) => regex.is_match(haystack),
        }
    }
}

fn contains_like_pattern(pattern: &str) -> bool {
    memchr3(b'%', b'_', b'\\', pattern.as_bytes()).is_some()
}

fn starts_with(haystack: &str, needle: &str, byte_eq_kernel: impl Fn((&u8, &u8)) -> bool) -> bool {
    if needle.len() > haystack.len() {
        false
    } else {
        zip(haystack.as_bytes(), needle.as_bytes()).all(byte_eq_kernel)
    }
}

fn ends_with(haystack: &str, needle: &str, byte_eq_kernel: impl Fn((&u8, &u8)) -> bool) -> bool {
    if needle.len() > haystack.len() {
        false
    } else {
        zip(haystack.as_bytes().iter().rev(), needle.as_bytes().iter().rev()).all(byte_eq_kernel)
    }
}

fn equals_kernel((left, right): (&u8, &u8)) -> bool {
    left == right
}

fn regex_like(pattern: &str) -> Result<Regex> {
    let mut result = String::with_capacity(pattern.len() * 2);
    let mut chars_iter = pattern.chars().peekable();
    match chars_iter.peek() {
        Some('%') => {
            chars_iter.next();
        }
        _ => result.push('^'),
    };

    while let Some(c) = chars_iter.next() {
        match c {
            '\\' => match chars_iter.peek() {
                Some(&next) => {
                    if regex_syntax::is_meta_character(next) {
                        result.push('\\');
                    }
                    result.push(next);
                    chars_iter.next();
                }
                None => {
                    result.push('\\');
                    result.push('\\');
                }
            },
            '%' => result.push_str(".*"),
            '_' => result.push('.'),
            c => {
                if regex_syntax::is_meta_character(c) {
                    result.push('\\');
                }
                result.push(c);
            }
        }
    }

    if result.ends_with(".*") {
        result.pop();
        result.pop();
    } else {
        result.push('$');
    }

    RegexBuilder::new(&result)
        .dot_matches_new_line(true)
        .build()
        .map_err(|err| Error::message(format!("unable to build regex from LIKE pattern: {err}")))
}
