use std::fmt::Debug;
use reqwest::Url;

#[cfg(test)]
mod test_fixtures;
mod parse;
mod orphans;

fn main() {
    println!("Hello, world!");
}

#[derive(Debug, Clone)]
struct SuggestArgs<const ALLOW_NETWORK_REQUEST: bool> {
    url: Url,
    suite: String,
    component: String,
    architecture: String,
    package_name: String,
}

enum Suggestable {
    Suite, Component, Architecture, PackageName
}

#[derive(Debug, Clone)]
struct RunArgs {
    url: Url,
    suite: Option<String>,
    component: Option<String>,
    architecture: Option<String>,
    package_names: Vec<String>,
    source_and_binary: bool,
}

fn suggest<const ALLOW_NETWORK_REQUESTS: bool>(_args: SuggestArgs<ALLOW_NETWORK_REQUESTS>, _suggest: Suggestable) {
    
}

fn run(_args: RunArgs) {

}

#[cfg(test)]
mod tests {

    #[test]
    fn test() {
        todo!()
    }
}