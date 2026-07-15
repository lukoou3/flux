use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SinkConfig, SinkProvider};
use crate::connector::Sink;
use crate::core::{Row, Schema};
use crate::error::Result;
use crate::format::Encoder;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintSinkConfig {
    pub format: FormatConfig,
}

#[typetag::serde(name = "print")]
impl SinkConfig for PrintSinkConfig {
    fn build(&self, name: &str, input_schema: Schema) -> Result<Box<dyn SinkProvider>> {
        Ok(Box::new(PrintSinkProvider {
            name: name.to_string(),
            format: self.format.clone(),
            input_schema,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct PrintSinkProvider {
    pub name: String,
    pub format: FormatConfig,
    pub input_schema: Schema,
}

impl SinkProvider for PrintSinkProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn create_sink(&self) -> Result<Box<dyn Sink>> {
        Ok(Box::new(PrintSink::new(self.format.create_encoder(self.input_schema.clone())?)))
    }
}

pub struct PrintSink {
    encoder: Box<dyn Encoder>,
}

impl PrintSink {
    pub fn new(encoder: Box<dyn Encoder>) -> Self {
        Self { encoder }
    }
}

impl Sink for PrintSink {
    fn invoke(&mut self, row: &dyn Row) -> Result<()> {
        let bytes = self.encoder.encode(row)?;
        println!("{}", String::from_utf8_lossy(bytes));
        Ok(())
    }
}
