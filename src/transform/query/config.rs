use serde::{Deserialize, Serialize};

use crate::config::{InputSchema, TransformConfig, TransformOuter, TransformProvider};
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

    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>> {
        if input_schemas.len() != 1 {
            return Err(Error::message(format!(
                "query transform '{name}' currently expects exactly one input schema"
            )));
        }
        let input_schema = input_schemas
            .into_iter()
            .next()
            .ok_or_else(|| Error::message(format!("query transform '{name}' is missing input schema")))?
            .schema;
        let plan = QueryPlan::compile(&self.sql, &input_schema)?;
        Ok(Box::new(QueryTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            key_by: outer.key_by.clone(),
            parallelism: outer.parallelism,
            sql: self.sql.clone(),
            output_schema: plan.output_schema().clone(),
            plan,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct QueryTransformProvider {
    pub name: String,
    pub inputs: Vec<String>,
    pub key_by: Vec<String>,
    pub parallelism: Option<usize>,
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
