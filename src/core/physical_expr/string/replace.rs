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
    fn child1(&mut self) -> &mut dyn PhysicalExpr {
        self.str.as_mut()
    }

    fn child2(&mut self) -> &mut dyn PhysicalExpr {
        self.search.as_mut()
    }

    fn child3(&mut self) -> &mut dyn PhysicalExpr {
        self.replace.as_mut()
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

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_ternary(input)
    }
}
