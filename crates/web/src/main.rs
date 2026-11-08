use std::io;
use madison_ext;

#[tokio::main]
async fn main() -> io::Result<()> {
    use clap::{self, ValueHint};

    let arg_matches = clap::Command::new("run")
        .arg(
            clap::Arg::new("cache_dir")
                .long("cache-dir")
                .env("CACHE_DIR")
                .value_hint(ValueHint::DirPath)
                .default_value("/var/cache/madison-ext/")
        )
        .get_matches();

    madison_ext::GlobalArgs {
        cache_dir: arg_matches.get_one("cache_dir").unwrap().into(),
    }.apply_env();

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    println!("Server started successfully at 0.0.0.0:3000");
    axum::serve(listener, routes::app()).await
}

mod routes {
    use axum::Router;
    use axum::response::IntoResponse;

    pub fn app() -> Router {
        use axum::routing::get;

        Router::new()
        .route("/query", get(query))
        .route("/suggest", get(suggest))
    }

    async fn query() -> impl IntoResponse {

    }

    async fn suggest() -> impl IntoResponse {

    }
}
