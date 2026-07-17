use crate::core::DataType;
use crate::core::expr::regexp::{expect_arg_count, string_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct RegExpReplace {
    subject: Box<Expr>,
    regexp: Box<Expr>,
    replacement: Box<Expr>,
    data_type: DataType,
}

impl RegExpReplace {
    pub fn new(subject: Expr, regexp: Expr, replacement: Expr) -> Self {
        Self {
            subject: Box::new(subject),
            regexp: Box::new(regexp),
            replacement: Box::new(replacement),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("regexp_replace", args, 3)?.into_iter();
        let subject = args
            .next()
            .ok_or_else(|| Error::message("regexp_replace requires subject argument"))?;
        let regexp = args
            .next()
            .ok_or_else(|| Error::message("regexp_replace requires regexp argument"))?;
        let replacement = args
            .next()
            .ok_or_else(|| Error::message("regexp_replace requires replacement argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(subject, regexp, replacement))))
    }
}

impl ScalarFunction for RegExpReplace {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "regexp_replace"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.subject, &self.regexp, &self.replacement]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_type(), string_type(), string_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("regexp_replace", args, 3)?.into_iter();
        let subject = args
            .next()
            .ok_or_else(|| Error::message("regexp_replace requires subject argument"))?;
        let regexp = args
            .next()
            .ok_or_else(|| Error::message("regexp_replace requires regexp argument"))?;
        let replacement = args
            .next()
            .ok_or_else(|| Error::message("regexp_replace requires replacement argument"))?;
        Ok(Box::new(Self::new(subject, regexp, replacement)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::RegExpReplace::new(
            physical_expr::create_physical_expr(&self.subject)?,
            physical_expr::create_physical_expr(&self.regexp)?,
            physical_expr::create_physical_expr(&self.replacement)?,
        )))
    }
}
