use crate::core::DataType;
use crate::core::analysis::AnalyzerRule;
use crate::core::expr::{BinaryOperator, CaseWhen, Coalesce, ExpectedInputType, Expr, Greatest, If, In, Least, Like, Operator};
use crate::core::logical_plan::LogicalPlan;
use crate::core::tree_node::Transformed;
use crate::error::Result;

pub fn type_coercion_rules() -> Vec<Box<dyn AnalyzerRule>> {
    vec![
        Box::new(InConversion),
        Box::new(CaseWhenCoercion),
        Box::new(IfCoercion),
        Box::new(LeastGreatestCoercion),
        Box::new(PromoteStrings),
        Box::new(FunctionArgumentConversion),
        Box::new(ImplicitTypeCasts),
    ]
}

#[derive(Debug)]
pub struct InConversion;

impl AnalyzerRule for InConversion {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::In(In { value, list }) => coerce_in(*value, list),
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "InConversion"
    }
}

#[derive(Debug)]
pub struct CaseWhenCoercion;

impl AnalyzerRule for CaseWhenCoercion {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::ScalarFunction(function) => {
                let Some(case_when) = function.as_any().downcast_ref::<CaseWhen>() else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };

                let value_types = case_when
                    .branches
                    .iter()
                    .map(|(_, value)| value.data_type().cloned())
                    .chain(std::iter::once(case_when.else_value.data_type().cloned()))
                    .collect::<Option<Vec<_>>>();
                let Some(value_types) = value_types else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };
                let Some(common_type) = find_wider_common_type(value_types) else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };

                let mut changed = false;
                let branches = case_when
                    .branches
                    .iter()
                    .map(|(condition, value)| {
                        let new_value = cast_if_not_same_type(value.clone(), &common_type);
                        changed |= &new_value != value;
                        (condition.clone(), new_value)
                    })
                    .collect::<Vec<_>>();
                let else_value = cast_if_not_same_type(case_when.else_value.as_ref().clone(), &common_type);
                changed |= else_value != *case_when.else_value;

                Ok(Transformed::new_transformed(
                    Expr::ScalarFunction(Box::new(CaseWhen::new(branches, else_value))),
                    changed,
                ))
            }
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "CaseWhenCoercion"
    }
}

#[derive(Debug)]
pub struct IfCoercion;

impl AnalyzerRule for IfCoercion {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::ScalarFunction(function) => {
                let Some(if_expr) = function.as_any().downcast_ref::<If>() else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };
                let Some(true_type) = if_expr.true_value.data_type().cloned() else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };
                let Some(false_type) = if_expr.false_value.data_type().cloned() else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };
                let Some(common_type) = find_wider_common_type(vec![true_type, false_type]) else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };

                let true_value = cast_if_not_same_type(if_expr.true_value.as_ref().clone(), &common_type);
                let false_value = cast_if_not_same_type(if_expr.false_value.as_ref().clone(), &common_type);
                let changed = true_value != *if_expr.true_value || false_value != *if_expr.false_value;
                Ok(Transformed::new_transformed(
                    Expr::ScalarFunction(Box::new(If::new(if_expr.predicate.as_ref().clone(), true_value, false_value))),
                    changed,
                ))
            }
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "IfCoercion"
    }
}

#[derive(Debug)]
pub struct LeastGreatestCoercion;

impl AnalyzerRule for LeastGreatestCoercion {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::ScalarFunction(function) => {
                if let Some(least) = function.as_any().downcast_ref::<Least>() {
                    match coerce_orderable_children(least.children.clone(), |children| {
                        Expr::ScalarFunction(Box::new(Least::new(children)))
                    }) {
                        Some(result) => result,
                        None => Ok(Transformed::no(Expr::ScalarFunction(function))),
                    }
                } else if let Some(greatest) = function.as_any().downcast_ref::<Greatest>() {
                    match coerce_orderable_children(greatest.children.clone(), |children| {
                        Expr::ScalarFunction(Box::new(Greatest::new(children)))
                    }) {
                        Some(result) => result,
                        None => Ok(Transformed::no(Expr::ScalarFunction(function))),
                    }
                } else {
                    Ok(Transformed::no(Expr::ScalarFunction(function)))
                }
            }
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "LeastGreatestCoercion"
    }
}

