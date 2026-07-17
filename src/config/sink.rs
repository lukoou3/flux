use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::config::BuildContext;
use crate::connector::Sink;
use crate::core::Schema;
use crate::error::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SinkOuter {
    pub inputs: Vec<String>,
    #[serde(default)]
    pub parallelism: Option<u16>,
    #[serde(flatten)]
    pub inner: BoxedSinkConfig,
}

pub type BoxedSinkConfig = Box<dyn SinkConfig>;

#[typetag::serde(tag = "type")]
pub trait SinkConfig: DynClone + Debug + Send + Sync {
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn build(&self, name: &str, input_schema: Schema, context: &BuildContext) -> Result<Box<dyn SinkProvider>>;
}

dyn_clone::clone_trait_object!(SinkConfig);

pub trait SinkProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
    fn create_sink(&self) -> Result<Box<dyn Sink>>;
}

dyn_clone::clone_trait_object!(SinkProvider);
