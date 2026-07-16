use serde::{Deserialize, Serialize};

use crate::config::{BuildContext, InputSchema, TransformConfig, TransformProvider, single_input_schema};
use crate::core::Schema;
use crate::error::{Error, Result};
use crate::transform::Transform;
use crate::transform::query::QueryPlan;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueryTransformConfig {
    pub sql: String,
}

#[typetag::serde(name = "query")]
impl TransformConfig for QueryTransformConfig {
    fn validate(&self) -> Result<()> {
        if self.sql.trim().is_empty() {
            return Err(Error::message("query transform sql is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, input_schemas: Vec<InputSchema>, context: &BuildContext) -> Result<Box<dyn TransformProvider>> {
        let input_schema = single_input_schema("query transform", name, &input_schemas)?;
        let plan = QueryPlan::compile_with_session(&self.sql, input_schema, &context.session)?;
        Ok(Box::new(QueryTransformProvider {
            name: name.to_string(),
            sql: self.sql.clone(),
            output_schema: plan.output_schema().clone(),
            plan,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct QueryTransformProvider {
    pub name: String,
    pub sql: String,
    pub output_schema: Schema,
    pub plan: QueryPlan,
}

impl TransformProvider for QueryTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        if output.is_none() { Some(&self.output_schema) } else { None }
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Ok(Box::new(self.plan.create_transform()?))
    }
}
