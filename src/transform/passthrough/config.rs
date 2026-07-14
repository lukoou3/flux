use serde::{Deserialize, Serialize};

use crate::config::{InputSchema, TransformConfig, TransformOuter, TransformProvider};
use crate::core::{RowView, Schema};
use crate::error::{Error, Result};
use crate::transform::{Collector, Transform};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PassthroughTransformConfig {}

#[typetag::serde(name = "passthrough")]
impl TransformConfig for PassthroughTransformConfig {
    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>> {
        if input_schemas.len() != 1 {
            return Err(Error::message(format!("passthrough transform '{name}' expects exactly one input schema")));
        }
        let input_schema = input_schemas
            .into_iter()
            .next()
            .ok_or_else(|| Error::message(format!("passthrough transform '{name}' is missing input schema")))?
            .schema;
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

pub struct PassthroughTransform;

impl Transform for PassthroughTransform {
    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        collector.collect(None, row)
    }
}
