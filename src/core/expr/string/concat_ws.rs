use crate::core::DataType;
use crate::core::expr::string::{expect_arg_range, string_types};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct ConcatWs {
    sep: Box<Expr>,
    str_args: Vec<Expr>,
    data_type: DataType,
}

impl ConcatWs {
    pub fn new(sep: Expr, str_args: Vec<Expr>) -> Self {
        Self {
            sep: Box::new(sep),
            str_args,
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_range("concat_ws", args, 2, usize::MAX)?.into_iter();
        let sep = args
            .next()
            .ok_or_else(|| Error::message("concat_ws requires separator argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(sep, args.collect()))))
    }
}

impl ScalarFunction for ConcatWs {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "concat_ws"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        std::iter::once(self.sep.as_ref()).chain(self.str_args.iter()).collect()
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(string_types(self.str_args.len() + 1))
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_range("concat_ws", args, 2, usize::MAX)?.into_iter();
        let sep = args
            .next()
            .ok_or_else(|| Error::message("concat_ws requires separator argument"))?;
        Ok(Box::new(Self::new(sep, args.collect())))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::ConcatWs::new(
            physical_expr::create_physical_expr(&self.sep)?,
            self.str_args
                .iter()
                .map(physical_expr::create_physical_expr)
                .collect::<Result<Vec<_>>>()?,
        )))
    }
}
