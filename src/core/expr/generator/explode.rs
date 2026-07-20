use crate::core::expr::generator::expect_arg_count;
use crate::core::expr::{Expr, Generator};
use crate::core::physical_expr::{self, PhysicalGenerator};
use crate::core::{DataType, Field, Schema};
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Explode {
    child: Box<Expr>,
    element_schema: Schema,
    data_type: DataType,
}

impl Explode {
    pub fn new(child: Expr) -> Self {
        let element_type = match child.data_type() {
            Some(DataType::Array(element_type)) => element_type.as_ref().clone(),
            _ => DataType::Null,
        };
        let element_schema = Schema::new(vec![Field::new("item", element_type)]);
        let data_type = DataType::Array(Box::new(DataType::Struct(element_schema.fields().to_vec())));
        Self {
            child: Box::new(child),
            element_schema,
            data_type,
        }
    }

    pub fn try_new(args: Vec<Expr>) -> Result<Expr> {
        Self::try_new_generator(args).map(Expr::Generator)
    }

    fn try_new_generator(args: Vec<Expr>) -> Result<Box<dyn Generator>> {
        let mut args = expect_arg_count("explode", args, 1)?.into_iter();
        let child = args.next().ok_or_else(|| Error::message("explode requires 1 argument"))?;
        Ok(Box::new(Self::new(child)))
    }
}

impl Generator for Explode {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn name(&self) -> &str {
        "explode"
    }

    fn element_schema(&self) -> Schema {
        self.element_schema.clone()
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn args(&self) -> Vec<&Expr> {
        vec![&self.child]
    }

    fn rewrite_args(&self, args: Vec<Expr>) -> Result<Box<dyn Generator>> {
        Self::try_new_generator(args)
    }

    fn clone_box(&self) -> Box<dyn Generator> {
        Box::new(self.clone())
    }

    fn check_input_data_types(&self) -> Result<()> {
        match self.child.data_type() {
            Some(DataType::Array(_)) | None => Ok(()),
            Some(data_type) => Err(Error::message(format!("explode requires array input type, but got {data_type}"))),
        }
    }

    fn create_physical_generator(&self) -> Result<Box<dyn PhysicalGenerator>> {
        Ok(Box::new(physical_expr::Explode::new(physical_expr::create_physical_expr(&self.child)?)))
    }
}
