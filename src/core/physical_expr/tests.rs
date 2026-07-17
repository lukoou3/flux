use crate::core::expr::{Expr, Operator};
use crate::core::physical_expr::{In, Predicate, Projection, create_physical_expr};
use crate::core::{DataType, GenericRow, Value};

#[test]
fn eval_arithmetic_expression() {
    let expr = Expr::col(0, DataType::Int)
        .binary(Operator::Plus, Expr::col(1, DataType::Int))
        .binary(Operator::Multiply, Expr::int_lit(2));
    let mut physical = create_physical_expr(&expr).unwrap();
    let row = GenericRow::new(vec![Value::int(3), Value::int(4)]);

    assert_eq!(physical.eval(&row).unwrap(), Value::int(14));
}

#[test]
fn eval_three_valued_and() {
    let expr = Expr::col(0, DataType::Boolean).and(Expr::col(1, DataType::Boolean));
    let mut physical = create_physical_expr(&expr).unwrap();

    let row = GenericRow::new(vec![Value::Null, Value::boolean(true)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Null);

    let row = GenericRow::new(vec![Value::Null, Value::boolean(false)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::boolean(false));
}

#[test]
fn projection_evaluates_fields() {
    let mut projection = Projection::new(vec![
        Expr::col(1, DataType::String),
        Expr::col(0, DataType::Int).binary(Operator::Plus, Expr::int_lit(1)),
    ])
    .unwrap();
    let row = GenericRow::new(vec![Value::int(41), Value::string("alice")]);
    let output = projection.apply(&row).unwrap();

    assert_eq!(output.values(), &[Value::string("alice"), Value::int(42)]);
}

#[test]
fn predicate_treats_null_as_false() {
    let mut predicate = Predicate::from_expr(&Expr::col(0, DataType::Int).gt(Expr::int_lit(10))).unwrap();
    let row = GenericRow::new(vec![Value::Null]);

    assert!(!predicate.eval(&row).unwrap());
}

#[test]
fn rlike_matches_regular_expression() {
    let expr = Expr::col(0, DataType::String).rlike(Expr::string_lit("^user-[0-9]+$"));
    let mut physical = create_physical_expr(&expr).unwrap();

    let row = GenericRow::new(vec![Value::string("user-42")]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Boolean(true));

    let row = GenericRow::new(vec![Value::string("device-42")]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Boolean(false));
}

#[test]
fn like_matches_sql_pattern() {
    let expr = Expr::col(0, DataType::String).like(Expr::string_lit("user-%"));
    let mut physical = create_physical_expr(&expr).unwrap();

    let row = GenericRow::new(vec![Value::string("user-42")]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Boolean(true));

    let row = GenericRow::new(vec![Value::string("device-42")]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Boolean(false));
}

#[test]
fn direct_in_expression_uses_linear_in() {
    let expr =
        Expr::col(0, DataType::Int).in_list(vec![Expr::int_lit(1), Expr::int_lit(2), Expr::null_lit().cast(DataType::Int)]);
    let mut physical = create_physical_expr(&expr).unwrap();
    assert!(physical.as_any().is::<In>());

    let row = GenericRow::new(vec![Value::int(3)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Null);

    let row = GenericRow::new(vec![Value::int(2)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::boolean(true));
}

#[test]
fn in_with_runtime_list_uses_linear_in() {
    let expr = Expr::col(0, DataType::Int).in_list(vec![Expr::col(1, DataType::Int), Expr::int_lit(2)]);
    let mut physical = create_physical_expr(&expr).unwrap();
    assert!(physical.as_any().is::<In>());

    let row = GenericRow::new(vec![Value::int(1), Value::int(1)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::boolean(true));
}
