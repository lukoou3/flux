use std::fmt::Debug;

use dyn_clone::DynClone;
use serde::{Deserialize, Serialize};

use crate::connector::LookupFunction;
use crate::core::Schema;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LookupOuter {
    pub schema: String,
    #[serde(flatten)]
    pub inner: BoxedLookupConfig,
}

pub type BoxedLookupConfig = Box<dyn LookupConfig>;

#[typetag::serde(tag = "type")]
pub trait LookupConfig: DynClone + Debug + Send + Sync {
    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn build(&self, name: &str, schema: Schema) -> Result<Box<dyn LookupProvider>>;
}

dyn_clone::clone_trait_object!(LookupConfig);

pub trait LookupProvider: DynClone + Debug + Send + Sync {
    fn name(&self) -> &str;
    fn schema(&self) -> &Schema;

    fn create_lookup_function(&self, _keys: Vec<usize>) -> Result<Box<dyn LookupFunction>> {
        Err(Error::message(format!(
            "lookup '{}' does not support creating lookup function yet",
            self.name()
        )))
    }
}

dyn_clone::clone_trait_object!(LookupProvider);
