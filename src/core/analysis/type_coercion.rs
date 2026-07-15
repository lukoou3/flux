use crate::core::DataType;
use crate::core::analysis::AnalyzerRule;
use crate::core::expr::{BinaryOperator, Expr, In, Like, Operator};
use crate::core::logical_plan::LogicalPlan;
use crate::core::tree_node::Transformed;
use crate::error::Result;

pub fn type_coercion_rules() -> Vec<Box<dyn AnalyzerRule>> {
    vec![Box::new(TypeCoercion)]
}

#[derive(Debug)]
pub struct TypeCoercion;

impl AnalyzerRule for TypeCoercion {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            Expr::BinaryOperator(BinaryOperator { left, op, right }) => coerce_binary(*left, op, *right),
            Expr::In(In { value, list }) => coerce_in(*value, list),
            Expr::Like(Like { expr, pattern }) => coerce_like(*expr, *pattern, false),
            Expr::RLike(Like { expr, pattern }) => coerce_like(*expr, *pattern, true),
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "TypeCoercion"
    }
}

fn coerce_binary(left: Expr, op: Operator, right: Expr) -> Result<Transformed<Expr>> {
    let Some(left_type) = left.data_type().cloned() else {
        return Ok(Transformed::no(Expr::BinaryOperator(BinaryOperator::new(
            Box::new(left),
            op,
            Box::new(right),
        ))));
    };
    let Some(right_type) = right.data_type().cloned() else {
        return Ok(Transformed::no(Expr::BinaryOperator(BinaryOperator::new(
            Box::new(left),
            op,
            Box::new(right),
        ))));
    };

    let target = match op {
        Operator::And | Operator::Or => None,
        Operator::BitAnd | Operator::BitOr | Operator::BitXor => common_integral_type(&left_type, &right_type),
        Operator::BitShiftLeft | Operator::BitShiftRight | Operator::BitShiftRightUnsigned => {
            let left_target = if left_type.is_integral() {
                left_type.clone()
            } else {
                DataType::Long
            };
            let right_target = DataType::Int;
            let new_left = cast_if_needed(left, &left_type, &left_target);
            let new_right = cast_if_needed(right, &right_type, &right_target);
            return Ok(Transformed::new_transformed(
                Expr::BinaryOperator(BinaryOperator::new(Box::new(new_left), op, Box::new(new_right))),
                left_type != left_target || right_type != right_target,
            ));
        }
        Operator::Divide => common_type(&left_type, &right_type).map(|data_type| match data_type {
            DataType::Int => DataType::Long,
            DataType::Float => DataType::Double,
            data_type => data_type,
        }),
        _ => common_type(&left_type, &right_type),
    };

    let Some(target) = target else {
        return Ok(Transformed::no(Expr::BinaryOperator(BinaryOperator::new(
            Box::new(left),
            op,
            Box::new(right),
        ))));
    };

    let new_left = cast_if_needed(left, &left_type, &target);
    let new_right = cast_if_needed(right, &right_type, &target);
    Ok(Transformed::new_transformed(
        Expr::BinaryOperator(BinaryOperator::new(Box::new(new_left), op, Box::new(new_right))),
        left_type != target || right_type != target,
    ))
}

fn coerce_in(value: Expr, list: Vec<Expr>) -> Result<Transformed<Expr>> {
    let Some(value_type) = value.data_type().cloned() else {
        return Ok(Transformed::no(Expr::In(In::new(Box::new(value), list))));
    };

    let mut changed = false;
    let list = list
        .into_iter()
        .map(|expr| {
            if let Some(data_type) = expr.data_type().cloned() {
                let target = common_type(&value_type, &data_type).unwrap_or_else(|| value_type.clone());
                changed |= data_type != target;
                cast_if_needed(expr, &data_type, &target)
            } else {
                expr
            }
        })
        .collect();
    Ok(Transformed::new_transformed(Expr::In(In::new(Box::new(value), list)), changed))
}

fn coerce_like(expr: Expr, pattern: Expr, regex: bool) -> Result<Transformed<Expr>> {
    let expr_type = expr.data_type().cloned();
    let pattern_type = pattern.data_type().cloned();
    let new_expr = expr_type
        .as_ref()
        .map(|data_type| cast_if_needed(expr.clone(), data_type, &DataType::String))
        .unwrap_or_else(|| expr.clone());
    let new_pattern = pattern_type
        .as_ref()
        .map(|data_type| cast_if_needed(pattern.clone(), data_type, &DataType::String))
        .unwrap_or_else(|| pattern.clone());
    let changed = expr_type.is_some_and(|data_type| data_type != DataType::String)
        || pattern_type.is_some_and(|data_type| data_type != DataType::String);
    let like = Like::new(Box::new(new_expr), Box::new(new_pattern));
    Ok(Transformed::new_transformed(
        if regex { Expr::RLike(like) } else { Expr::Like(like) },
        changed,
    ))
}

fn common_type(left: &DataType, right: &DataType) -> Option<DataType> {
    if left == right {
        Some(left.clone())
    } else if *left == DataType::Null {
        Some(right.clone())
    } else if *right == DataType::Null {
        Some(left.clone())
    } else if left.is_numeric() && right.is_numeric() {
        common_numeric_type(left, right)
    } else {
        None
    }
}

fn common_integral_type(left: &DataType, right: &DataType) -> Option<DataType> {
    if left == right && left.is_integral() {
        Some(left.clone())
    } else if *left == DataType::Null && right.is_integral() {
        Some(right.clone())
    } else if *right == DataType::Null && left.is_integral() {
        Some(left.clone())
    } else if left.is_integral() && right.is_integral() {
        Some(DataType::Long)
    } else {
        None
    }
}

fn common_numeric_type(left: &DataType, right: &DataType) -> Option<DataType> {
    let rank = |data_type: &DataType| match data_type {
        DataType::Int => Some(0),
        DataType::Long => Some(1),
        DataType::Float => Some(2),
        DataType::Double => Some(3),
        _ => None,
    };
    match rank(left)?.max(rank(right)?) {
        0 => Some(DataType::Int),
        1 => Some(DataType::Long),
        2 => Some(DataType::Float),
        _ => Some(DataType::Double),
    }
}

fn cast_if_needed(expr: Expr, from: &DataType, to: &DataType) -> Expr {
    if from == to { expr } else { expr.cast(to.clone()) }
}
