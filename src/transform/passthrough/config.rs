use serde::{Deserialize, Serialize};

use crate::config::{TransformConfig, TransformOuter, TransformProvider};
use crate::core::RowRef;
use crate::error::Result;
use crate::transform::Transform;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PassthroughTransformConfig {}

#[typetag::serde(name = "passthrough")]
impl TransformConfig for PassthroughTransformConfig {
    fn build(&self, name: &str, outer: &TransformOuter) -> Result<Box<dyn TransformProvider>> {
        Ok(Box::new(PassthroughTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct PassthroughTransformProvider {
    pub name: String,
    pub inputs: Vec<String>,
}

impl TransformProvider for PassthroughTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Ok(Box::new(PassthroughTransform))
    }
}

pub struct PassthroughTransform;

impl Transform for PassthroughTransform {
    fn process(&mut self, row: RowRef) -> Result<RowRef> {
        Ok(row)
    }
}
