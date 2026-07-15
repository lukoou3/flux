use serde::{Deserialize, Serialize};

use crate::config::{InputSchema, TransformConfig, TransformOuter, TransformProvider, union_input_schema};
use crate::core::Schema;
use crate::error::Result;
use crate::transform::Transform;
use crate::transform::passthrough::PassthroughTransform;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnionTransformConfig {}

#[typetag::serde(name = "union")]
impl TransformConfig for UnionTransformConfig {
    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>> {
        let output_schema = union_input_schema("union transform", name, &input_schemas)?;
        Ok(Box::new(UnionTransformProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            output_schema,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct UnionTransformProvider {
    pub name: String,
    pub inputs: Vec<String>,
    pub output_schema: Schema,
}

impl TransformProvider for UnionTransformProvider {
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
