use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::config::FormatConfig;
use crate::error::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LookupOuter {
    pub schema: String,
    #[serde(default)]
    pub format: Option<FormatConfig>,
    #[serde(flatten)]
    pub inner: BoxedLookupConfig,
}

pub type BoxedLookupConfig = Box<dyn LookupConfig>;

#[typetag::serde(tag = "type")]
pub trait LookupConfig: DynClone + Debug + Send + Sync {
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn build(&self, name: &str, outer: &LookupOuter) -> Result<Box<dyn LookupProvider>>;
}

dyn_clone::clone_trait_object!(LookupConfig);

pub trait LookupProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
}

dyn_clone::clone_trait_object!(LookupProvider);
