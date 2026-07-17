use std::any::Any;
use std::cmp::Ordering;

use crate::core::expr::Operator;
use crate::core::physical_expr::{BinaryExpr, PhysicalExpr};
use crate::core::{DataType, Row, Value};
use crate::error::{Error, Result};

#[derive(Debug)]
pub struct BinaryArithmetic {
    left: Box<dyn PhysicalExpr>,
    op: Operator,
    right: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl BinaryArithmetic {
    pub fn new(left: Box<dyn PhysicalExpr>, op: Operator, right: Box<dyn PhysicalExpr>) -> Self {
        let data_type = left.data_type().clone();
        Self {
            left,
            op,
            right,
            data_type,
        }
    }
}

impl BinaryExpr for BinaryArithmetic {
    fn left(&mut self) -> &mut dyn PhysicalExpr {
        self.left.as_mut()
    }

    fn right(&mut self) -> &mut dyn PhysicalExpr {
        self.right.as_mut()
    }

    fn null_safe_eval(&self, left: Value, right: Value) -> Result<Value> {
        eval_arithmetic(left, self.op, right)
    }
}

impl PhysicalExpr for BinaryArithmetic {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_binary(input)
    }
}

#[derive(Debug)]
pub struct BinaryComparison {
    left: Box<dyn PhysicalExpr>,
    op: Operator,
    right: Box<dyn PhysicalExpr>,
}

impl BinaryComparison {
    pub fn new(left: Box<dyn PhysicalExpr>, op: Operator, right: Box<dyn PhysicalExpr>) -> Self {
        Self { left, op, right }
    }
}

impl BinaryExpr for BinaryComparison {
    fn left(&mut self) -> &mut dyn PhysicalExpr {
        self.left.as_mut()
    }

    fn right(&mut self) -> &mut dyn PhysicalExpr {
        self.right.as_mut()
    }

    fn null_safe_eval(&self, left: Value, right: Value) -> Result<Value> {
        eval_comparison(left, self.op, right)
    }
}

impl PhysicalExpr for BinaryComparison {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_binary(input)
    }
}

#[derive(Debug)]
pub struct And {
    left: Box<dyn PhysicalExpr>,
    right: Box<dyn PhysicalExpr>,
}

impl And {
    pub fn new(left: Box<dyn PhysicalExpr>, right: Box<dyn PhysicalExpr>) -> Self {
        Self { left, right }
    }
}

impl PhysicalExpr for And {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let left = self.left.eval(input)?;
        if matches!(left, Value::Boolean(false)) {
            return Ok(Value::Boolean(false));
        }

        let right = self.right.eval(input)?;
        if matches!(right, Value::Boolean(false)) {
            return Ok(Value::Boolean(false));
        }

        match (left, right) {
            (Value::Boolean(true), Value::Boolean(true)) => Ok(Value::Boolean(true)),
            (Value::Null, Value::Boolean(true)) | (Value::Boolean(true), Value::Null) | (Value::Null, Value::Null) => {
                Ok(Value::Null)
            }
            (left, right) => Err(Error::message(format!("AND expects boolean operands, got {left:?} and {right:?}"))),
        }
    }
}

#[derive(Debug)]
pub struct Or {
    left: Box<dyn PhysicalExpr>,
    right: Box<dyn PhysicalExpr>,
}

impl Or {
    pub fn new(left: Box<dyn PhysicalExpr>, right: Box<dyn PhysicalExpr>) -> Self {
        Self { left, right }
    }
}

impl PhysicalExpr for Or {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &DataType::Boolean
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        let left = self.left.eval(input)?;
        if matches!(left, Value::Boolean(true)) {
            return Ok(Value::Boolean(true));
        }

        let right = self.right.eval(input)?;
        if matches!(right, Value::Boolean(true)) {
            return Ok(Value::Boolean(true));
        }

        match (left, right) {
            (Value::Boolean(false), Value::Boolean(false)) => Ok(Value::Boolean(false)),
            (Value::Null, Value::Boolean(false)) | (Value::Boolean(false), Value::Null) | (Value::Null, Value::Null) => {
                Ok(Value::Null)
            }
            (left, right) => Err(Error::message(format!("OR expects boolean operands, got {left:?} and {right:?}"))),
        }
    }
}

