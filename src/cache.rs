use std::time::Duration;

mod path_rules;
mod file_ops;
mod orm;
pub mod get_cached_package_indexes;

/// Max time the last web response from an external host can be reused.
const MAX_CACHE_AGE: Duration = Duration::from_mins(1);
