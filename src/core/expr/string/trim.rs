use crate::core::DataType;
use crate::core::expr::string::{expect_arg_range, string_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct StringTrim {
    src_str: Box<Expr>,
    trim_str: Box<Expr>,
    data_type: DataType,
}

impl StringTrim {
    pub fn new(src_str: Expr, trim_str: Expr) -> Self {
        Self {
            src_str: Box::new(src_str),
            trim_str: Box::new(trim_str),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_range("trim", args, 1, 2)?.into_iter();
        let src_str = args.next().ok_or_else(|| Error::message("trim requires string argument"))?;
        let trim_str = args.next().unwrap_or_else(|| Expr::string_lit(" "));
        Ok(Expr::ScalarFunction(Box::new(Self::new(src_str, trim_str))))
    }
}

impl ScalarFunction for StringTrim {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "trim"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.src_str, &self.trim_str]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_type(), string_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = if args.len() == 2 {
            Ok(args)
        } else {
            Err(Error::message(format!(
                "trim requires 2 arguments after default expansion, found {}",
                args.len()
            )))
        }?
        .into_iter();
        let src_str = args.next().ok_or_else(|| Error::message("trim requires string argument"))?;
        let trim_str = args
            .next()
            .ok_or_else(|| Error::message("trim requires trim string argument"))?;
        Ok(Box::new(Self::new(src_str, trim_str)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::StringTrim::new(
            physical_expr::create_physical_expr(&self.src_str)?,
            physical_expr::create_physical_expr(&self.trim_str)?,
        )))
    }
}
