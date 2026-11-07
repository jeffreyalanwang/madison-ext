mod transform_deb_822;
mod util;
mod http;
mod cache;
mod types;
mod consts;
mod run;

use crate::types::Cli;
use clap::Parser;
pub use run::run;

#[tokio::main]
async fn main() {
    let args = Cli::parse_and_set_env();
    let results = run(args).await;
    println!("{:#?}", results);
}
