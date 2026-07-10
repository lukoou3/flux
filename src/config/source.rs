use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::config::FormatConfig;
use crate::connector::Source;
use crate::core::Schema;
use crate::error::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceOuter {
    pub schema: String,
    #[serde(default)]
    pub format: Option<FormatConfig>,
    #[serde(flatten)]
    pub inner: BoxedSourceConfig,
}

pub type BoxedSourceConfig = Box<dyn SourceConfig>;

#[typetag::serde(tag = "type")]
pub trait SourceConfig: DynClone + Debug + Send + Sync {
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn build(&self, name: &str, outer: &SourceOuter) -> Result<Box<dyn SourceProvider>>;
}

dyn_clone::clone_trait_object!(SourceConfig);

pub trait SourceProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
    fn schema(&self) -> &Schema;
    fn create_source(&self) -> Result<Box<dyn Source>>;
}

dyn_clone::clone_trait_object!(SourceProvider);
