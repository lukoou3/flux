use serde::{Deserialize, Serialize};

use crate::config::{FormatConfig, SinkConfig, SinkOuter, SinkProvider};
use crate::error::Result;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintSinkConfig {}

#[typetag::serde(name = "print")]
impl SinkConfig for PrintSinkConfig {
    fn build(&self, name: &str, outer: &SinkOuter) -> Result<Box<dyn SinkProvider>> {
        Ok(Box::new(PrintSinkProvider {
            name: name.to_string(),
            inputs: outer.inputs.clone(),
            format: outer.format.clone(),
        }))
    }
}

#[derive(Clone, Debug)]
pub struct PrintSinkProvider {
    pub name: String,
    pub inputs: Vec<String>,
    pub format: Option<FormatConfig>,
}

impl SinkProvider for PrintSinkProvider {
    fn name(&self) -> &str {
        &self.name
    }
}