fn coerce_orderable_children(children: Vec<Expr>, build: impl FnOnce(Vec<Expr>) -> Expr) -> Option<Result<Transformed<Expr>>> {
    let types = children
        .iter()
        .map(|child| child.data_type().cloned())
        .collect::<Option<Vec<_>>>()?;
    let common_type = find_wider_type_without_string_promotion(types)?;
    if !common_type.is_orderable() {
        return None;
    }

    let mut changed = false;
    let children = children
        .into_iter()
        .map(|child| {
            let new_child = cast_if_not_same_type(child.clone(), &common_type);
            changed |= new_child != child;
            new_child
        })
        .collect::<Vec<_>>();

    Some(Ok(Transformed::new_transformed(build(children), changed)))
}

#[derive(Debug)]
pub struct PromoteStrings;

impl AnalyzerRule for PromoteStrings {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::BinaryOperator(BinaryOperator { left, op, right })
                if comparison_operator(op)
                    && find_common_type_for_binary_comparison(left.data_type(), right.data_type()).is_some() =>
            {
                let common_type = find_common_type_for_binary_comparison(left.data_type(), right.data_type())
                    .expect("checked common comparison type");
                Ok(Transformed::yes(Expr::BinaryOperator(BinaryOperator::new(
                    Box::new(cast_if_not_same_type(*left, &common_type)),
                    op,
                    Box::new(cast_if_not_same_type(*right, &common_type)),
                ))))
            }
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "PromoteStrings"
    }
}

#[derive(Debug)]
pub struct FunctionArgumentConversion;

impl AnalyzerRule for FunctionArgumentConversion {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::ScalarFunction(function) => {
                if let Some(coalesce) = function.as_any().downcast_ref::<Coalesce>() {
                    return coerce_coalesce(coalesce.children.clone())
                        .map(|transformed| transformed.update_data(|expr| Expr::ScalarFunction(Box::new(Coalesce::new(expr)))));
                }

                let Some(expected_types) = function.expected_input_types() else {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                };

                let args = function.args().into_iter().cloned().collect::<Vec<_>>();
                if args.len() != expected_types.len() {
                    return Ok(Transformed::no(Expr::ScalarFunction(function)));
                }

                let mut changed = false;
                let mut new_args = Vec::with_capacity(args.len());
                for (arg, expected_type) in args.into_iter().zip(expected_types.into_iter()) {
                    let Some(data_type) = arg.data_type().cloned() else {
                        new_args.push(arg);
                        continue;
                    };
                    if expected_type.accepts_type(&data_type) {
                        new_args.push(arg);
                    } else if let Some(target_type) = implicit_cast(&data_type, &expected_type) {
                        changed |= data_type != target_type;
                        new_args.push(cast_if_not_same_type(arg, &target_type));
                    } else {
                        new_args.push(arg);
                    }
                }

                if changed {
                    function
                        .rewrite_args(new_args)
                        .map(|function| Transformed::yes(Expr::ScalarFunction(function)))
                } else {
                    Ok(Transformed::no(Expr::ScalarFunction(function)))
                }
            }
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "FunctionArgumentConversion"
    }
}

fn coerce_coalesce(children: Vec<Expr>) -> Result<Transformed<Vec<Expr>>> {
    let Some(first_type) = children.first().and_then(Expr::data_type).cloned() else {
        return Ok(Transformed::no(children));
    };
    if children.iter().all(|child| child.data_type() == Some(&first_type)) {
        return Ok(Transformed::no(children));
    }

    let Some(types) = children
        .iter()
        .map(|child| child.data_type().cloned())
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(Transformed::no(children));
    };
    let Some(common_type) = find_wider_common_type(types) else {
        return Ok(Transformed::no(children));
    };
    let children = children
        .into_iter()
        .map(|child| cast_if_not_same_type(child, &common_type))
        .collect();
    Ok(Transformed::yes(children))
}

#[derive(Debug)]
pub struct ImplicitTypeCasts;

impl AnalyzerRule for ImplicitTypeCasts {
    fn analyze(&self, plan: LogicalPlan) -> Result<Transformed<LogicalPlan>> {
        plan.transform_up_expressions(|expr| match expr {
            expr if !expr.children_resolved() => Ok(Transformed::no(expr)),
            Expr::BinaryOperator(BinaryOperator { left, op, right }) => coerce_binary(*left, op, *right),
            Expr::Like(Like { expr, pattern }) => coerce_like(*expr, *pattern, false),
            Expr::RLike(Like { expr, pattern }) => coerce_like(*expr, *pattern, true),
            expr => Ok(Transformed::no(expr)),
        })
    }

    fn name(&self) -> &str {
        "ImplicitTypeCasts"
    }
}

