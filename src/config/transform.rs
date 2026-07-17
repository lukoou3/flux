use std::collections::BTreeMap;
use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::config::LookupProvider;
use crate::core::{Schema, Session};
use crate::error::{Error, Result};
use crate::memory::MemoryTableManager;
use crate::transform::Transform;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransformOuter {
    pub inputs: Vec<String>,
    #[serde(default)]
    pub key_by: Vec<String>,
    #[serde(default)]
    pub parallelism: Option<u16>,
    #[serde(flatten)]
    pub inner: BoxedTransformConfig,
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

    fn build(&self, name: &str, input_schemas: Vec<InputSchema>, context: &BuildContext) -> Result<Box<dyn TransformProvider>>;
}

dyn_clone::clone_trait_object!(TransformConfig);

pub trait TransformProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
    fn output_schema(&self, output: Option<&str>) -> Option<&Schema>;
    fn create_transform(&self) -> Result<Box<dyn Transform>>;
}

dyn_clone::clone_trait_object!(TransformProvider);

#[derive(Clone, Debug)]
pub struct InputSchema {
    pub input: String,
    pub schema: Schema,
}

#[derive(Clone, Debug, Default)]
pub struct BuildContext {
    pub session: Session,
    pub lookups: BTreeMap<String, Box<dyn LookupProvider>>,
    pub memory_tables: MemoryTableManager,
}

pub fn single_input_schema<'a>(kind: &str, name: &str, input_schemas: &'a [InputSchema]) -> Result<&'a Schema> {
    match input_schemas {
        [input_schema] => Ok(&input_schema.schema),
        [] => Err(Error::message(format!("{kind} '{name}' expects one input, but got none"))),
        _ => Err(Error::message(format!(
            "{kind} '{name}' expects one input, but got {}",
            input_schemas.len()
        ))),
    }
}

pub fn union_input_schema(kind: &str, name: &str, input_schemas: &[InputSchema]) -> Result<Schema> {
    let Some(first) = input_schemas.first() else {
        return Err(Error::message(format!("{kind} '{name}' expects at least one input schema")));
    };

    for input_schema in &input_schemas[1..] {
        if input_schema.schema != first.schema {
            return Err(Error::message(format!(
                "{kind} '{name}' expects all input schemas to be equal, but input '{}' has schema '{}', expected '{}'",
                input_schema.input, input_schema.schema, first.schema
            )));
        }
    }

    Ok(first.schema.clone())
}
