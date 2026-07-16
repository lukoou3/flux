use serde::{Deserialize, Serialize};

use crate::config::{DecoderConfig, EncoderConfig};
use crate::core::Schema;
use crate::error::Result;
use crate::format::json::{JsonDecoder, JsonEncoder};
use crate::format::{Decoder, Encoder};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JsonDecoderConfig;

#[typetag::serde(name = "json")]
impl DecoderConfig for JsonDecoderConfig {
    fn build(&self, schema: Schema) -> Result<Box<dyn Decoder>> {
        Ok(Box::new(JsonDecoder::new(schema)))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct JsonEncoderConfig {
    #[serde(default)]
    pub pretty: bool,
    #[serde(default)]
    pub write_null: bool,
}

#[typetag::serde(name = "json")]
impl EncoderConfig for JsonEncoderConfig {
    fn build(&self, schema: Schema) -> Result<Box<dyn Encoder>> {
        Ok(Box::new(JsonEncoder::new(schema).pretty(self.pretty).write_null(self.write_null)))
    }
}