fn coerce_binary(left: Expr, op: Operator, right: Expr) -> Result<Transformed<Expr>> {
    let Some(left_type) = left.data_type().cloned() else {
        return Ok(Transformed::no(binary_expr(left, op, right)));
    };
    let Some(right_type) = right.data_type().cloned() else {
        return Ok(Transformed::no(binary_expr(left, op, right)));
    };

    if shift_operator(op) {
        let left_target = if left_type.is_integral() {
            left_type.clone()
        } else {
            DataType::Long
        };
        let right_target = DataType::Int;
        return Ok(Transformed::new_transformed(
            binary_expr(cast_if_not_same_type(left, &left_target), op, cast_if_not_same_type(right, &right_target)),
            left_type != left_target || right_type != right_target,
        ));
    }

    if op == Operator::Divide && left_type == right_type && left_type != DataType::Long && left_type != DataType::Double {
        let common_type = if left_type == DataType::Float {
            DataType::Double
        } else {
            DataType::Long
        };
        return Ok(Transformed::yes(binary_expr(
            cast_if_not_same_type(left, &common_type),
            op,
            cast_if_not_same_type(right, &common_type),
        )));
    }

    if left_type == right_type {
        return Ok(Transformed::no(binary_expr(left, op, right)));
    }

    let Some(common_type) = find_tightest_common_type(left_type.clone(), right_type.clone()) else {
        return Ok(Transformed::no(binary_expr(left, op, right)));
    };

    let should_cast = match op {
        Operator::Plus | Operator::Minus | Operator::Multiply | Operator::Divide | Operator::Modulo => common_type.is_numeric(),
        Operator::BitAnd | Operator::BitOr | Operator::BitXor => common_type.is_integral(),
        Operator::Eq | Operator::NotEq | Operator::Lt | Operator::LtEq | Operator::Gt | Operator::GtEq => {
            common_type.is_numeric() || common_type == DataType::String
        }
        Operator::And | Operator::Or => common_type == DataType::Boolean,
        Operator::BitShiftLeft | Operator::BitShiftRight | Operator::BitShiftRightUnsigned => false,
    };

    if should_cast {
        Ok(Transformed::yes(binary_expr(
            cast_if_not_same_type(left, &common_type),
            op,
            cast_if_not_same_type(right, &common_type),
        )))
    } else {
        Ok(Transformed::no(binary_expr(left, op, right)))
    }
}

fn coerce_in(value: Expr, list: Vec<Expr>) -> Result<Transformed<Expr>> {
    let mut types = Vec::with_capacity(list.len() + 1);
    let Some(value_type) = value.data_type().cloned() else {
        return Ok(Transformed::no(Expr::In(In::new(Box::new(value), list))));
    };
    types.push(value_type.clone());
    for expr in &list {
        let Some(data_type) = expr.data_type().cloned() else {
            return Ok(Transformed::no(Expr::In(In::new(Box::new(value), list))));
        };
        types.push(data_type);
    }

    if types.iter().all(|data_type| data_type == &value_type) {
        return Ok(Transformed::no(Expr::In(In::new(Box::new(value), list))));
    }

    match find_wider_common_type(types) {
        Some(common_type) => Ok(Transformed::yes(Expr::In(In::new(
            Box::new(cast_if_not_same_type(value, &common_type)),
            list.into_iter()
                .map(|expr| cast_if_not_same_type(expr, &common_type))
                .collect(),
        )))),
        None => Ok(Transformed::no(Expr::In(In::new(Box::new(value), list)))),
    }
}

fn coerce_like(expr: Expr, pattern: Expr, regex: bool) -> Result<Transformed<Expr>> {
    let expr_type = expr.data_type().cloned();
    let pattern_type = pattern.data_type().cloned();
    let new_expr = expr_type
        .as_ref()
        .map(|data_type| {
            cast_if_not_same_type(
                expr.clone(),
                &implicit_cast(data_type, &ExpectedInputType::Type(DataType::String)).unwrap_or(DataType::String),
            )
        })
        .unwrap_or_else(|| expr.clone());
    let new_pattern = pattern_type
        .as_ref()
        .map(|data_type| {
            cast_if_not_same_type(
                pattern.clone(),
                &implicit_cast(data_type, &ExpectedInputType::Type(DataType::String)).unwrap_or(DataType::String),
            )
        })
        .unwrap_or_else(|| pattern.clone());
    let changed = expr_type.is_some_and(|data_type| data_type != DataType::String)
        || pattern_type.is_some_and(|data_type| data_type != DataType::String);
    let like = Like::new(Box::new(new_expr), Box::new(new_pattern));
    Ok(Transformed::new_transformed(
        if regex { Expr::RLike(like) } else { Expr::Like(like) },
        changed,
    ))
}

