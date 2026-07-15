use crate::core::DataType;
use crate::core::expr::string::{expect_arg_count, int_type, string_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct SplitPart {
    str: Box<Expr>,
    delimiter: Box<Expr>,
    part: Box<Expr>,
    data_type: DataType,
}

impl SplitPart {
    pub fn new(str: Expr, delimiter: Expr, part: Expr) -> Self {
        Self {
            str: Box::new(str),
            delimiter: Box::new(delimiter),
            part: Box::new(part),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("split_part", args, 3)?.into_iter();
        let str = args
            .next()
            .ok_or_else(|| Error::message("split_part requires string argument"))?;
        let delimiter = args
            .next()
            .ok_or_else(|| Error::message("split_part requires delimiter argument"))?;
        let part = args
            .next()
            .ok_or_else(|| Error::message("split_part requires part argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(str, delimiter, part))))
    }
}

impl ScalarFunction for SplitPart {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "split_part"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.str, &self.delimiter, &self.part]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_type(), string_type(), int_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("split_part", args, 3)?.into_iter();
        let str = args
            .next()
            .ok_or_else(|| Error::message("split_part requires string argument"))?;
        let delimiter = args
            .next()
            .ok_or_else(|| Error::message("split_part requires delimiter argument"))?;
        let part = args
            .next()
            .ok_or_else(|| Error::message("split_part requires part argument"))?;
        Ok(Box::new(Self::new(str, delimiter, part)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::SplitPart::new(
            physical_expr::create_physical_expr(&self.str)?,
            physical_expr::create_physical_expr(&self.delimiter)?,
            physical_expr::create_physical_expr(&self.part)?,
        )))
    }
}
