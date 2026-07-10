use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SourceConfig, SourceOuter, SourceProvider};
use crate::connector::Source;
use crate::core::{RowRef, Schema, parse_schema};
use crate::error::{Error, Result};
use crate::format::Decoder;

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
        let schema = parse_schema(&outer.schema)?;
        let format = outer
            .format
            .clone()
            .ok_or_else(|| Error::message(format!("file source '{name}' is missing format")))?;
        Ok(Box::new(FileSourceProvider {
            name: name.to_string(),
            schema,
            format,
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

pub struct FileSource {
    path: PathBuf,
    decoder: Box<dyn Decoder>,
    reader: Option<BufReader<File>>,
    line: Vec<u8>,
}

impl FileSource {
    pub fn new(path: PathBuf, decoder: Box<dyn Decoder>) -> Self {
        Self {
            path,
            decoder,
            reader: None,
            line: Vec::new(),
        }
    }
}

impl Source for FileSource {
    fn open(&mut self) -> Result<()> {
        let file = File::open(&self.path)
            .map_err(|err| Error::message(format!("failed to open source file '{}': {err}", self.path.display())))?;
        self.reader = Some(BufReader::new(file));
        Ok(())
    }

    fn poll_next(&mut self) -> Result<Option<RowRef>> {
        let reader = self
            .reader
            .as_mut()
            .ok_or_else(|| Error::message("file source is not open"))?;

        self.line.clear();
        let bytes = reader.read_until(b'\n', &mut self.line)?;
        if bytes == 0 {
            return Ok(None);
        }
        while matches!(self.line.last(), Some(b'\n' | b'\r')) {
            self.line.pop();
        }
        if self.line.is_empty() {
            return Err(Error::message("empty source line"));
        }
        self.decoder.decode(&self.line).map(Some)
    }

    fn close(&mut self) -> Result<()> {
        self.reader = None;
        Ok(())
    }
}
