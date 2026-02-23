pub mod metabase_dim_search;

pub use metabase_dim_search::MetabaseDimSearchRule;

use crate::rewrite::RewriteRule;

/// All available rewrite rules.
///
/// Used in the server config to enable/disable individual rules.
/// Serialises as snake_case strings, e.g. `metabase_dim_search`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[serde(tag = "kind")]
pub enum RuleKind {
    /// Rewrites Metabase dimension-search queries by eliminating the join.
    MetabaseDimSearch,
}

impl RuleKind {
    pub fn into_rule(self) -> Box<dyn RewriteRule> {
        match self {
            RuleKind::MetabaseDimSearch => Box::new(MetabaseDimSearchRule::new()),
        }
    }
}
