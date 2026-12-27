#![cfg(target_os = "linux")]

use nix::sys::resource::{Resource, getrlimit, setrlimit};

fn used() -> u64 {
    let sizes = std::fs::read_to_string("/proc/self/statm").unwrap();
    let pages: u64 = sizes.split(' ').next().unwrap().parse().unwrap();
    pages * 4096
}

#[test]
fn a_pool_of_its_own_does_not_hide_that_other_threads_have_no_workers() {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
    let pool = pool.unwrap();
    assert!(pool.install(rasp_write::has_workers));
    let (_, most) = getrlimit(Resource::RLIMIT_AS).unwrap();
    setrlimit(Resource::RLIMIT_AS, used() + (1 << 20), most).unwrap();
    let answers = pool.install(|| {
        (
            rasp_write::has_workers(),
            rasp_write::other_threads_have_workers(),
        )
    });
    setrlimit(Resource::RLIMIT_AS, most, most).unwrap();
    assert_eq!(answers, (true, false));
    assert!(!rasp_write::has_workers());
}
