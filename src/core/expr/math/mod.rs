mod bin;
mod ceil;
mod floor;
mod pow;
mod round;

use crate::core::DataType;
use crate::core::expr::{ExpectedInputType, Expr};
use crate::error::{Error, Result};

pub use bin::*;
pub use ceil::*;
pub use floor::*;
pub use pow::*;
pub use round::*;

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

fn double_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::Double)
}

fn int_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::Int)
}

fn boolean_type() -> ExpectedInputType {
    ExpectedInputType::Type(DataType::Boolean)
}

fn long_or_double_type() -> ExpectedInputType {
    ExpectedInputType::AnyOf(vec![
        ExpectedInputType::Type(DataType::Double),
        ExpectedInputType::Type(DataType::Long),
    ])
}

fn int_or_long_type() -> ExpectedInputType {
    ExpectedInputType::AnyOf(vec![
        ExpectedInputType::Type(DataType::Int),
        ExpectedInputType::Type(DataType::Long),
    ])
}