fn find_tightest_common_type(left: DataType, right: DataType) -> Option<DataType> {
    match (left, right) {
        (left, right) if left == right => Some(left),
        (left, DataType::Null) => Some(left),
        (DataType::Null, right) => Some(right),
        (left, right) if left.is_numeric() && right.is_numeric() => NUMERIC_PRECEDENCE
            .iter()
            .rfind(|data_type| **data_type == left || **data_type == right)
            .cloned(),
        _ => None,
    }
}

static NUMERIC_PRECEDENCE: [DataType; 4] = [DataType::Int, DataType::Long, DataType::Float, DataType::Double];

fn find_common_type_for_binary_comparison(left: Option<&DataType>, right: Option<&DataType>) -> Option<DataType> {
    match (left?, right?) {
        (DataType::String, DataType::Null) | (DataType::Null, DataType::String) => Some(DataType::String),
        (DataType::String, right) if right.is_atomic() && right != &DataType::String => Some(DataType::String),
        (left, DataType::String) if left.is_atomic() && left != &DataType::String => Some(DataType::String),
        _ => None,
    }
}

fn find_wider_common_type(types: Vec<DataType>) -> Option<DataType> {
    let (string_types, non_string_types): (Vec<_>, Vec<_>) = types.into_iter().partition(has_string_type);
    string_types
        .into_iter()
        .chain(non_string_types)
        .fold(Some(DataType::Null), |result, current| {
            result.and_then(|data_type| find_wider_type_for_two(data_type, current))
        })
}

fn find_wider_type_without_string_promotion(types: Vec<DataType>) -> Option<DataType> {
    types.into_iter().fold(Some(DataType::Null), |result, current| {
        result.and_then(|data_type| find_tightest_common_type(data_type, current))
    })
}

fn find_wider_type_for_two(left: DataType, right: DataType) -> Option<DataType> {
    find_tightest_common_type(left.clone(), right.clone()).or_else(|| string_promotion(&left, &right))
}

fn string_promotion(left: &DataType, right: &DataType) -> Option<DataType> {
    match (left, right) {
        (DataType::String, right) if right.is_atomic() && right != &DataType::Binary && right != &DataType::Boolean => {
            Some(DataType::String)
        }
        (left, DataType::String) if left.is_atomic() && left != &DataType::Binary && left != &DataType::Boolean => {
            Some(DataType::String)
        }
        _ => None,
    }
}

fn has_string_type(data_type: &DataType) -> bool {
    match data_type {
        DataType::String => true,
        DataType::Array(element_type) => has_string_type(element_type),
        _ => false,
    }
}

fn implicit_cast(input_type: &DataType, expected_type: &ExpectedInputType) -> Option<DataType> {
    match (input_type, expected_type) {
        (input_type, expected_type) if expected_type.accepts_type(input_type) => Some(input_type.clone()),
        (DataType::Null, expected_type) => Some(expected_type.default_concrete_type()),
        (DataType::String, ExpectedInputType::Numeric) => Some(DataType::Double),
        (input_type, expected_type) if input_type.is_numeric() && expected_type.is_numeric() => {
            Some(expected_type.default_concrete_type())
        }
        (DataType::String, expected_type) if expected_type.is_numeric() => Some(expected_type.default_concrete_type()),
        (DataType::String, ExpectedInputType::Type(DataType::Date)) => Some(DataType::Date),
        (DataType::String, ExpectedInputType::Type(DataType::Timestamp)) => Some(DataType::Timestamp),
        (DataType::String, ExpectedInputType::Type(DataType::Binary)) => Some(DataType::Binary),
        (input_type, ExpectedInputType::Type(DataType::String)) if input_type.is_atomic() => Some(DataType::String),
        (input_type, ExpectedInputType::AnyOf(expected_types)) => expected_types
            .iter()
            .find_map(|expected_type| implicit_cast(input_type, expected_type)),
        _ => None,
    }
}

fn cast_if_not_same_type(expr: Expr, target_type: &DataType) -> Expr {
    match expr.data_type() {
        Some(data_type) if data_type == target_type => expr,
        _ => expr.cast(target_type.clone()),
    }
}

fn binary_expr(left: Expr, op: Operator, right: Expr) -> Expr {
    Expr::BinaryOperator(BinaryOperator::new(Box::new(left), op, Box::new(right)))
}

fn comparison_operator(op: Operator) -> bool {
    matches!(
        op,
        Operator::Eq | Operator::NotEq | Operator::Lt | Operator::LtEq | Operator::Gt | Operator::GtEq
    )
}

fn shift_operator(op: Operator) -> bool {
    matches!(op, Operator::BitShiftLeft | Operator::BitShiftRight | Operator::BitShiftRightUnsigned)
}
