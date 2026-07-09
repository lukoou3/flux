use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SourceConfig, SourceOuter, SourceProvider};
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileSourceConfig {
    pub path: String,
}

#[typetag::serde(name = "file")]
impl SourceConfig for FileSourceConfig {
    fn validate(&self) -> Result<()> {
        if self.path.trim().is_empty() {
            return Err(Error::message("file source path is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, outer: &SourceOuter) -> Result<Box<dyn SourceProvider>> {
        Ok(Box::new(FileSourceProvider {
            name: name.to_string(),
            schema: outer.schema.clone(),
            format: outer.format.clone(),
            path: self.path.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct FileSourceProvider {
    pub name: String,
    pub schema: String,
    pub format: Option<FormatConfig>,
    pub path: String,
}

impl SourceProvider for FileSourceProvider {
    fn name(&self) -> &str {
        &self.name
    }
}
