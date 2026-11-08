use std::collections::HashMap;
use axum::RequestPartsExt as _;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::Uri;

pub struct QueryArgs(madison_ext::Args);
pub struct SuggestArgs(madison_ext::Args, madison_ext::SuggestibleField);

/// Collects repeatable values.
struct Query(HashMap<&'_ str, Vec<&'_ str>>);

impl From<&Uri> for Query {
    fn from(value: &Uri) -> Self<'_> {
        let map = value.query().unwrap_or_default()
            .split('&')
            .map(|s| s.split_once('=').unwrap_or_else(|| (s, "")))
            .flat_map(|(key, val)| val.split(',').map(|v| (key, v)))
            .fold(HashMap::new(), |mut acc, (k, v)| {
                acc.entry(k).or_default().push(v);
                acc
            });
        Self(map)
    }
}

impl Query {
    pub fn take(&mut self, key: &str) -> impl Iterator<Item=&str> {
        self.0.remove(key).into_iter().flatten()
    }

    pub fn take_string(&mut self, key: &str) -> Option<String> {
        self.take(key).last().map(ToOwned::to_owned)
    }

    pub fn take_strings(&mut self, key: &str) -> Vec<String> {
        self.take(key).map(ToOwned::to_owned).collect()
    }

    pub fn take_bool(&mut self, key: &str) -> bool {
        let Some(value) = self.take(key).last() else { return false };
        !(value.eq_ignore_ascii_case("false") || value.eq_ignore_ascii_case("no"))
    }
}

fn extract_args(query: &mut Query) -> Option<madison_ext::Args> {
    use madison_ext::collection_coords::CollectionFilter;
    use madison_ext::package_filter::PackageFilter;

    let out = madison_ext::Args {
        url: query.take_string("url")?,
        sca: CollectionFilter {
            suite: query.remove("s").take_strings(),
            component: query.remove("c").take_strings(),
            architecture: query.remove("a").take_strings(),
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
    let field = match query.take("suggest_field")? {
        "url" => Url(partial_input),
        's' => Sca(Suite(partial_input)),
        'c' => Sca(Component(partial_input)),
        'a' => Sca(Architecture(partial_input)),
        "package" => Packages(PackageNames(partial_input)),
        _ => return None,
    };

    Some(field)
}

impl FromRequestParts<()> for QueryArgs {
    type Rejection = ();
    async fn from_request_parts(parts: &mut Parts, _: ()) -> Result<Self, Self::Rejection> {
        let mut query = parts.uri.into();
        let args = extract_args(&mut query).ok_or(())?;
        Ok(Self(args))
    }
}
impl FromRequestParts<()> for SuggestArgs {
    type Rejection = ();
    async fn from_request_parts(parts: &mut Parts, _: ()) -> Result<Self, Self::Rejection> {
        let mut query = parts.uri.into();
        let args = extract_args(&mut query).ok_or(())?;
        let suggest = extract_suggest(&mut query).ok_or(())?;
        Ok(Self(args, suggest))
    }
}

