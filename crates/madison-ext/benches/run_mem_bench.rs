use divan::{AllocProfiler, Bencher};
use futures::StreamExt;
use madison_ext::collection_coords::CollectionFilter;
use madison_ext::package_filter::PackageFilter;
use madison_ext::{Args, Env, run};

#[global_allocator]
static ALLOC: AllocProfiler = AllocProfiler::system();

fn main() {
    divan::main();
}

const TEST_QUERY_URL: &str = "https://deb.debian.org/debian/dists/trixie/main/binary-amd64/";

#[divan::bench]
fn run_mem_bench(bencher: Bencher) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();

    bencher
    .with_inputs(|| {
        let (env, guard) = rt.block_on(Env::auto_id_test());
        let args = Args {
            url: TEST_QUERY_URL.to_owned(),
            sca: CollectionFilter::default(),
            packages: PackageFilter::default(),
        };
        (env, args, guard)
    })
    .bench_values(|(env, args, guard)| {
        let count = rt.block_on(async {
            run(&env, args)
            .await
            .unwrap().map(|x| x.unwrap())
            .count().await
        });
        (count, (env, guard))
    })
}
