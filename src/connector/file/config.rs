use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SourceConfig, SourceProvider};
use crate::connector::Source;
use crate::connector::file::FileSource;
use crate::core::Schema;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileSourceConfig {
    pub path: String,
    pub format: FormatConfig,
}

#[typetag::serde(name = "file")]
impl SourceConfig for FileSourceConfig {
    fn validate(&self) -> Result<()> {
        if self.path.trim().is_empty() {
            return Err(Error::message("file source path is empty"));
        }
        Ok(())
    }

    fn build(&self, name: &str, schema: Schema) -> Result<Box<dyn SourceProvider>> {
        Ok(Box::new(FileSourceProvider {
            name: name.to_string(),
            schema,
            format: self.format.clone(),
            path: PathBuf::from(&self.path),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct FileSourceProvider {
    pub name: String,
    pub schema: Schema,
    pub format: FormatConfig,
    pub path: PathBuf,
}

impl SourceProvider for FileSourceProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn schema(&self) -> &Schema {
        &self.schema
    }

    fn create_source(&self) -> Result<Box<dyn Source>> {
        Ok(Box::new(FileSource::new(
            self.path.clone(),
            self.format.create_decoder(self.schema.clone())?,
        )))
    }
}
