mod get_json_int;
mod get_json_object;
mod json_to_structs;

use crate::core::DataType;
use crate::core::expr::{ExpectedInputType, Expr};
use crate::error::{Error, Result};

pub use get_json_int::*;
pub use get_json_object::*;
pub use json_to_structs::*;

fn expect_arg_count(name: &str, args: Vec<Expr>, expected: usize) -> Result<Vec<Expr>> {
    if args.len() == expected {
        Ok(args)
    } else {
        Err(Error::message(format!(
            "{name} requires {expected} argument{}, found {}",
            if expected == 1 { "" } else { "s" },
            args.len()
        )))
    }
}

fn string_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::String)
}

fn string_or_binary_type() -> ExpectedInputType {
    ExpectedInputType::AnyOf(vec![
        ExpectedInputType::Type(DataType::String),
        ExpectedInputType::Type(DataType::Binary),
    ])
}
