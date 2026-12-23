//! MCP の `req_check` を、要件ファイルのファザー（`uso800_fuzz::reqfuzz`）の入力で、コアの `check_requirements` と比べる。
//! 同じ入力で、`requirements`（テキスト）・`requirements_path`（ファイル）のどちらでも、`issues`・`requirements`・`ok` が一致する。
//!
//! 回し方: `USO800_FUZZ_ITERS=20000 USO800_FUZZ_SEED=4 cargo test -p uso800-mcp --release --test fuzz_req -- --nocapture`。

use uso800_core::requirements::{SpecIndex, check_requirements};
use uso800_fuzz::reqfuzz::{bases, gen_bytes};
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};
use uso800_mcp::Engine;
use uso800_mcp::engine::ReqCheckArgs;

#[test]
fn req_check_agrees_with_the_core_on_fuzzed_inputs() {
    let bs = bases();
    let ixs: Vec<SpecIndex> = bs
        .iter()
        .map(|b| SpecIndex::from_parsed(&uso800_syntax::parse("t.uso", &b.spec)))
        .collect();
    let e = Engine::new();
    let n = iters(1500);
    let mut rng = Rng::new(seed(4));
    let dir = std::env::temp_dir().join(format!("uso800-mcp-fuzzreq-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let t0 = std::time::Instant::now();
    for i in 0..n {
        let (bi, mut bytes) = gen_bytes(&mut rng, &bs);
        bytes.truncate(80_000);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let want = check_requirements(&text, Some(&ixs[bi]));
        let by_text = e.req_check(&ReqCheckArgs {
            requirements: Some(text.clone()),
            source: Some(bs[bi].spec.clone()),
            ..Default::default()
        });
        assert_eq!(
            by_text.ok,
            !want.has_errors(),
            "[{i}] ok が合わない: {text:?}"
        );
        let issues = serde_json::to_value(&by_text.issues).unwrap();
        assert_eq!(
            issues,
            serde_json::to_value(&want.issues).unwrap(),
            "[{i}] issues が合わない: {text:?}"
        );
        assert_eq!(
            serde_json::to_value(&by_text.requirements).unwrap(),
            serde_json::to_value(&want.requirements).unwrap(),
            "[{i}] requirements が合わない: {text:?}"
        );
        // ファイルでも同じ（4 回に 1 回。不正な UTF-8 もそのまま書く）
        if i % 4 == 0 {
            let rp = dir.join("x.requirements.md");
            std::fs::write(&rp, &bytes).unwrap();
            std::fs::write(dir.join("x.uso"), &bs[bi].spec).unwrap();
            let by_path = e.req_check(&ReqCheckArgs {
                requirements_path: Some(rp.to_string_lossy().into_owned()),
                ..Default::default()
            });
            assert_eq!(by_path.ok, by_text.ok, "[{i}]");
            assert_eq!(
                serde_json::to_value(&by_path.issues).unwrap(),
                issues,
                "[{i}] ファイルとテキストで issues が違う"
            );
        }
    }
    eprintln!("fuzz_req(mcp): {n} 個を {:?} で", t0.elapsed());
}
