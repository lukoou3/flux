use std::fmt::Debug;

use dyn_clone::DynClone;

use crate::core::Schema;
use crate::error::Result;
use crate::format::{Decoder, Encoder};

pub type BoxedDecoderConfig = Box<dyn DecoderConfig>;
pub type BoxedEncoderConfig = Box<dyn EncoderConfig>;

#[typetag::serde(tag = "type")]
pub trait DecoderConfig: DynClone + Debug + Send + Sync {
    fn build(&self, schema: Schema) -> Result<Box<dyn Decoder>>;
}

dyn_clone::clone_trait_object!(DecoderConfig);

#[typetag::serde(tag = "type")]
pub trait EncoderConfig: DynClone + Debug + Send + Sync {
    fn build(&self, schema: Schema) -> Result<Box<dyn Encoder>>;
}

dyn_clone::clone_trait_object!(EncoderConfig);
