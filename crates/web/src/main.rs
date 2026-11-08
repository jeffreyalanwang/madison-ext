mod routes;
mod request;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    use clap::{self, ValueHint};
    use madison_ext;

    let arg_matches = clap::Command::new("run")
        .arg(
            clap::Arg::new("cache_dir")
            .long("cache-dir")
            .env("CACHE_DIR")
            .value_hint(ValueHint::DirPath)
            .default_value("/var/cache/madison-ext/")
        )
        .arg(
            clap::Arg::new("bind_addr")
            .long("bind")
            .long("bind-addr")
            .env("BIND_ADDR")
            .default_value("0.0.0.0:80")
        )
        .get_matches();

    madison_ext::GlobalArgs {
        cache_dir: arg_matches.get_one("cache_dir").unwrap().into(),
    }.apply_env();

    let bind_addr: &str = arg_matches.get_one("bind_addr").unwrap();
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    println!("Listening on {}", bind_addr);
    axum::serve(listener, routes::app()).await
}
