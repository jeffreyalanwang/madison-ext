use std::time::Duration;

mod path_rules;
mod file_ops;
pub mod orm;
pub mod query;

/// Max time the last web response from an external host can be reused.
const MAX_CACHE_AGE: Duration = Duration::from_mins(1);
