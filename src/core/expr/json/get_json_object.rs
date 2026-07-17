use crate::core::DataType;
use crate::core::expr::json::{expect_arg_count, string_type};
use crate::core::expr::{ExpectedInputType, Expr, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct GetJsonObject {
    json: Box<Expr>,
    path: Box<Expr>,
    data_type: DataType,
}

impl GetJsonObject {
    pub fn new(json: Expr, path: Expr) -> Self {
        Self {
            json: Box::new(json),
            path: Box::new(path),
            data_type: DataType::String,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("get_json_object", args, 2)?.into_iter();
        let json = args
            .next()
            .ok_or_else(|| Error::message("get_json_object requires json argument"))?;
        let path = args
            .next()
            .ok_or_else(|| Error::message("get_json_object requires path argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(json, path))))
    }
}

impl ScalarFunction for GetJsonObject {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "get_json_object"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.json, &self.path]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_type(), string_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("get_json_object", args, 2)?.into_iter();
        let json = args
            .next()
            .ok_or_else(|| Error::message("get_json_object requires json argument"))?;
        let path = args
            .next()
            .ok_or_else(|| Error::message("get_json_object requires path argument"))?;
        Ok(Box::new(Self::new(json, path)))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::GetJsonObject::new(
            physical_expr::create_physical_expr(&self.json)?,
            physical_expr::create_physical_expr(&self.path)?,
        )))
    }
}
