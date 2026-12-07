mod common;

#[test]
fn init_is_idempotent_with_real_library() {
    pdf_core::init(&common::lib_dir()).unwrap();
    pdf_core::init(&common::lib_dir()).unwrap();
}

#[test]
fn concurrent_init_all_succeed() {
    let dir = common::lib_dir();
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..8).map(|_| s.spawn(|| pdf_core::init(&dir))).collect();
        for h in hs {
            h.join().unwrap().unwrap();
        }
    });
}
