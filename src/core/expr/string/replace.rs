use crate::core::DataType;
use crate::core::expr::string::{expect_arg_count, string_types};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct StringReplace {
    str: Box<Expr>,
    search: Box<Expr>,
    replace: Box<Expr>,
    data_type: DataType,
}

impl StringReplace {
    pub fn new(str: Expr, search: Expr, replace: Expr) -> Self {
        Self {
            str: Box::new(str),
            search: Box::new(search),
            replace: Box::new(replace),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("replace", args, 3)?.into_iter();
        let str = args
            .next()
            .ok_or_else(|| Error::message("replace requires string argument"))?;
        let search = args
            .next()
            .ok_or_else(|| Error::message("replace requires search argument"))?;
        let replace = args
            .next()
            .ok_or_else(|| Error::message("replace requires replacement argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(str, search, replace))))
    }
}

impl ScalarFunction for StringReplace {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "replace"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.str, &self.search, &self.replace]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(string_types(3))
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("replace", args, 3)?.into_iter();
        let str = args
            .next()
            .ok_or_else(|| Error::message("replace requires string argument"))?;
        let search = args
            .next()
            .ok_or_else(|| Error::message("replace requires search argument"))?;
        let replace = args
            .next()
            .ok_or_else(|| Error::message("replace requires replacement argument"))?;
        Ok(Box::new(Self::new(str, search, replace)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::StringReplace::new(
            physical_expr::create_physical_expr(&self.str)?,
            physical_expr::create_physical_expr(&self.search)?,
            physical_expr::create_physical_expr(&self.replace)?,
        )))
    }
}
