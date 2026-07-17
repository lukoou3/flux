use crate::core::expr::json::{expect_arg_count, string_or_binary_type, string_type};
use crate::core::expr::{ExpectedInputType, Expr, Literal, ScalarFunction};
use crate::core::physical_expr::{self, PhysicalExpr};
use crate::core::{DataType, Schema, parse_schema};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct JsonToStructs {
    json: Box<Expr>,
    schema_expr: Box<Expr>,
    schema: Schema,
    data_type: DataType,
}

impl JsonToStructs {
    pub fn new(json: Expr, schema_expr: Expr) -> Result<Self> {
        match &schema_expr {
            Expr::Literal(Literal { value, data_type }) if data_type == &DataType::String => {
                let schema = parse_schema(value.get_string()?)?;
                let data_type = DataType::Struct(schema.fields().to_vec());
                Ok(Self {
                    json: Box::new(json),
                    schema_expr: Box::new(schema_expr),
                    schema,
                    data_type,
                })
            }
            _ => Err(Error::message("from_json second argument should be a string literal")),
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        let mut args = expect_arg_count("from_json", args, 2)?.into_iter();
        let json = args
            .next()
            .ok_or_else(|| Error::message("from_json requires json argument"))?;
        let schema_expr = args
            .next()
            .ok_or_else(|| Error::message("from_json requires schema argument"))?;
        Ok(Expr::ScalarFunction(Box::new(Self::new(json, schema_expr)?)))
    }
}

impl ScalarFunction for JsonToStructs {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "from_json"
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.json, &self.schema_expr]
    }

    fn expected_input_types(&self) -> Option<Vec<ExpectedInputType>> {
        Some(vec![string_or_binary_type(), string_type()])
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn ScalarFunction>> {
        let mut args = expect_arg_count("from_json", args, 2)?.into_iter();
        let json = args
            .next()
            .ok_or_else(|| Error::message("from_json requires json argument"))?;
        let schema_expr = args
            .next()
            .ok_or_else(|| Error::message("from_json requires schema argument"))?;
        Ok(Box::new(Self::new(json, schema_expr)?))
    }

    fn clone_box(&self) -> Box<dyn ScalarFunction> {
        Box::new(self.clone())
    }

    fn create_physical_expr(&self) -> Result<Box<dyn PhysicalExpr>> {
        Ok(Box::new(physical_expr::JsonToStructs::new(
            physical_expr::create_physical_expr(&self.json)?,
            self.schema.clone(),
        )))
    }
}
