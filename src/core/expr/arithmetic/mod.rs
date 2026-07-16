mod bitwise_not;
mod greatest;
mod least;
mod unary_minus;

use crate::core::expr::Expr;
use crate::error::{Error, Result};

pub use bitwise_not::*;
pub use greatest::*;
pub use least::*;
pub use unary_minus::*;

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

fn expect_at_least(name: &str, args: Vec<Expr>, min: usize) -> Result<Vec<Expr>> {
    if args.len() >= min {
        Ok(args)
    } else {
        Err(Error::message(format!("{name} requires at least {min} arguments, found {}", args.len())))
    }
}
