use serde::{Deserialize, Serialize};

use crate::config::{TransformConfig, TransformOuter, TransformProvider};
use crate::error::{Error, Result};
use crate::transform::Transform;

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

    fn build(&self, name: &str, outer: &TransformOuter) -> Result<Box<dyn TransformProvider>> {
        Ok(Box::new(RouterTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            key_by: outer.key_by.clone(),
            parallelism: outer.parallelism,
            exclusive: self.exclusive,
            routes: self.routes.clone(),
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
}

impl TransformProvider for RouterTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Err(Error::message("router transform runtime is not implemented yet"))
    }
}
