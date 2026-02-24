use std::collections::HashMap;

/// A set of foreign-key relationships, keyed by `"db.table.column"` strings.
///
/// Used to translate join-side WHERE predicates into equivalent dim-side
/// predicates when both sides reference the same primary key through
/// different FK paths.
///
/// Example: given `events_v1.content_company_id → companies.id`
/// and `sites.company_id → companies.id`, a predicate
/// `events_v1.content_company_id = X` can be rewritten to `sites.company_id = X`.
#[derive(Debug, Clone, Default)]
pub struct ForeignKeyMap {
    /// Normalised (lowercase) `"db.table.col"` → `"db.table.col"` FK map.
    map: HashMap<String, String>,
}

impl ForeignKeyMap {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build from a raw string map (as parsed from config YAML).
    /// Keys and values are normalised to lowercase.
    pub fn from_raw(raw: HashMap<String, String>) -> Self {
        let map = raw.into_iter().map(|(k, v)| (k.to_lowercase(), v.to_lowercase())).collect();
        Self { map }
    }

    /// Forward lookup: `"db.table.col"` → `"db.table.col"` FK target.
    pub fn lookup(&self, key: &str) -> Option<&str> {
        self.map.get(&key.to_lowercase()).map(String::as_str)
    }

    /// Reverse lookup: given a dim table (e.g. `"kwords.sites"`) and a FK
    /// target (e.g. `"kwords.companies.id"`), return the column name in the
    /// dim table that points to that target (e.g. `"company_id"`).
    pub fn reverse_lookup_col(&self, table: &str, target: &str) -> Option<&str> {
        let prefix = format!("{}.", table.to_lowercase());
        let target_lc = target.to_lowercase();
        self.map.iter().find_map(|(k, v)| {
            if v == &target_lc && k.starts_with(&prefix) {
                Some(k[prefix.len()..].as_ref())
            } else {
                None
            }
        })
    }
}
