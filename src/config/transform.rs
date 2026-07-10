use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::core::Schema;
use crate::error::Result;
use crate::transform::Transform;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransformOuter {
    pub inputs: Vec<String>,
    #[serde(default)]
    pub key_by: Vec<String>,
    #[serde(default)]
    pub parallelism: Option<usize>,
    #[serde(flatten)]
    pub inner: BoxedTransformConfig,
}

#[derive(Clone, Debug)]
pub struct InputSchema {
    pub input: String,
    pub schema: Schema,
}

pub type BoxedTransformConfig = Box<dyn TransformConfig>;

#[typetag::serde(tag = "type")]
pub trait TransformConfig: DynClone + Debug + Send + Sync {
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn output_names(&self) -> Option<Vec<String>> {
        None
    }

    fn build(&self, name: &str, outer: &TransformOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn TransformProvider>>;
}

dyn_clone::clone_trait_object!(TransformConfig);

pub trait TransformProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
    fn output_schema(&self, output: Option<&str>) -> Option<&Schema>;
    fn create_transform(&self) -> Result<Box<dyn Transform>>;
}

dyn_clone::clone_trait_object!(TransformProvider);
