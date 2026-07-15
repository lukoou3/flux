use std::any::Any;

use crate::core::physical_expr::{PhysicalExpr, TernaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct StringReplace {
    str: Box<dyn PhysicalExpr>,
    search: Box<dyn PhysicalExpr>,
    replace: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl StringReplace {
    pub fn new(str: Box<dyn PhysicalExpr>, search: Box<dyn PhysicalExpr>, replace: Box<dyn PhysicalExpr>) -> Self {
        Self {
            str,
            search,
            replace,
            data_type: DataType::String,
        }
    }
}

impl TernaryExpr for StringReplace {
    fn child1(&self) -> &dyn PhysicalExpr {
        self.str.as_ref()
    }

    fn child2(&self) -> &dyn PhysicalExpr {
        self.search.as_ref()
    }

    fn child3(&self) -> &dyn PhysicalExpr {
        self.replace.as_ref()
    }

    fn null_safe_eval(&self, str: Value, search: Value, replace: Value) -> Result<Value> {
        let source = str.get_string()?;
        let search = search.get_string()?;
        let replace = replace.get_string()?;
        if source.contains(search) {
            Ok(Value::string(source.replace(search, replace)))
        } else {
            Ok(str)
        }
    }
}

impl PhysicalExpr for StringReplace {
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
