use crate::core::expr::{
    Alias, BinaryOperator, Cast, Expr, In, Like, UnresolvedExtractValue, UnresolvedFunction, UnresolvedGenerator,
};
use crate::core::tree_node::{Transformed, TreeNode, TreeNodeContainer, TreeNodeRecursion};
use crate::error::Result;

impl TreeNode for Expr {
    fn apply_children<'n, F: FnMut(&'n Self) -> Result<TreeNodeRecursion>>(&'n self, mut f: F) -> Result<TreeNodeRecursion> {
        for child in self.children() {
            if f(child)? == TreeNodeRecursion::Stop {
                return Ok(TreeNodeRecursion::Stop);
            }
        }
        Ok(TreeNodeRecursion::Continue)
    }

    fn map_children<F: FnMut(Self) -> Result<Transformed<Self>>>(self, mut f: F) -> Result<Transformed<Self>> {
        Ok(match self {
            Expr::UnresolvedAttribute(_)
            | Expr::UnresolvedStar(_)
            | Expr::BoundReference(_)
            | Expr::AttributeReference(_)
            | Expr::Literal(_) => Transformed::no(self),
            Expr::UnresolvedAlias(child) => f(*child)?.update_data(|child| Expr::UnresolvedAlias(Box::new(child))),
            Expr::UnresolvedExtractValue(UnresolvedExtractValue { child, extraction }) => (child, extraction)
                .map_elements(f)?
                .update_data(|(child, extraction)| Expr::UnresolvedExtractValue(UnresolvedExtractValue::new(child, extraction))),
            Expr::Alias(Alias { child, name, expr_id }) => {
                f(*child)?.update_data(|child| Expr::Alias(Alias::new_with_expr_id(child, name, expr_id)))
            }
            Expr::Cast(Cast { child, data_type }) => f(*child)?.update_data(|child| Expr::Cast(Cast::new(child, data_type))),
            Expr::Not(child) => f(*child)?.update_data(Expr::not),
            Expr::IsNull(child) => f(*child)?.update_data(Expr::is_null),
            Expr::IsNotNull(child) => f(*child)?.update_data(Expr::is_not_null),
            Expr::BinaryOperator(BinaryOperator { left, op, right }) => (left, right)
                .map_elements(f)?
                .update_data(|(left, right)| Expr::BinaryOperator(BinaryOperator::new(left, op, right))),
            Expr::Like(Like { expr, pattern }) => (expr, pattern)
                .map_elements(f)?
                .update_data(|(expr, pattern)| Expr::Like(Like::new(expr, pattern))),
            Expr::RLike(Like { expr, pattern }) => (expr, pattern)
                .map_elements(f)?
                .update_data(|(expr, pattern)| Expr::RLike(Like::new(expr, pattern))),
            Expr::In(In { value, list }) => (value, list)
                .map_elements(f)?
                .update_data(|(value, list)| Expr::In(In::new(value, list))),
            Expr::ScalarFunction(function) => {
                let args = function.args().into_iter().cloned().collect::<Vec<_>>();
                args.map_elements(f)?
                    .map_data(|args| function.rewrite_args(args).map(Expr::ScalarFunction))?
            }
            Expr::Generator(generator) => {
                let args = generator.args().into_iter().cloned().collect::<Vec<_>>();
                args.map_elements(f)?
                    .map_data(|args| generator.rewrite_args(args).map(Expr::Generator))?
            }
            Expr::UnresolvedFunction(UnresolvedFunction { name, arguments }) => arguments
                .map_elements(f)?
                .update_data(|arguments| Expr::UnresolvedFunction(UnresolvedFunction { name, arguments })),
            Expr::UnresolvedGenerator(UnresolvedGenerator { name, arguments }) => arguments
                .map_elements(f)?
                .update_data(|arguments| Expr::UnresolvedGenerator(UnresolvedGenerator { name, arguments })),
        })
    }
}

impl<'a> TreeNodeContainer<'a, Self> for Expr {
    fn apply_elements<F: FnMut(&'a Self) -> Result<TreeNodeRecursion>>(&'a self, mut f: F) -> Result<TreeNodeRecursion> {
        f(self)
    }

    fn map_elements<F: FnMut(Self) -> Result<Transformed<Self>>>(self, mut f: F) -> Result<Transformed<Self>> {
        f(self)
    }
}
