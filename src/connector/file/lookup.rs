use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, LookupConfig, LookupOuter, LookupProvider};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileLookupConfig {
    pub path: String,
}

#[typetag::serde(name = "file")]
impl LookupConfig for FileLookupConfig {
    fn validate(&self) -> Result<()> {
        if self.path.trim().is_empty() {
            return Err(Error::message("file lookup path is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, outer: &LookupOuter) -> Result<Box<dyn LookupProvider>> {
        Ok(Box::new(FileLookupProvider {
            name: name.to_string(),
            schema: outer.schema.clone(),
            format: outer.format.clone(),
            path: self.path.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct FileLookupProvider {
    pub name: String,
    pub schema: String,
    pub format: Option<FormatConfig>,
    pub path: String,
}

impl LookupProvider for FileLookupProvider {
    fn name(&self) -> &str {
        &self.name
    }
}
