use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, InputSchema, SinkConfig, SinkOuter, SinkProvider};
use crate::connector::Sink;
use crate::core::{Row, Schema};
use crate::error::{Error, Result};
use crate::format::Encoder;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintSinkConfig {}

#[typetag::serde(name = "print")]
impl SinkConfig for PrintSinkConfig {
    fn build(&self, name: &str, outer: &SinkOuter, input_schemas: Vec<InputSchema>) -> Result<Box<dyn SinkProvider>> {
        let format = outer
            .format
            .clone()
            .ok_or_else(|| Error::message(format!("print sink '{name}' is missing format")))?;
        let input_schema = common_input_schema(name, input_schemas)?;
        Ok(Box::new(PrintSinkProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            format,
            input_schema,
        }))
    }
}

fn common_input_schema(name: &str, input_schemas: Vec<InputSchema>) -> Result<Schema> {
    let mut input_schemas = input_schemas.into_iter();
    let first = input_schemas
        .next()
        .ok_or_else(|| Error::message(format!("print sink '{name}' expects at least one input schema")))?
        .schema;
    for input in input_schemas {
        if input.schema != first {
            return Err(Error::message(format!(
                "print sink '{name}' expects all input schemas to be equal, but input '{}' has schema '{}', expected '{}'",
                input.input, input.schema, first
            )));
        }
    }
    Ok(first)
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
