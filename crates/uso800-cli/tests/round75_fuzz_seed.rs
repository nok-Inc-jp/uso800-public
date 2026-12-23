//! Round 75: ある事例の検査（（非公開の事例））で、設計の検査 `timer-design-slow.uso`（debug で約 1 分）を `-slow.uso` と名づけたが、
//! cargo-fuzz の種を集める `scripts/fuzz-local.sh` は `hard_*` と `against/timeout.uso` しか外していなかった。
//! 決定的なファザー（`crates/uso800-fuzz/src/corpus.rs`）は `-slow.uso` を外している。種に入ると、libFuzzer が「止まらない」と誤って報告する。
//! 二つの除外が同じであることを、スクリプトの文から確かめる。

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn fuzz_local_seed_skips_slow_specs_like_the_deterministic_fuzzer() {
    let corpus = std::fs::read_to_string(root().join("crates/uso800-fuzz/src/corpus.rs")).unwrap();
    assert!(
        corpus.contains("ends_with(\"-slow.uso\")"),
        "決定的なファザーの除外が変わりました。この test も合わせて直してください"
    );
    let script = std::fs::read_to_string(root().join("scripts/fuzz-local.sh")).unwrap();
    let find = script
        .lines()
        .find(|l| l.contains("find examples crates -name '*.uso'"))
        .expect("種を集める find の行が見つかりません");
    assert!(
        find.contains("! -name '*-slow.uso'"),
        "fuzz-local.sh の種が `-slow.uso` を外していません: {find}"
    );
    // 前の回で入った種も消す
    assert!(
        script.contains("fuzz/corpus/spec/*-slow.uso"),
        "前の回で入った `-slow.uso` の種を消していません"
    );
}
