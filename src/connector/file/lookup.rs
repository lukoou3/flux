use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, LookupConfig, LookupProvider};
use crate::core::Schema;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileLookupConfig {
    pub path: String,
    pub format: FormatConfig,
}

#[typetag::serde(name = "file")]
impl LookupConfig for FileLookupConfig {
    fn validate(&self) -> Result<()> {
        if self.path.trim().is_empty() {
            return Err(Error::message("file lookup path is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, schema: Schema) -> Result<Box<dyn LookupProvider>> {
        Ok(Box::new(FileLookupProvider {
            name: name.to_string(),
            schema,
            format: self.format.clone(),
            path: self.path.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct FileLookupProvider {
    pub name: String,
    pub schema: Schema,
    pub format: FormatConfig,
    pub path: String,
}

impl LookupProvider for FileLookupProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn schema(&self) -> &Schema {
        &self.schema
    }
}
