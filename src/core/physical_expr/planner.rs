use crate::core::expr::{
    BinaryOperator, BoundReference as LogicalBoundReference, Cast as LogicalCast, Expr, Literal as LogicalLiteral, Operator,
};
use crate::core::physical_expr::{
    And, BinaryArithmetic, BinaryComparison, BoundReference, Cast, In, IsNotNull, IsNull, Like, Literal, Not, Or, PhysicalExpr,
    RLike,
};
use crate::error::{Error, Result};

pub fn create_physical_expr(expr: &Expr) -> Result<Box<dyn PhysicalExpr>> {
    match expr {
        Expr::BoundReference(LogicalBoundReference { ordinal, data_type }) => {
            Ok(Box::new(BoundReference::new(*ordinal, data_type.clone())))
        }
        Expr::Literal(LogicalLiteral { value, data_type }) => Ok(Box::new(Literal::new(value.clone(), data_type.clone()))),
        Expr::Alias(alias) => create_physical_expr(&alias.child),
        Expr::UnresolvedAlias(child) => create_physical_expr(child),
        Expr::Cast(LogicalCast { child, data_type }) => Ok(Box::new(Cast::new(create_physical_expr(child)?, data_type.clone()))),
        Expr::Not(child) => Ok(Box::new(Not::new(create_physical_expr(child)?))),
        Expr::IsNull(child) => Ok(Box::new(IsNull::new(create_physical_expr(child)?))),
        Expr::IsNotNull(child) => Ok(Box::new(IsNotNull::new(create_physical_expr(child)?))),
        Expr::In(in_expr) => {
            let list = in_expr.list.iter().map(create_physical_expr).collect::<Result<Vec<_>>>()?;
            Ok(Box::new(In::new(create_physical_expr(&in_expr.value)?, list)))
        }
        Expr::Like(like) => Ok(Box::new(Like::new(
            create_physical_expr(&like.expr)?,
            create_physical_expr(&like.pattern)?,
        ))),
        Expr::RLike(like) => Ok(Box::new(RLike::new(
            create_physical_expr(&like.expr)?,
            create_physical_expr(&like.pattern)?,
        ))),
        Expr::ScalarFunction(function) => function.create_physical_expr(),
        Expr::Generator(_) => Err(Error::message(format!(
            "generator expression cannot be planned as a scalar physical expression: {expr:?}"
        ))),
        Expr::BinaryOperator(BinaryOperator { left, op, right }) => create_binary_physical_expr(left, *op, right),
        Expr::UnresolvedAttribute(_)
        | Expr::UnresolvedStar(_)
        | Expr::UnresolvedExtractValue(_)
        | Expr::AttributeReference(_)
        | Expr::UnresolvedFunction(_)
        | Expr::UnresolvedGenerator(_) => {
            Err(Error::message(format!("expression must be analyzed before physical planning: {expr:?}")))
        }
    }
}

fn create_binary_physical_expr(left: &Expr, op: Operator, right: &Expr) -> Result<Box<dyn PhysicalExpr>> {
    let left = create_physical_expr(left)?;
    let right = create_physical_expr(right)?;
    match op {
        Operator::And => Ok(Box::new(And::new(left, right))),
        Operator::Or => Ok(Box::new(Or::new(left, right))),
        Operator::Eq | Operator::NotEq | Operator::Lt | Operator::LtEq | Operator::Gt | Operator::GtEq => {
            Ok(Box::new(BinaryComparison::new(left, op, right)))
        }
        Operator::Plus
        | Operator::Minus
        | Operator::Multiply
        | Operator::Divide
        | Operator::Modulo
        | Operator::BitAnd
        | Operator::BitOr
        | Operator::BitXor
        | Operator::BitShiftLeft
        | Operator::BitShiftRight
        | Operator::BitShiftRightUnsigned => Ok(Box::new(BinaryArithmetic::new(left, op, right))),
    }
}
