//! Round 58（U2）: 多くの原子の上で入れ子の量化を `eval` する速さ。
//! `a.k` の結合が、束縛のたびにフィールドの全部の組を複製して索引を作り直していた（Round 57 の計測: 原子 115 個・5 bits・
//! debug で `all a, b: Rec | a.k = b.k implies a.v = b.v` が 3.8 秒、`all r | all a | some b | …` はさらに数十倍）。
//! 答えが変わらないことと、時間が大きく縮んだこと（余裕を見た上限）を確かめる。

use std::process::Command;
use std::time::Instant;

const SPEC: &str =
    "sig K {}\nsig Rec { k: one K, v: one K }\nrun Bench { some Rec } for 1 Rec, 5 bits\n";

/// `Rec` が `n` 個、`K` が `kn` 個。`k` は巡回、`v` は `k` から決まる（`k` が同じなら `v` も同じ）。
fn inst_json(n: usize, kn: usize, broken: bool) -> String {
    let ks: Vec<String> = (0..kn).map(|i| format!("\"k{i}\"")).collect();
    let rs: Vec<String> = (0..n).map(|i| format!("\"r{i}\"")).collect();
    let kf: Vec<String> = (0..n)
        .map(|i| format!("[\"r{i}\",\"k{}\"]", i % kn))
        .collect();
    let vf: Vec<String> = (0..n)
        .map(|i| {
            let mut v = (i % kn) * 3 % kn;
            if broken && i == n - 1 {
                v = (v + 1) % kn; // 最後の 1 件だけ、同じ k に別の v
            }
            format!("[\"r{i}\",\"k{v}\"]")
        })
        .collect();
    format!(
        "{{\"sigs\":{{\"K\":[{}],\"Rec\":[{}]}},\"fields\":{{\"k\":[{}],\"v\":[{}]}}}}",
        ks.join(","),
        rs.join(","),
        kf.join(","),
        vf.join(",")
    )
}

fn eval(inst: &str, expr: &str) -> (String, f64) {
    // 呼ぶごとに別のフォルダ（テストは並行に走り、同じ長さのインスタンスを同じ名前に書くと、
    // 書きかけのファイルを別のテストが読んで落ちることがあった。2026-12-04）
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let k = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("uso800-r58-{}-{k}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec = dir.join("b.uso");
    std::fs::write(&spec, SPEC).unwrap();
    let ij = dir.join(format!("i{}.json", inst.len()));
    std::fs::write(&ij, inst).unwrap();
    let t = Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args([
            "eval",
            spec.to_str().unwrap(),
            "--cmd",
            "Bench",
            "--expr",
            expr,
        ])
        .args(["--inst-from", ij.to_str().unwrap(), "--plain"])
        .output()
        .unwrap();
    let secs = t.elapsed().as_secs_f64();
    (
        String::from_utf8(out.stdout).unwrap().trim().to_string(),
        secs,
    )
}

const FD: &str = "all a, b: Rec | a.k = b.k implies a.v = b.v";
const NESTED: &str =
    "all r: Rec | all a: Rec | some b: Rec | b.k = a.k and b.v = r.v or a.v != b.v";

#[test]
fn functional_dependency_over_115_atoms_is_fast_and_right() {
    let (s, secs) = eval(&inst_json(115, 20, false), FD);
    assert!(s.ends_with("true"), "{s}");
    assert!(
        secs < 5.0,
        "Round 57 では 3.8 秒（debug）。いまは 0.1 秒前後: {secs}"
    );
    // 1 件だけ壊すと偽になる（結合の答えが変わっていないこと）
    let (s, _) = eval(&inst_json(115, 20, true), FD);
    assert!(s.ends_with("false"), "{s}");
}

#[test]
fn triple_nested_quantifier_over_115_atoms_finishes() {
    // 約 150 万の束縛。旧版は 8 秒（debug）。120 秒を超えた変種は、同じ形の束縛の数が増えたもの
    let (s, secs) = eval(&inst_json(115, 20, false), NESTED);
    assert!(s.ends_with("true"), "{s}");
    assert!(secs < 30.0, "{secs}");
}

#[test]
fn join_values_unchanged() {
    // 結合の値そのもの（行の向き・多重の行・空の結果）
    let inst = inst_json(10, 4, false);
    let (s, _) = eval(&inst, "Rec.k");
    assert!(s.contains("k0") && s.contains("k3"), "{s}");
    let (s, _) = eval(&inst, "r3.k");
    assert!(s.contains("k3"), "{s}");
    let (s, _) = eval(&inst, "#(k.k0)");
    assert!(s.contains('3'), "r0 r4 r8 の 3 件: {s}");
    let (s, _) = eval(&inst, "#(Rec.k) = 4 and no (Rec.k & Rec)");
    assert!(s.ends_with("true"), "{s}");
}
