use axum::extract::FromRequestParts;
use axum::http::{StatusCode, Uri};
use axum::http::request::Parts;
use std::collections::HashMap;
use percent_encoding::percent_decode_str;

pub struct QueryArgs(pub madison_ext::Args);
pub struct SuggestArgs(pub madison_ext::Args, pub madison_ext::SuggestibleField);

/// Collects repeatable values.
struct Query<'a>(HashMap<&'a str, Vec<String>>);

impl<'source> From<&'source Uri> for Query<'source> {
    fn from(value: &'source Uri) -> Self {
        let mut map = HashMap::<&'source str, Vec<_>>::new();

        for param_entry_str in value.query().unwrap_or_default().split('&') {
            let (key, val_str) = param_entry_str.split_once('=').unwrap_or((param_entry_str, ""));
            map.entry(key).or_default().extend(
                val_str.split(',').map(|s| percent_decode_str(s).decode_utf8_lossy().to_string())
            );
        }

        Self(map)
    }
}

impl Query<'_> {
    pub fn take(&mut self, key: &str) -> impl Iterator<Item=String> {
        self.0.remove(key).into_iter().flatten()
    }

    pub fn take_string(&mut self, key: &str) -> Option<String> {
        self.take(key).last()
    }

    pub fn take_strings(&mut self, key: &str) -> Vec<String> {
        self.take(key).collect()
    }

    pub fn take_bool(&mut self, key: &str) -> bool {
        let Some(value) = self.take(key).last() else { return false };
        let is_negative = value.eq_ignore_ascii_case("false") || value.eq_ignore_ascii_case("no");
        !is_negative
    }
}

fn extract_args(query: &mut Query) -> Option<madison_ext::Args> {
    use madison_ext::collection_coords::CollectionFilter;
    use madison_ext::package_filter::PackageFilter;

    let out = madison_ext::Args {
        url: query.take_string("url")?,
        sca: CollectionFilter {
            suite: query.take_strings("s"),
            component: query.take_strings("c"),
            architecture: query.take_strings("a"),
        },
        packages: PackageFilter {
            package_names: query.take_strings("package"),
            source_and_binary: query.take_bool("S"),
        },
    };

    Some(out)
}

fn extract_suggest(query: &mut Query) -> Option<madison_ext::SuggestibleField> {
    use madison_ext::SuggestibleField::*;
    use madison_ext::collection_coords::SuggestibleField::*;
    use madison_ext::package_filter::SuggestibleField::*;

    let partial_input = query.take_string("partial_input").unwrap_or_default();
    let field = match query.take("suggest_field").last()?.as_str() {
        "url" => Url(partial_input),
        "s" => Sca(Suite(partial_input)),
        "c" => Sca(Component(partial_input)),
        "a" => Sca(Architecture(partial_input)),
        "package" => Packages(PackageNames(partial_input)),
        _ => return None,
    };

    Some(field)
}

impl<T: Sync> FromRequestParts<T> for QueryArgs {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _: &T) -> Result<Self, Self::Rejection> {
        let mut query = (&parts.uri).into();
        let args = extract_args(&mut query).ok_or(StatusCode::BAD_REQUEST)?;
        Ok(Self(args))
    }
}

impl<T: Sync> FromRequestParts<T> for SuggestArgs {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _: &T) -> Result<Self, Self::Rejection> {
        let mut query = (&parts.uri).into();
        let args = extract_args(&mut query).ok_or(StatusCode::BAD_REQUEST)?;
        let suggest = extract_suggest(&mut query).ok_or(StatusCode::BAD_REQUEST)?;
        Ok(Self(args, suggest))
    }
}

