use std::path::PathBuf;

#[tokio::main]
async fn main() {
    use clap::{ArgAction, ValueHint, arg};
    use madison_ext::Env;
    use madison_ext::collection_coords::CollectionFilter;
    use madison_ext::package_filter::PackageFilter;
    use madison_ext::run;

    let arg_matches = clap::Command::new("run")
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
        .get_matches();

    let env = Env::init(arg_matches.get_one::<PathBuf>("cache_dir").unwrap()).await.unwrap();

    let args = madison_ext::Args {
        url: arg_matches.get_one::<String>("url")
            .unwrap()
            .to_owned(),
        sca: CollectionFilter {
            suite: arg_matches.get_many::<String>("suite")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
            component: arg_matches.get_many::<String>("component")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
            architecture: arg_matches.get_many::<String>("architecture")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
        },
        packages: PackageFilter {
            package_names: arg_matches.get_many::<String>("package_names")
                .unwrap_or_default()
                .into_iter().map(|x| x.to_owned()).collect(),
            source_and_binary: arg_matches.get_one::<bool>("package_names")
                .unwrap()
                .to_owned(),
        },
    };

    let results = run(&env, args).await;

    println!("{:#?}", results);
}
