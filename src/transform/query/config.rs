use serde::{Deserialize, Serialize};

use crate::config::{TransformConfig, TransformOuter, TransformProvider};
use crate::error::{Error, Result};
use crate::transform::Transform;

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

    fn build(&self, name: &str, outer: &TransformOuter) -> Result<Box<dyn TransformProvider>> {
        Ok(Box::new(QueryTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            key_by: outer.key_by.clone(),
            parallelism: outer.parallelism,
            sql: self.sql.clone(),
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
}

impl TransformProvider for QueryTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Err(Error::message("query transform runtime is not implemented yet"))
    }
}
