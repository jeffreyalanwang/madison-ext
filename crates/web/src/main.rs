use clap::Parser;
use clap::ValueHint;
use std::path::PathBuf;

mod routes;
mod request;

#[derive(Debug, Parser)]
pub struct Cli {

    #[arg(
        long,
        env,
        value_hint = ValueHint::DirPath,
        default_value = "/var/cache/madison-ext/",
    )]
    pub cache_dir: PathBuf,

    #[arg(
        long,
        long = "bind",
        env,
        default_value = "0.0.0.0:8000",
    )]
    pub bind_addr: String,

}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let cli_args = Cli::parse();
    serve(cli_args).await
}

pub async fn serve(Cli { cache_dir, bind_addr }: Cli) -> std::io::Result<()> {
    madison_ext::GlobalArgs { cache_dir }.apply_env();

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    println!("Listening on {}", bind_addr);
    axum::serve(listener, routes::app()).await
}
