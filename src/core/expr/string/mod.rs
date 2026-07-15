mod concat;
mod concat_ws;
mod length;
mod lower;
mod replace;
mod split;
mod split_part;
mod substring;
mod trim;
mod upper;

use crate::core::DataType;
use crate::core::expr::{ExpectedInputType, Expr};
use crate::error::{Error, Result};

pub use concat::*;
pub use concat_ws::*;
pub use length::*;
pub use lower::*;
pub use replace::*;
pub use split::*;
pub use split_part::*;
pub use substring::*;
pub use trim::*;
pub use upper::*;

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

fn expect_arg_range(name: &str, args: Vec<Expr>, min: usize, max: usize) -> Result<Vec<Expr>> {
    if (min..=max).contains(&args.len()) {
        Ok(args)
    } else {
        Err(Error::message(format!("{name} requires {min} to {max} arguments, found {}", args.len())))
    }
}

fn string_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::String)
}

fn int_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::Int)
}

fn string_types(count: usize) -> Vec<ExpectedInputType> {
    vec![string_type(); count]
}
