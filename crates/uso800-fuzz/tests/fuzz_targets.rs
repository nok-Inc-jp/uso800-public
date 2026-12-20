//! `cargo-fuzz` の標的の本体（`uso800_fuzz::targets`）が、種で panic しないこと。
//! nightly を使う CI の `fuzz` ワークフローの前に、stable で標的がコンパイルできて動くことを確かめる。

use uso800_fuzz::corpus::{json_seeds, uso_seeds};
use uso800_fuzz::targets;

#[test]
fn targets_accept_the_seeds() {
    for (_, text) in uso_seeds().iter().take(80) {
        targets::spec(text.as_bytes());
    }
    let jsons = json_seeds();
    for (name, text) in &jsons {
        if name.ends_with(".map.json") {
            continue;
        }
        if name.contains(".itf.") {
            targets::itf(text.as_bytes());
        } else {
            targets::log(text.as_bytes());
        }
        let both = format!("sig A {{}}\n\0\0\0{text}");
        targets::spec_and_log(both.as_bytes());
    }
    // 要件ファイル（先頭の 1 バイトが仕様の選び方）
    for b in uso800_fuzz::reqfuzz::bases() {
        for sel in 0u8..3 {
            let mut data = vec![sel];
            data.extend_from_slice(b.req.as_bytes());
            targets::req(&data);
        }
    }
}

#[test]
fn formalize_targets_accept_the_seeds() {
    let ex = |f: &str| {
        std::fs::read_to_string(format!("{}/../../examples/{f}", env!("CARGO_MANIFEST_DIR")))
            .unwrap()
    };
    for (sel, f) in [
        (0u8, "formalize/library.sql"),
        (1, "formalize/library.openapi.json"),
    ] {
        let mut d = vec![sel];
        d.extend_from_slice(ex(f).as_bytes());
        targets::import(&d);
    }
    for f in [
        "order.requirements.md",
        "requirements/order.requirements.md",
        "requirements/lend.requirements.md",
    ] {
        for sel in 0u8..2 {
            let mut d = vec![sel];
            d.extend_from_slice(ex(f).as_bytes());
            targets::formalize_draft(&d);
        }
    }
    for f in [
        "always lone B.h",
        "always all b: B | some b.h implies after no b.h",
        "no M",
        "}",
        "",
    ] {
        targets::formalize_compare(f.as_bytes());
    }
}

/// 過去に `import` の標的が見つけた入力（`tests/fuzz_regressions/import_*.bin`）。直したバグが戻らないこと。
#[test]
fn import_regressions() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz_regressions");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("import_") && name.ends_with(".bin") {
            targets::import(&std::fs::read(&p).unwrap());
            n += 1;
        }
    }
    assert!(n >= 1);
}

#[test]
fn targets_accept_garbage() {
    for data in [
        &b""[..],
        b"\xff\xfe\x00",
        b"sig",
        b"{",
        b"\0\0\0",
        b"sig A {}\0\0\0{\"states\":[]}",
    ] {
        targets::spec(data);
        targets::log(data);
        targets::itf(data);
        targets::spec_and_log(data);
        targets::req(data);
    }
    targets::req(b"\x01\xef\xbb\xbf## \xe8\xa6\x81\xe4\xbb\xb6\n\n| a |\n");
}
