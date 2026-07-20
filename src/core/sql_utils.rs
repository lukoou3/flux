use std::sync::Arc;

use crate::core::Schema;
use crate::core::analysis::Analyzer;
use crate::core::expr::Expr;
use crate::core::logical_plan::{Expression, Filter, LogicalPlan, RelationPlaceholder};
use crate::core::optimizer::Optimizer;
use crate::core::session::Session;
use crate::error::{Error, Result};
use crate::sql;
use tracing::info;

pub fn sql_plan(sql_text: &str, schema: &Schema) -> Result<LogicalPlan> {
    sql_plan_with_session(sql_text, schema, &Session::new())
}

pub fn sql_plan_with_session(sql_text: &str, schema: &Schema, base_session: &Session) -> Result<LogicalPlan> {
    let plan = sql::parse_query(sql_text)?;
    analyze_and_optimize("sqlPlan", sql_text, plan, session_with_input(base_session, schema)?)
}

pub fn parse_filter(condition: &str, schema: &Schema) -> Result<Filter> {
    let condition_expr = sql::parse_expr(condition)?;
    let plan = LogicalPlan::Filter(Filter::new(condition_expr, Arc::new(relation(schema))));
    match analyze_and_optimize("parseFilter", condition, plan, Session::new())? {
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
    match analyze_and_optimize("parseExpression", sql_text, plan, Session::new())? {
        LogicalPlan::Expression(expression) => Ok(expression),
        plan => Err(Error::message(format!("expected expression plan, got {plan:?}"))),
    }
}

fn analyze_and_optimize(label: &str, sql_text: &str, plan: LogicalPlan, session: Session) -> Result<LogicalPlan> {
    info!("{label} for {sql_text}:");
    info!("parsed plan:\n{plan}");

    let analyzed = Analyzer::new(session).analyze(plan)?;
    info!("analyzed plan:\n{analyzed}");

    let optimized = Optimizer::new().optimize(analyzed)?;
    info!("optimized plan:\n{optimized}");
    Ok(optimized)
}

fn session_with_input(base_session: &Session, schema: &Schema) -> Result<Session> {
    let mut session = base_session.clone();
    session.register_temp_view("tbl", schema.clone())?;
    Ok(session)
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

    #[test]
    fn analyze_lookup_join_from_session() {
        let schema = parse_schema("id int, cate_id int").unwrap();
        let lookup_schema = parse_schema("cate_id int, cate_name string").unwrap();
        let mut session = Session::new();
        session.register_lookup("category_lookup", lookup_schema).unwrap();

        let plan = sql_plan_with_session(
            "select a.id, b.cate_name from tbl a left join category_lookup b on a.cate_id = b.cate_id",
            &schema,
            &session,
        )
        .unwrap();

        let output = plan.output().unwrap();
        assert_eq!(output[0].name, "id");
        assert_eq!(output[1].name, "cate_name");
        assert!(contains_lookup_relation(&plan));
    }

    fn contains_lookup_relation(plan: &LogicalPlan) -> bool {
        match plan {
            LogicalPlan::LookupRelation(_) => true,
            LogicalPlan::Project(project) => contains_lookup_relation(&project.child),
            LogicalPlan::Filter(filter) => contains_lookup_relation(&filter.child),
            LogicalPlan::Generate(generate) => contains_lookup_relation(&generate.child),
            LogicalPlan::Aggregate(aggregate) => contains_lookup_relation(&aggregate.child),
            LogicalPlan::SubqueryAlias(alias) => contains_lookup_relation(&alias.child),
            LogicalPlan::Join(join) => contains_lookup_relation(&join.left) || contains_lookup_relation(&join.right),
            LogicalPlan::Expression(expression) => contains_lookup_relation(&expression.child),
            LogicalPlan::RelationPlaceholder(_) | LogicalPlan::UnresolvedRelation(_) | LogicalPlan::OneRowRelation => false,
        }
    }
}
