//! 要件ファイル（`uso800 req check` の読み取り）のファジング（docs/spec/selfcheck.md の 2.8）。
//!
//! 回し方: `USO800_FUZZ_ITERS=50000 USO800_FUZZ_SEED=5 cargo test -p uso800-fuzz --release --test fuzz_req -- --nocapture`。

use std::time::Instant;

use uso800_fuzz::oracle::save_finding;
use uso800_fuzz::reqfuzz::{Base, bases, check_bytes, gen_bytes, index_of, metamorphic, roundtrip};
use uso800_fuzz::rng::Rng;
use uso800_fuzz::{iters, seed};

fn indexes(bs: &[Base]) -> Vec<Option<uso800_core::requirements::SpecIndex>> {
    bs.iter().map(|b| index_of(&b.spec)).collect()
}

/// 種そのものは、エラーも注意もなく通る（lend・order）。
#[test]
fn seeds_are_clean() {
    let bs = bases();
    for (b, ix) in bs.iter().zip(indexes(&bs)) {
        let ix = ix.unwrap_or_else(|| panic!("{} の仕様が読めない", b.name));
        let p = check_bytes(&b.spec, Some(&ix), b.req.as_bytes());
        assert!(p.is_empty(), "{}: {p:?}", b.name);
    }
}

#[test]
fn mutated_requirements_do_not_break_uso800() {
    let bs = bases();
    let ixs = indexes(&bs);
    let n = iters(4000);
    let mut rng = Rng::new(seed(5));
    let mut found = Vec::new();
    let t0 = Instant::now();
    let mut bytes_total = 0usize;
    for i in 0..n {
        let (bi, bytes) = gen_bytes(&mut rng, &bs);
        bytes_total += bytes.len();
        let p = check_bytes(&bs[bi].spec, ixs[bi].as_ref(), &bytes);
        if !p.is_empty() {
            let path = save_finding("req", "requirements.md", &String::from_utf8_lossy(&bytes));
            eprintln!("見つけた [{i}] 仕様 {}: {p:?}\n  入力: {path}", bs[bi].name);
            found.push(format!("[{i}] 仕様 {}: {p:?}\n  入力: {path}", bs[bi].name));
            if found.len() >= 10 {
                break;
            }
        }
    }
    eprintln!(
        "fuzz_req: {n} 個（計 {} KB）を {:?} で",
        bytes_total / 1024,
        t0.elapsed()
    );
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn semantics_preserving_rewrites_keep_the_result() {
    let bs = bases();
    let ixs = indexes(&bs);
    let n = iters(4000) / 2;
    let mut rng = Rng::new(seed(6));
    let mut found = Vec::new();
    for i in 0..n {
        let bi = rng.below(bs.len());
        let p = metamorphic(&mut rng, &bs[bi], ixs[bi].as_ref());
        if !p.is_empty() {
            found.push(format!("[{i}] 仕様 {}: {p:?}", bs[bi].name));
            if found.len() >= 5 {
                break;
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// 巨大な表・とても長い行・でたらめなバイト列・空。
#[test]
fn extreme_inputs() {
    let bs = bases();
    let ixs = indexes(&bs);
    let ix = ixs[0].as_ref();
    let mut big = String::from(
        "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n|---|---|---|---|---|---|\n",
    );
    for i in 0..5000 {
        big.push_str(&format!(
            "| REQ-B-{i} | 本は借りられる | 操作 | borrow, giveBack | test canBorrow | 本の借り手 |\n"
        ));
    }
    let long_line = format!(
        "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n| REQ-1 | {} | 構造 | init | | |\n",
        "あ".repeat(300_000)
    );
    let many_cols = format!(
        "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n{}\n",
        "|".repeat(100_000)
    );
    let many_commas = format!(
        "## 要件\n\n| ID | 要件 | 種類 | 仕様 | 例 | 観測 |\n| REQ-1 | a | 構造 | {} | | |\n",
        ",".repeat(200_000)
    );
    let deep = "```\n".repeat(50_000);
    for (name, t) in [
        ("big", big.as_bytes()),
        ("long_line", long_line.as_bytes()),
        ("many_cols", many_cols.as_bytes()),
        ("many_commas", many_commas.as_bytes()),
        ("fences", deep.as_bytes()),
        ("empty", b""),
        ("bom_only", "\u{feff}".as_bytes()),
        ("nul", b"\0\0\0"),
        ("cr", b"\r\r\r"),
        ("bad_utf8", b"\xff\xfe## \xe8\xa6\x81\xe4"),
    ] {
        let p = check_bytes(&bs[0].spec, ix, t);
        assert!(p.is_empty(), "{name}: {p:?}");
    }
}

/// 構造から表を書いて（空白・区切り・改行・`\|` をばらつかせて）読み直すと、元の構造に戻る。
#[test]
fn tables_written_from_a_model_read_back() {
    let n = iters(4000);
    let mut rng = Rng::new(seed(7));
    let mut found = Vec::new();
    for i in 0..n {
        let p = roundtrip(&mut rng);
        if !p.is_empty() {
            found.push(format!("[{i}] {p:?}"));
            if found.len() >= 5 {
                break;
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
