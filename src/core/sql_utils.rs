use std::collections::HashMap;
use std::sync::Arc;

use crate::core::Schema;
use crate::core::analysis::Analyzer;
use crate::core::expr::Expr;
use crate::core::logical_plan::{Expression, Filter, LogicalPlan, RelationPlaceholder};
use crate::core::optimizer::Optimizer;
use crate::error::{Error, Result};
use crate::sql;

pub fn sql_plan(sql_text: &str, schema: &Schema) -> Result<LogicalPlan> {
    let plan = sql::parse_query(sql_text)?;
    analyze_and_optimize(plan, temp_views(schema))
}

pub fn parse_filter(condition: &str, schema: &Schema) -> Result<Filter> {
    let condition = sql::parse_expr(condition)?;
    let plan = LogicalPlan::Filter(Filter::new(condition, Arc::new(relation(schema))));
    match analyze_and_optimize(plan, HashMap::new())? {
        LogicalPlan::Filter(filter) => Ok(filter),
        plan => Err(Error::message(format!("expected filter plan, got {plan:?}"))),
    }
}

pub fn parse_expr(sql_text: &str, schema: &Schema) -> Result<Expression> {
    let expr = sql::parse_expr(sql_text)?;
    let expr = match expr {
        Expr::Alias(_) | Expr::AttributeReference(_) | Expr::UnresolvedAttribute(_) => expr,
        expr => Expr::UnresolvedAlias(Box::new(expr)),
    };
    let plan = LogicalPlan::Expression(Expression::new(expr, Arc::new(relation(schema))));
    match analyze_and_optimize(plan, HashMap::new())? {
        LogicalPlan::Expression(expression) => Ok(expression),
        plan => Err(Error::message(format!("expected expression plan, got {plan:?}"))),
    }
}

fn analyze_and_optimize(plan: LogicalPlan, temp_views: HashMap<String, RelationPlaceholder>) -> Result<LogicalPlan> {
    let plan = Analyzer::new(temp_views).analyze(plan)?;
    Optimizer::new().optimize(plan)
}

fn temp_views(schema: &Schema) -> HashMap<String, RelationPlaceholder> {
    HashMap::from([("tbl".to_string(), relation_placeholder("tbl", schema))])
}

fn relation(schema: &Schema) -> LogicalPlan {
    LogicalPlan::RelationPlaceholder(relation_placeholder("tbl", schema))
}

fn relation_placeholder(name: &str, schema: &Schema) -> RelationPlaceholder {
    RelationPlaceholder::new(name, schema.to_attributes())
}

#[cfg(test)]
mod tests {
    use crate::core::logical_plan::LogicalPlan;
    use crate::core::parse_schema;

    use super::*;

    #[test]
    fn analyze_sql_plan() {
        let schema = parse_schema("id int, age int").unwrap();
        let plan = sql_plan("select id, age + 1 as next_age from tbl where age > 18", &schema).unwrap();

        let output = plan.output().unwrap();
        assert_eq!(output[0].name, "id");
        assert_eq!(output[1].name, "next_age");
        assert!(matches!(plan, LogicalPlan::Project(_)));
    }

    #[test]
    fn analyze_filter() {
        let schema = parse_schema("id int, age int").unwrap();
        let filter = parse_filter("age > 18", &schema).unwrap();

        assert_eq!(filter.condition.data_type(), Some(&crate::core::DataType::Boolean));
    }

    #[test]
    fn analyze_expression() {
        let schema = parse_schema("id int, age int").unwrap();
        let expression = parse_expr("age + 1", &schema).unwrap();

        assert_eq!(expression.expr.to_attribute().unwrap().name, "(`age` + 1)");
    }

    #[test]
    fn analyze_scalar_function() {
        let schema = parse_schema("id int, name string").unwrap();
        let expression = parse_expr("length(name)", &schema).unwrap();

        assert_eq!(expression.expr.to_attribute().unwrap().name, "length(`name`)");
        assert_eq!(expression.expr.data_type(), Some(&crate::core::DataType::Int));
    }

    #[test]
    fn reject_invalid_scalar_function_argument_type() {
        let schema = parse_schema("tags array<string>").unwrap();

        assert!(parse_expr("length(tags)", &schema).is_err());
    }

    #[test]
    fn reject_invalid_boolean_expression_type() {
        let schema = parse_schema("id int").unwrap();

        assert!(parse_filter("id and true", &schema).is_err());
    }

    #[test]
    fn reject_invalid_arithmetic_expression_type() {
        let schema = parse_schema("id int").unwrap();

        assert!(parse_expr("id + true", &schema).is_err());
    }

    #[test]
    fn divide_ints_are_coerced_to_long() {
        let schema = parse_schema("id int").unwrap();
        let expression = parse_expr("id / 2", &schema).unwrap();

        assert_eq!(expression.expr.data_type(), Some(&crate::core::DataType::Long));
    }

    #[test]
    fn compare_string_and_number_promotes_to_string() {
        let schema = parse_schema("id int").unwrap();
        let filter = parse_filter("id = '1'", &schema).unwrap();

        assert_eq!(filter.condition.data_type(), Some(&crate::core::DataType::Boolean));
    }

    #[test]
    fn in_list_uses_wider_common_type() {
        let schema = parse_schema("id int").unwrap();
        let filter = parse_filter("id in (1L, 2L)", &schema).unwrap();

        assert_eq!(filter.condition.data_type(), Some(&crate::core::DataType::Boolean));
    }

    #[test]
    fn function_argument_conversion_casts_atomic_to_string() {
        let schema = parse_schema("id int").unwrap();
        let expression = parse_expr("length(id)", &schema).unwrap();

        assert_eq!(expression.expr.data_type(), Some(&crate::core::DataType::Int));
    }

    #[test]
    fn analyze_struct_field_access() {
        let schema = parse_schema("profile struct<age:int,name:string>").unwrap();
        let expression = parse_expr("profile.name", &schema).unwrap();

        assert_eq!(expression.expr.to_attribute().unwrap().name, "name");
        assert_eq!(expression.expr.data_type(), Some(&crate::core::DataType::String));
    }

    #[test]
    fn analyze_cast_struct_field_keeps_field_alias() {
        let schema = parse_schema("profile struct<age:int,name:string>").unwrap();
        let expression = parse_expr("cast(profile.name as string)", &schema).unwrap();

        assert_eq!(expression.expr.to_attribute().unwrap().name, "name");
        assert_eq!(expression.expr.data_type(), Some(&crate::core::DataType::String));
    }

    #[test]
    fn analyze_array_item_access() {
        let schema = parse_schema("tags array<string>").unwrap();
        let expression = parse_expr("tags[0]", &schema).unwrap();

        assert_eq!(expression.expr.to_attribute().unwrap().name, "`tags`[0]");
        assert_eq!(expression.expr.data_type(), Some(&crate::core::DataType::String));
    }
}
