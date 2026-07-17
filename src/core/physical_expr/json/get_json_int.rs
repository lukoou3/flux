use std::any::Any;

use jsonpath_rust::parser::model::JpQuery;
use jsonpath_rust::parser::parse_json_path;
use jsonpath_rust::query::js_path_process;
use serde_json::Value as JsonValue;

use crate::core::physical_expr::{Literal, PhysicalExpr};
use crate::core::{DataType, GenericRow, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct GetJsonInt {
    json: Box<dyn PhysicalExpr>,
    path: Box<dyn PhysicalExpr>,
    jp_query: JpQuery,
    path_foldable: bool,
    data_type: DataType,
}

impl GetJsonInt {
    pub fn new(json: Box<dyn PhysicalExpr>, path: Box<dyn PhysicalExpr>) -> Self {
        let (jp_query, path_foldable) = compile_literal_path(path.as_ref());
        Self {
            json,
            path,
            jp_query,
            path_foldable,
            data_type: DataType::Long,
        }
    }

    fn eval_json_path(json: Value, jp_query: &JpQuery) -> Result<Value> {
        match serde_json::from_str::<JsonValue>(json.get_string()?) {
            Ok(value) => match js_path_process(jp_query, &value) {
                Ok(datas) => {
                    let values = datas.into_iter().map(|result| result.val).collect::<Vec<_>>();
                    if values.len() != 1 {
                        return Ok(Value::Null);
                    }
                    match values[0] {
                        JsonValue::Null => Ok(Value::Null),
                        JsonValue::Number(number) => {
                            if let Some(value) = number.as_i64() {
                                Ok(Value::Long(value))
                            } else if let Some(value) = number.as_f64() {
                                Ok(Value::Long(value as i64))
                            } else {
                                Ok(Value::Null)
                            }
                        }
                        JsonValue::String(value) => value.parse::<i64>().map(Value::Long).or(Ok(Value::Null)),
                        _ => Ok(Value::Null),
                    }
                }
                Err(_) => Ok(Value::Null),
            },
            Err(_) => Ok(Value::Null),
        }
    }
}

impl PhysicalExpr for GetJsonInt {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&self, input: &dyn Row) -> Result<Value> {
        let json = self.json.eval(input)?;
        if json.is_null() {
            return Ok(Value::Null);
        }

        let path = self.path.eval(input)?;
        if path.is_null() {
            return Ok(Value::Null);
        }

        if self.path_foldable {
            if self.jp_query.segments.is_empty() {
                Ok(Value::Null)
            } else {
                Self::eval_json_path(json, &self.jp_query)
            }
        } else {
            match parse_json_path(path.get_string()?) {
                Ok(jp_query) => Self::eval_json_path(json, &jp_query),
                Err(_) => Ok(Value::Null),
            }
        }
    }
}

fn compile_literal_path(path: &dyn PhysicalExpr) -> (JpQuery, bool) {
    let Some(literal) = path.as_any().downcast_ref::<Literal>() else {
        return (JpQuery::new(Vec::new()), false);
    };
    let Ok(value) = literal.eval(&GenericRow::new(Vec::new())) else {
        return (JpQuery::new(Vec::new()), true);
    };
    if value.is_null() {
        return (JpQuery::new(Vec::new()), true);
    }
    match value.get_string().ok().and_then(|path| parse_json_path(path).ok()) {
        Some(jp_query) => (jp_query, true),
        None => (JpQuery::new(Vec::new()), true),
    }
}
