use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::config::FormatConfig;
use crate::error::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SinkOuter {
    pub inputs: Vec<String>,
    #[serde(default)]
    pub format: Option<FormatConfig>,
    #[serde(flatten)]
    pub inner: BoxedSinkConfig,
}

pub type BoxedSinkConfig = Box<dyn SinkConfig>;

#[typetag::serde(tag = "type")]
pub trait SinkConfig: DynClone + Debug + Send + Sync {
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn build(&self, name: &str, outer: &SinkOuter) -> Result<Box<dyn SinkProvider>>;
}

dyn_clone::clone_trait_object!(SinkConfig);

pub trait SinkProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
}

dyn_clone::clone_trait_object!(SinkProvider);