fn eval_arithmetic(left: Value, op: Operator, right: Value) -> Result<Value> {
    match op {
        Operator::Plus => numeric_binary(
            left,
            right,
            "+",
            |left, right| Ok(Value::Int(left + right)),
            |left, right| Ok(Value::Long(left + right)),
            |left, right| Ok(Value::Float(left + right)),
            |left, right| Ok(Value::Double(left + right)),
        ),
        Operator::Minus => numeric_binary(
            left,
            right,
            "-",
            |left, right| Ok(Value::Int(left - right)),
            |left, right| Ok(Value::Long(left - right)),
            |left, right| Ok(Value::Float(left - right)),
            |left, right| Ok(Value::Double(left - right)),
        ),
        Operator::Multiply => numeric_binary(
            left,
            right,
            "*",
            |left, right| Ok(Value::Int(left * right)),
            |left, right| Ok(Value::Long(left * right)),
            |left, right| Ok(Value::Float(left * right)),
            |left, right| Ok(Value::Double(left * right)),
        ),
        Operator::Divide => numeric_binary(
            left,
            right,
            "/",
            |_, _| Err(Error::message("int division is not supported; cast to long or double first")),
            |l, r| Ok(if r == 0 { Value::Null } else { Value::Long(l / r) }),
            |_, _| Err(Error::message("float division is not supported; cast to double first")),
            |l, r| Ok(if r == 0.0 { Value::Null } else { Value::Double(l / r) }),
        ),
        Operator::Modulo => numeric_binary(
            left,
            right,
            "%",
            |l, r| Ok(if r == 0 { Value::Null } else { Value::Int(l % r) }),
            |l, r| Ok(if r == 0 { Value::Null } else { Value::Long(l % r) }),
            |l, r| Ok(if r == 0.0 { Value::Null } else { Value::Float(l % r) }),
            |l, r| Ok(if r == 0.0 { Value::Null } else { Value::Double(l % r) }),
        ),
        Operator::BitAnd | Operator::BitOr | Operator::BitXor => eval_bitwise(left, op, right),
        Operator::BitShiftLeft | Operator::BitShiftRight | Operator::BitShiftRightUnsigned => eval_shift(left, op, right),
        _ => Err(Error::message(format!("unsupported arithmetic operator {op:?}"))),
    }
}

fn eval_comparison(left: Value, op: Operator, right: Value) -> Result<Value> {
    let value = match op {
        Operator::Eq => left == right,
        Operator::NotEq => left != right,
        Operator::Lt | Operator::LtEq | Operator::Gt | Operator::GtEq => {
            let ordering = left
                .partial_cmp(&right)
                .ok_or_else(|| Error::message(format!("cannot compare values {left:?} and {right:?}")))?;
            match op {
                Operator::Lt => ordering == Ordering::Less,
                Operator::LtEq => ordering != Ordering::Greater,
                Operator::Gt => ordering == Ordering::Greater,
                Operator::GtEq => ordering != Ordering::Less,
                _ => return Err(Error::message(format!("unsupported ordering comparison operator {op:?}"))),
            }
        }
        _ => {
            return Err(Error::message(format!("unsupported comparison operator {op:?}")));
        }
    };
    Ok(Value::Boolean(value))
}

#[allow(clippy::too_many_arguments)]
fn numeric_binary<FI, FL, FF, FD>(
    left: Value,
    right: Value,
    op: &str,
    int_fn: FI,
    long_fn: FL,
    float_fn: FF,
    double_fn: FD,
) -> Result<Value>
where
    FI: FnOnce(i32, i32) -> Result<Value>,
    FL: FnOnce(i64, i64) -> Result<Value>,
    FF: FnOnce(f32, f32) -> Result<Value>,
    FD: FnOnce(f64, f64) -> Result<Value>,
{
    match (left, right) {
        (Value::Int(left), Value::Int(right)) => int_fn(left, right),
        (Value::Long(left), Value::Long(right)) => long_fn(left, right),
        (Value::Float(left), Value::Float(right)) => float_fn(left, right),
        (Value::Double(left), Value::Double(right)) => double_fn(left, right),
        (left, right) => Err(Error::message(format!(
            "operator {op} expects same numeric operands, got {left:?} and {right:?}"
        ))),
    }
}

fn eval_bitwise(left: Value, op: Operator, right: Value) -> Result<Value> {
    match (left, right) {
        (Value::Int(left), Value::Int(right)) => match op {
            Operator::BitAnd => Ok(Value::Int(left & right)),
            Operator::BitOr => Ok(Value::Int(left | right)),
            Operator::BitXor => Ok(Value::Int(left ^ right)),
            _ => Err(Error::message(format!("unsupported bitwise operator {op:?}"))),
        },
        (Value::Long(left), Value::Long(right)) => match op {
            Operator::BitAnd => Ok(Value::Long(left & right)),
            Operator::BitOr => Ok(Value::Long(left | right)),
            Operator::BitXor => Ok(Value::Long(left ^ right)),
            _ => Err(Error::message(format!("unsupported bitwise operator {op:?}"))),
        },
        (left, right) => Err(Error::message(format!(
            "operator {op:?} expects same integral operands, got {left:?} and {right:?}"
        ))),
    }
}

fn eval_shift(left: Value, op: Operator, right: Value) -> Result<Value> {
    let Value::Int(shift) = right else {
        return Err(Error::message(format!("shift operator {op:?} expects int shift amount")));
    };
    if shift < 0 {
        return Ok(Value::Null);
    }

    match left {
        Value::Int(value) => match op {
            Operator::BitShiftLeft => Ok(Value::Int(value << shift)),
            Operator::BitShiftRight => Ok(Value::Int(value >> shift)),
            Operator::BitShiftRightUnsigned => Ok(Value::Int(((value as u32) >> shift) as i32)),
            _ => Err(Error::message(format!("unsupported shift operator {op:?}"))),
        },
        Value::Long(value) => match op {
            Operator::BitShiftLeft => Ok(Value::Long(value << shift)),
            Operator::BitShiftRight => Ok(Value::Long(value >> shift)),
            Operator::BitShiftRightUnsigned => Ok(Value::Long(((value as u64) >> shift) as i64)),
            _ => Err(Error::message(format!("unsupported shift operator {op:?}"))),
        },
        left => Err(Error::message(format!(
            "shift operator {op:?} expects int or long left operand, got {left:?}"
        ))),
    }
}
