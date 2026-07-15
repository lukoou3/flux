use serde::{Deserialize, Serialize};

use crate::config::{InputSchema, TransformConfig, TransformOuter, TransformProvider, single_input_schema};
use crate::core::Schema;
use crate::error::Result;
use crate::transform::Transform;
use crate::transform::passthrough::PassthroughTransform;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PassthroughTransformConfig {}

#[typetag::serde(name = "passthrough")]
impl TransformConfig for PassthroughTransformConfig {
    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>> {
        let input_schema = single_input_schema("passthrough transform", name, &input_schemas)?.clone();
        Ok(Box::new(PassthroughTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            output_schema: input_schema,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct PassthroughTransformProvider {
    pub name: String,
    pub inputs: Vec<String>,
    pub output_schema: Schema,
}

impl TransformProvider for PassthroughTransformProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        if output.is_none() { Some(&self.output_schema) } else { None }
    }

    fn create_transform(&self) -> Result<Box<dyn Transform>> {
        Ok(Box::new(PassthroughTransform))
    }
}
