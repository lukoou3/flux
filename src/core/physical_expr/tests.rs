use crate::core::expr::{Expr, Operator};
use crate::core::physical_expr::{Predicate, Projection, create_physical_expr};
use crate::core::{DataType, GenericRow, Value};

#[test]
fn eval_arithmetic_expression() {
    let expr = Expr::col(0, DataType::Int)
        .binary(Operator::Plus, Expr::col(1, DataType::Int))
        .binary(Operator::Multiply, Expr::int_lit(2));
    let physical = create_physical_expr(&expr).unwrap();
    let row = GenericRow::new(vec![Value::int(3), Value::int(4)]);

    assert_eq!(physical.eval(&row).unwrap(), Value::int(14));
}

#[test]
fn eval_three_valued_and() {
    let expr = Expr::col(0, DataType::Boolean).and(Expr::col(1, DataType::Boolean));
    let physical = create_physical_expr(&expr).unwrap();

    let row = GenericRow::new(vec![Value::Null, Value::boolean(true)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::Null);

    let row = GenericRow::new(vec![Value::Null, Value::boolean(false)]);
    assert_eq!(physical.eval(&row).unwrap(), Value::boolean(false));
}

#[test]
fn projection_evaluates_fields() {
    let projection = Projection::new(vec![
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
    let predicate = Predicate::from_expr(&Expr::col(0, DataType::Int).gt(Expr::int_lit(10))).unwrap();
    let row = GenericRow::new(vec![Value::Null]);

    assert!(!predicate.eval(&row).unwrap());
}
