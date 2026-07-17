use serde::{Deserialize, Serialize};

use crate::config::{BoxedEncoderConfig, BuildContext, SinkConfig, SinkProvider};
use crate::connector::Sink;
use crate::connector::print::PrintSink;
use crate::core::Schema;
use crate::error::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintSinkConfig {
    pub format: BoxedEncoderConfig,
}

#[typetag::serde(name = "print")]
impl SinkConfig for PrintSinkConfig {
    fn build(&self, name: &str, input_schema: Schema, _context: &BuildContext) -> Result<Box<dyn SinkProvider>> {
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
    pub format: BoxedEncoderConfig,
    pub input_schema: Schema,
}

impl SinkProvider for PrintSinkProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn create_sink(&self) -> Result<Box<dyn Sink>> {
        Ok(Box::new(PrintSink::new(self.format.build(self.input_schema.clone())?)))
    }
}
