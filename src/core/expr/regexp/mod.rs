mod regexp_extract;
mod regexp_replace;

use crate::core::DataType;
use crate::core::expr::{ExpectedInputType, Expr};
use crate::error::{Error, Result};

pub use regexp_extract::*;
pub use regexp_replace::*;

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

fn int_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::Int)
}
