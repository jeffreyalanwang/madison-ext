use std::path::PathBuf;
use futures::StreamExt;

fn get_cli_matches() -> clap::ArgMatches {
    use clap::{arg, Command, ArgAction, ValueHint};

    Command::new("run")
        .about("Inspect a Debian package archive and display metadata for packages therein.")
        .arg(
            clap::Arg::new("cache_dir")
            .long("cache-dir")
            .env("CACHE_DIR")
            .value_hint(ValueHint::DirPath)
            .default_value("/var/cache/madison-ext/")
        )
        .arg(
            clap::Arg::new("url")
            .help("use the Debian repository at URL, fuzzily resolving if possible")
            .value_hint(ValueHint::Url)
        )
        .args([
            arg!(-s --suite <SUITE> ... "only show info for SUITE(s)"),
            arg!(-c --component <COMPONENT> ... "only show info for COMPONENT(s)"),
            arg!(-a --architecture <ARCH> ... "only show info for ARCH(es)"),
        ])
        .arg(
            clap::Arg::new("package_names")
            .help("display only packages with names in PACKAGE_NAMES")
            .num_args(0..)
        )
        .arg(
            clap::Arg::new("source_and_binary")
            .short('S')
            .long("source-and-binary")
            .help("show info for binary children of source packages")
            .action(ArgAction::SetTrue)
        )
        .get_matches()
}

fn extract_cache_dir(cli_matches: &clap::ArgMatches) -> PathBuf {
    cli_matches.get_one::<PathBuf>("cache_dir").unwrap().clone()
}

fn extract_args(cli_matches: &clap::ArgMatches) -> madison_ext::Args {
    use madison_ext::{Args, collection_coords::CollectionFilter, package_filter::PackageFilter};
    Args {
        url: cli_matches.get_one::<String>("url")
            .unwrap()
            .to_owned(),
        sca: CollectionFilter {
            suite: cli_matches.get_many::<String>("suite")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
            component: cli_matches.get_many::<String>("component")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
            architecture: cli_matches.get_many::<String>("architecture")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
        },
        packages: PackageFilter {
            package_names: cli_matches.get_many::<String>("package_names")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
            source_and_binary: cli_matches.get_one::<bool>("package_names")
                .unwrap()
                .to_owned(),
        },
    }
}

fn init_logging() {
    use tracing::level_filters::LevelFilter;
    use tracing_subscriber::EnvFilter;
    
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::builder()
            .with_default_directive(LevelFilter::INFO.into())
            .from_env_lossy()
        )
        .with_writer(std::io::stderr)
        .without_time()
        .with_target(false)
        .init()
}

#[tokio::main]
async fn main() {
    use madison_ext::Env;
    use madison_ext::run;
    use std::pin::pin;

    init_logging();

    let arg_matches = get_cli_matches();
    let env = {
        let dir = extract_cache_dir(&arg_matches);
        Env::init(dir).await.unwrap()
    };
    let args = extract_args(&arg_matches);

    let mut results = pin!(run(&env, args).await.unwrap());
    while let Some(result) = results.next().await {
        println!("{result:#?}");
    }
}
