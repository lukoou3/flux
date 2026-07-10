use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SinkConfig, SinkOuter, SinkProvider};
use crate::connector::Sink;
use crate::core::{Row, Schema};
use crate::error::{Error, Result};
use crate::format::Encoder;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintSinkConfig {}

#[typetag::serde(name = "print")]
impl SinkConfig for PrintSinkConfig {
    fn build(&self, name: &str, outer: &SinkOuter, input_schema: Schema) -> Result<Box<dyn SinkProvider>> {
        let format = outer
            .format
            .clone()
            .ok_or_else(|| Error::message(format!("print sink '{name}' is missing format")))?;
        Ok(Box::new(PrintSinkProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            format,
            input_schema,
        }))
    }
}

#[derive(Clone, Debug)]
pub struct PrintSinkProvider {
    pub name: String,
    pub inputs: Vec<String>,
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
