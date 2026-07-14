use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::{InputSchema, TransformConfig, TransformOuter, TransformProvider};
use crate::core::Schema;
use crate::error::{Error, Result};
use crate::transform::Transform;
use crate::transform::query::QueryPlan;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouterTransformConfig {
    #[serde(default)]
    pub exclusive: bool,
    pub routes: Vec<RouteConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouteConfig {
    pub output: String,
    #[serde(default)]
    pub condition: Option<String>,
    #[serde(default)]
    pub sql: Option<String>,
}

#[typetag::serde(name = "router")]
impl TransformConfig for RouterTransformConfig {
    fn validate(&self) -> Result<()> {
        if self.routes.is_empty() {
            return Err(Error::message("router transform has no routes"));
        }

        for (index, route) in self.routes.iter().enumerate() {
            if route.output.trim().is_empty() {
                return Err(Error::message(format!("router route at index {index} has empty output")));
            }
            if let Some(condition) = &route.condition {
                if condition.trim().is_empty() {
                    return Err(Error::message(format!("router route '{}' has empty condition", route.output)));
                }
            }
            if let Some(sql) = &route.sql {
                if sql.trim().is_empty() {
                    return Err(Error::message(format!("router route '{}' has empty sql", route.output)));
                }
            }
        }

        Ok(())
    }

    fn output_names(&self) -> Option<Vec<String>> {
        Some(self.routes.iter().map(|route| route.output.clone()).collect())
    }

    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>> {
        if input_schemas.len() != 1 {
            return Err(Error::message(format!(
                "router transform '{name}' currently expects exactly one input schema"
            )));
        }
        let input_schema = input_schemas
            .into_iter()
            .next()
            .ok_or_else(|| Error::message(format!("router transform '{name}' is missing input schema")))?
            .schema;
        let mut output_schemas = BTreeMap::new();
        for route in &self.routes {
            let output_schema = match &route.sql {
                Some(sql) => QueryPlan::compile(sql, &input_schema)?.output_schema().clone(),
                None => input_schema.clone(),
            };
            output_schemas.insert(route.output.clone(), output_schema);
        }
        Ok(Box::new(RouterTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            key_by: outer.key_by.clone(),
            parallelism: outer.parallelism,
            exclusive: self.exclusive,
            routes: self.routes.clone(),
            output_schemas,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct RouterTransformProvider {
    pub name: String,
    pub inputs: Vec<String>,
    pub key_by: Vec<String>,
    pub parallelism: Option<usize>,
    pub exclusive: bool,
    pub routes: Vec<RouteConfig>,
    pub output_schemas: BTreeMap<String, Schema>,
}

impl TransformProvider for RouterTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        match output {
            Some(output) => self.output_schemas.get(output),
            None => None,
        }
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Err(Error::message("router transform runtime is not implemented yet"))
    }
}
