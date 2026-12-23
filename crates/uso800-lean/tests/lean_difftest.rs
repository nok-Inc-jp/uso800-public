//! 差分テスト: uso800 の評価器と Lean の意味の食い違いを見つける。
//!
//! uso800 のテスト題材（`alloy_classics`・`specs`・`alloy_trace`・`example_specs`・`temporal_specs`・`int_specs` と
//! `examples/`、書き出し側で足した整数の題材 `crates/uso800-lean/tests/int_specs`）のうち Lean に書き出せるものを書き出し、
//! `lean` で全部コンパイルする。反例・例は `example : cex.facts ∧ ¬ cex.X := by decide`（整数は桁あふれで偽の側
//! `cex.X_neg`）なので、uso800 と Lean の意味が食い違えばここで落ちる。
//! 時相の仕様（Round 14）も、反例・例をラッソの具体値として書き出して `decide` で確かめる（`Uso800.Lasso`）。
//! 反例も例も出ない仕様は、書き出したコードが Lean の型検査を通るかだけを確かめる。
//!
//! 整数（Round 13）・文字列（Round 14）は書き出せる。`decide` が重すぎて
//! 反例・例の検査を外したものは `TOO_HEAVY` に理由つきで書く（結果なしの書き出しだけを Lean に通す）。
//!
//! `lake` が見つからなければ飛ばす。`USO800_LEAN=1` のときは必須（見つからなければ失敗）。
//! `lake` の場所は `USO800_LAKE`、なければ `~/.elan/bin/lake`、なければ PATH。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use uso800_core::typeck;
use uso800_lean::{Options, export, uses_integers};

/// `decide` が重すぎて、反例・例の検査を外す題材（結果なしの書き出しだけを Lean に通す）。
const TOO_HEAVY: &[(&str, &str)] = &[(
    "specs_arrow_mults",
    "13 原子・4 項の関係の `decide`（facts の確かめ）が重すぎる（200000 heartbeats を超え、`decide +kernel` でも 2 分で終わらない）",
)];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// `lake` を探す。`--version` は `lean_dir`（`lean-toolchain` がある所）で呼ぶ。elan の `lake` は
/// その場所の `lean-toolchain` で版を決めるので、既定のツールチェーンがない環境（CI は
/// `--default-toolchain none` で入れる）では、`lean/` の外で呼ぶと失敗する。
fn find_lake(lean_dir: &Path) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("USO800_LAKE") {
        cands.push(PathBuf::from(p));
    }
    if let Ok(h) = std::env::var("HOME") {
        cands.push(Path::new(&h).join(".elan/bin/lake"));
    }
    cands.push(PathBuf::from("lake"));
    cands.into_iter().find(|c| {
        Command::new(c)
            .arg("--version")
            .current_dir(lean_dir)
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

struct Job {
    name: String,
    path: PathBuf,
    examples: usize,
}

/// 書き出せる題材を集めて Lean のファイルにする。（ジョブ、書き出せなかったものの数）
fn collect(out_dir: &Path) -> (Vec<Job>, Vec<String>) {
    let root = repo_root();
    let core_tests = root.join("crates/uso800-core/tests");
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    // （題材の置き場, 名前の頭）。整数の題材は uso800-core のもの（`int_specs`）に、
    // 書き出し側で足したもの（`crates/uso800-lean/tests/int_specs`。名前の頭は `leanint`）がある
    let mut dirs: Vec<(PathBuf, String)> = [
        "alloy_classics",
        "specs",
        "alloy_trace",
        "example_specs",
        "temporal_specs",
        "int_specs",
        // 文字列（Round 14。コマンドごとに届くリテラルだけが `String` に入る）
        "string_specs",
        // 公平性（Round 17。Lean への書き出しは Round 20）
        "fairness",
        // 列（`seq`。Round 16）
        "seq_specs",
        // 性質の関係・test suite（Round 19。`check`・`run` と同じ `test` として書き出す）
        "relation",
    ]
    .iter()
    .map(|d| (core_tests.join(d), (*d).to_string()))
    .collect();
    dirs.push((
        root.join("crates/uso800-lean/tests/int_specs"),
        "leanint".to_string(),
    ));
    // 文字列の題材（Round 14。書き出し側で足したもの）
    dirs.push((
        root.join("crates/uso800-lean/tests/string_specs"),
        "leanstr".to_string(),
    ));
    // 列（`seq`）を使う書き出し側の回帰題材（Round 23。bugs.md B8）
    dirs.push((
        root.join("crates/uso800-lean/tests/seq_specs"),
        "leanseq".to_string(),
    ));
    // `↔` の括弧の回帰題材（bugs.md B18）
    dirs.push((
        root.join("crates/uso800-lean/tests/iff_specs"),
        "leaniff".to_string(),
    ));
    // 時相の反例・例（Round 14）と帰納法の骨組みの題材
    dirs.push((
        root.join("crates/uso800-lean/tests/temporal_specs"),
        "leantemp".to_string(),
    ));
    for (dir, prefix) in dirs {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "uso"))
            .collect();
        v.sort();
        for p in v {
            let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
            files.push((format!("{prefix}_{stem}"), p));
        }
    }
    for e in ["perm", "order"] {
        files.push((
            format!("examples_{e}"),
            root.join(format!("examples/{e}.uso")),
        ));
    }
    let mut jobs = Vec::new();
    let mut skipped = Vec::new();
    std::fs::create_dir_all(out_dir).unwrap();
    for (name, path) in files {
        let src = std::fs::read_to_string(&path).unwrap();
        let loaded = typeck::load(&name, &src);
        let Some(model) = loaded
            .model
            .filter(|_| !loaded.diagnostics.iter().any(|d| d.is_error()))
        else {
            skipped.push(format!("{name}: 型検査が通らない題材"));
            continue;
        };
        let module = format!("Difftest.{name}");
        let opts = Options {
            module: module.clone(),
            include_results: true,
        };
        match export(&model, &name, &src, &opts) {
            Ok(exp) => {
                if let Some((_, why)) = TOO_HEAVY.iter().find(|(n, _)| *n == name) {
                    // 結果なし（`--no-results`）の書き出しだけを通す
                    let nores = Options {
                        module: module.clone(),
                        include_results: false,
                    };
                    let e2 = export(&model, &name, &src, &nores).unwrap();
                    let f2 = out_dir.join(format!("{name}_nores.lean"));
                    std::fs::write(&f2, &e2.text).unwrap();
                    jobs.push(Job {
                        name: format!("{name} (--no-results)"),
                        path: f2,
                        examples: 0,
                    });
                    skipped.push(format!(
                        "{name}: decide が重い（{why}）。反例・例の検査だけ除外"
                    ));
                    continue;
                }
                let file = out_dir.join(format!("{name}.lean"));
                std::fs::write(&file, &exp.text).unwrap();
                // 結果なし（`--no-results`）の書き出しも、題材と古典の分は通ることを確かめる
                if name.starts_with("examples_")
                    || name.starts_with("alloy_classics_")
                    || uses_integers(&model)
                {
                    let nores = Options {
                        module: module.clone(),
                        include_results: false,
                    };
                    let e2 = export(&model, &name, &src, &nores).unwrap();
                    let f2 = out_dir.join(format!("{name}_nores.lean"));
                    std::fs::write(&f2, &e2.text).unwrap();
                    jobs.push(Job {
                        name: format!("{name} (--no-results)"),
                        path: f2,
                        examples: 0,
                    });
                }
                jobs.push(Job {
                    name,
                    path: file,
                    examples: exp.stats.examples,
                });
            }
            Err(diags) => skipped.push(format!(
                "{name}: 書き出せない（{}）",
                diags.first().map_or("", |d| d.code)
            )),
        }
    }
    (jobs, skipped)
}

#[test]
fn lean_checks_all_exported_specs() {
    let required = std::env::var("USO800_LEAN").is_ok_and(|v| v == "1");
    // debug ビルドでは、題材の解き直し（SAT）だけで何十分もかかる。`cargo test --workspace` を debug で回すときは
    // 飛ばし、`--release` か `USO800_LEAN=1`（CI の lean ジョブ）のときに回す
    if cfg!(debug_assertions) && !required {
        eprintln!(
            "debug ビルドなので、Lean との差分テストを飛ばします（`--release` か USO800_LEAN=1 で回します）"
        );
        return;
    }
    let lean_dir = repo_root().join("lean");
    let Some(lake) = find_lake(&lean_dir) else {
        assert!(
            !required,
            "USO800_LEAN=1 ですが lake が見つかりません（USO800_LAKE か PATH を確かめてください）"
        );
        eprintln!("lake が見つからないので、Lean との差分テストを飛ばします");
        return;
    };
    build_uso800_once(&lake, &lean_dir);

    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-difftest");
    let (jobs, skipped) = collect(&out_dir);
    let examples: usize = jobs.iter().map(|j| j.examples).sum();
    let total = jobs.len();
    let queue = Arc::new(Mutex::new(jobs));
    let failures: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let timings: Arc<Mutex<Vec<(String, f64)>>> = Arc::new(Mutex::new(Vec::new()));
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(4));
    let handles: Vec<_> = (0..workers)
        .map(|_| {
            let (queue, failures, timings) = (queue.clone(), failures.clone(), timings.clone());
            let (lake, lean_dir) = (lake.clone(), lean_dir.clone());
            std::thread::spawn(move || {
                loop {
                    let Some(job) = queue.lock().unwrap().pop() else {
                        break;
                    };
                    let t0 = Instant::now();
                    let o = Command::new(&lake)
                        .args(["env", "lean"])
                        .arg(&job.path)
                        .current_dir(&lean_dir)
                        .output()
                        .expect("lean を実行できません");
                    let text = format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    );
                    timings
                        .lock()
                        .unwrap()
                        .push((job.name.clone(), t0.elapsed().as_secs_f64()));
                    if !o.status.success() || text.contains("error") {
                        let head: String = text.lines().take(12).collect::<Vec<_>>().join("\n");
                        failures.lock().unwrap().push(format!(
                            "{} ({}):\n{head}",
                            job.name,
                            job.path.display()
                        ));
                    }
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let mut timings = timings.lock().unwrap().clone();
    timings.sort_by(|a, b| b.1.total_cmp(&a.1));
    eprintln!(
        "Lean で検査した題材 {total} 件（反例・例の decide: {examples} 件）、書き出せず除外 {} 件",
        skipped.len()
    );
    for s in &skipped {
        eprintln!("  除外 {s}");
    }
    for (n, t) in timings.iter().take(3) {
        eprintln!("  遅い順: {n} {t:.1}s");
    }
    let failures = failures.lock().unwrap();
    assert!(
        failures.is_empty(),
        "Lean が {} 件で失敗しました（uso800 と Lean の意味の食い違いかもしれません）:\n{}",
        failures.len(),
        failures.join("\n---\n")
    );
    assert!(total >= 40, "検査できた題材が少なすぎます: {total}");
    assert!(
        examples >= 30,
        "decide で確かめた反例・例が少なすぎます: {examples}"
    );
}

// ---- 時相: 感度の確認と、帰納法の骨組みの補題を手で証明した版 ----

/// 1 つの題材を書き出して、Lean のファイルにする。
fn export_file(out_dir: &Path, rel: &str, module: &str) -> (String, PathBuf) {
    let root = repo_root();
    let src = std::fs::read_to_string(root.join(rel)).unwrap();
    let loaded = typeck::load(module, &src);
    let model = loaded.model.expect("型検査が通る題材");
    let opts = Options {
        module: module.to_string(),
        include_results: true,
    };
    let exp = export(&model, rel, &src, &opts).expect("書き出せる題材");
    std::fs::create_dir_all(out_dir).unwrap();
    let file = out_dir.join(format!("{}.lean", module.replace('.', "_")));
    std::fs::write(&file, &exp.text).unwrap();
    (exp.text, file)
}

/// Lean でファイルをコンパイルする。（成功したか, 出力）
fn lean_compile(lake: &Path, lean_dir: &Path, file: &Path) -> (bool, String) {
    let o = Command::new(lake)
        .args(["env", "lean"])
        .arg(file)
        .current_dir(lean_dir)
        .output()
        .expect("lean を実行できません");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.success() && !text.contains("error"), text)
}

/// 反例 `cex` のラッソを `(k, l, p)` から `(k, new_l, k - new_l)` に差し替える（戻る位置のずらし）。
fn mutate_loop(text: &str, cex: &str, new_l: usize) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut line = line.to_string();
        // この反例の行（定義・表・インスタンス）だけを変える。`cex_run_3` は `cex_run_30` と取り違えない
        let mine = line.contains(&format!("{cex} "))
            || line.contains(&format!("{cex}_v"))
            || line.ends_with(cex);
        if mine {
            if let Some(at) = line.find("Uso800.Lasso.fold ") {
                let rest = &line[at + "Uso800.Lasso.fold ".len()..];
                let mut it = rest.split_whitespace();
                let k: usize = it.next().unwrap().parse().unwrap();
                let l: usize = it.next().unwrap().parse().unwrap();
                line = line.replace(
                    &format!("Uso800.Lasso.fold {k} {l} t"),
                    &format!("Uso800.Lasso.fold {k} {new_l} t"),
                );
            }
            if line.starts_with(&format!("instance : Uso800.Lasso {cex} ")) {
                // instance : Uso800.Lasso cex L P where
                let toks: Vec<&str> = line.split_whitespace().collect();
                let (l, p): (usize, usize) = (toks[4].parse().unwrap(), toks[5].parse().unwrap());
                line = format!(
                    "instance : Uso800.Lasso {cex} {new_l} {} where",
                    l + p - new_l
                );
            }
            if line.starts_with(&format!("instance : Uso800.PLasso {cex} ")) {
                // 過去の演算子を使う仕様: instance : Uso800.PLasso cex L P where
                let toks: Vec<&str> = line.split_whitespace().collect();
                let (l, p): (usize, usize) = (toks[4].parse().unwrap(), toks[5].parse().unwrap());
                line = format!(
                    "instance : Uso800.PLasso {cex} {new_l} {} where",
                    l + p - new_l
                );
            }
            if line.trim_start().starts_with("win_per := ")
                && line.contains(&format!("win_per {cex} "))
            {
                let at = line.find(".win_per").unwrap();
                let toks: Vec<&str> = line[at..].split_whitespace().collect();
                let (l, p): (usize, usize) = (toks[2].parse().unwrap(), toks[3].parse().unwrap());
                let k = l + p;
                line = line
                    .replace(
                        &format!("win_per {cex} {l} {p}"),
                        &format!("win_per {cex} {new_l} {}", k - new_l),
                    )
                    .replace(
                        &format!("(k := {k}) (l := {l}) (p := {p})"),
                        &format!("(k := {k}) (l := {new_l}) (p := {})", k - new_l),
                    );
            }
            if line.trim_start().starts_with("per := ")
                && line.contains(&format!("shift_per {cex} "))
            {
                let at = line.find("shift_per").unwrap();
                let toks: Vec<&str> = line[at..].split_whitespace().collect();
                let (l, p): (usize, usize) = (toks[2].parse().unwrap(), toks[3].parse().unwrap());
                let k = l + p;
                line = line
                    .replace(
                        &format!("shift_per {cex} {l} {p}"),
                        &format!("shift_per {cex} {new_l} {}", k - new_l),
                    )
                    .replace(
                        &format!("(k := {k}) (l := {l}) (p := {p})"),
                        &format!("(k := {k}) (l := {new_l}) (p := {})", k - new_l),
                    );
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// 反例 `cex` の表（`def cex_v<i>`）の `| a => …` と `| b => …` の中身を入れ替える（状態の入れ替え）。
fn mutate_swap_states(text: &str, cex: &str, a: usize, b: usize) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let key_a = format!("  | {a} => ");
    let key_b = format!("  | {b} => ");
    let mut i = 0;
    while i < lines.len() {
        if lines[i].starts_with(&format!("def {cex}_v")) {
            let mut ia = None;
            let mut ib = None;
            let mut j = i + 1;
            while j < lines.len() && !lines[j].is_empty() {
                if lines[j].starts_with(&key_a) {
                    ia = Some(j);
                }
                if lines[j].starts_with(&key_b) {
                    ib = Some(j);
                }
                j += 1;
            }
            if let (Some(ia), Some(ib)) = (ia, ib) {
                let ba = lines[ia][key_a.len()..].to_string();
                let bb = lines[ib][key_b.len()..].to_string();
                lines[ia] = format!("{key_a}{bb}");
                lines[ib] = format!("{key_b}{ba}");
            }
            i = j;
        } else {
            i += 1;
        }
    }
    lines.join("\n") + "\n"
}

/// 反例 `cex` の表（`def cex_v<i>`）の状態 `i` の中身を、空の関係（`| _ =>` の行と同じ）にする。
fn mutate_blank_state(text: &str, cex: &str, i: usize) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let key = format!("  | {i} => ");
    let mut at = 0;
    while at < lines.len() {
        if lines[at].starts_with(&format!("def {cex}_v")) {
            let mut j = at + 1;
            let mut blank = None;
            let mut target = None;
            while j < lines.len() && !lines[j].is_empty() {
                if lines[j].starts_with("  | _ => ") {
                    blank = Some(lines[j]["  | _ => ".len()..].to_string());
                }
                if lines[j].starts_with(&key) {
                    target = Some(j);
                }
                j += 1;
            }
            if let (Some(b), Some(t)) = (blank, target) {
                lines[t] = format!("{key}{b}");
            }
            at = j;
        } else {
            at += 1;
        }
    }
    lines.join("\n") + "\n"
}

fn lean_env() -> Option<(PathBuf, PathBuf)> {
    let required = std::env::var("USO800_LEAN").is_ok_and(|v| v == "1");
    if cfg!(debug_assertions) && !required {
        eprintln!(
            "debug ビルドなので、Lean との差分テストを飛ばします（`--release` か USO800_LEAN=1 で回します）"
        );
        return None;
    }
    let lean_dir = repo_root().join("lean");
    let Some(lake) = find_lake(&lean_dir) else {
        assert!(!required, "USO800_LEAN=1 ですが lake が見つかりません");
        eprintln!("lake が見つからないので飛ばします");
        return None;
    };
    build_uso800_once(&lake, &lean_dir);
    Some((lake, lean_dir))
}

/// `lake build Uso800` を、このテストの実行の中で 1 回だけ走らせる。
///
/// テストは並行に動くので、テストごとにビルドすると、`.lake/build` に複数のビルドが同時に書き込んで
/// ぶつかることがある（Round 15 の手元の実行で一度起きた）。最初の 1 つがビルドし、ほかのテストは
/// その終わりを待つ。失敗したら、どのテストでも同じ理由で落ちる。
fn build_uso800_once(lake: &Path, lean_dir: &Path) {
    static BUILT: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    let r = BUILT.get_or_init(|| {
        let build = Command::new(lake)
            .args(["build", "Uso800"])
            .current_dir(lean_dir)
            .output()
            .map_err(|e| format!("lake build を実行できません: {e}"))?;
        if build.status.success() {
            Ok(())
        } else {
            Err(format!(
                "lake build Uso800 が失敗しました:\n{}{}",
                String::from_utf8_lossy(&build.stdout),
                String::from_utf8_lossy(&build.stderr)
            ))
        }
    });
    if let Err(e) = r {
        panic!("{e}");
    }
}

/// 感度の確認: 時相の反例・例のラッソの戻る位置をずらす・状態を入れ替えると、Lean の `decide` が落ちる。
/// （元のものは通る。評価器と Lean の意味が同じでも、検査が何も確かめていなければここで気づける。）
#[test]
fn lean_rejects_mutated_lasso_counterexamples() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-mutation");
    // (題材, モジュール, 反例の名前, 戻る位置を変える先, 入れ替える状態の組)
    type MutCase<'a> = (&'a str, &'a str, &'a str, usize, (usize, usize));
    let cases: &[MutCase] = &[
        // 例 `run`: 状態 0 → 1 → 2 で、2 は自分に戻る。0 に戻すと、2 → 0 の遷移は操作で説明できない
        ("examples/order.uso", "Mut.order", "cex_run_3", 0, (0, 2)),
        // 例 `run`: Warm → Hot → Cool で、Cool から Warm（reset）に戻る。1 に戻すと Cool → Hot は操作で説明できない
        (
            "crates/uso800-lean/tests/temporal_specs/until_after.uso",
            "Mut.until",
            "cex_run_5",
            1,
            (0, 1),
        ),
        // 例 `run`（連接 `;`）: Warm → Hot → Cool で、Cool から Warm に戻る。1 に戻すと Cool → Hot は操作で説明できない
        (
            "crates/uso800-lean/tests/temporal_specs/releases_seq.uso",
            "Mut.releases",
            "cex_run_5",
            1,
            (0, 1),
        ),
    ];
    let mut checked = 0;
    for (rel, module, cex, new_l, (sa, sb)) in cases {
        let (text, file) = export_file(&out_dir, rel, module);
        let (ok, out) = lean_compile(&lake, &lean_dir, &file);
        assert!(ok, "{module}: 元の反例が通りません:\n{out}");
        assert!(
            text.contains(&format!("def {cex} ")),
            "{module}: {cex} がない"
        );
        // 戻る位置をずらす
        let m1 = mutate_loop(&text, cex, *new_l);
        assert_ne!(m1, text, "{module}: 戻る位置の変異が効いていない");
        let f1 = out_dir.join(format!("{}_loop.lean", module.replace('.', "_")));
        std::fs::write(&f1, &m1).unwrap();
        let (ok1, out1) = lean_compile(&lake, &lean_dir, &f1);
        assert!(!ok1, "{module}: 戻る位置をずらした例が通ってしまいました");
        assert!(
            out1.contains("decide"),
            "{module}: decide で落ちていません:\n{out1}"
        );
        // 状態を入れ替える
        let m2 = mutate_swap_states(&text, cex, *sa, *sb);
        assert_ne!(m2, text, "{module}: 状態の入れ替えが効いていない");
        let f2 = out_dir.join(format!("{}_swap.lean", module.replace('.', "_")));
        std::fs::write(&f2, &m2).unwrap();
        let (ok2, out2) = lean_compile(&lake, &lean_dir, &f2);
        assert!(!ok2, "{module}: 状態を入れ替えた例が通ってしまいました");
        assert!(
            out2.contains("decide"),
            "{module}: decide で落ちていません:\n{out2}"
        );
        checked += 2;
    }
    // 反例（`check`）: 状態の中身を空にする（`var` の one の多重度などが崩れる）
    let (text, _) = export_file(&out_dir, "examples/order.uso", "Mut.order");
    let m3 = mutate_blank_state(&text, "cex_EveryOrderShips", 0);
    assert_ne!(m3, text, "状態を空にする変異が効いていない");
    let f3 = out_dir.join("Mut_order_blank.lean");
    std::fs::write(&f3, &m3).unwrap();
    let (ok3, out3) = lean_compile(&lake, &lean_dir, &f3);
    assert!(!ok3, "状態を空にした反例が通ってしまいました");
    assert!(out3.contains("decide"), "decide で落ちていません:\n{out3}");
    checked += 1;
    // `releases` の反例（`check`）: 状態の中身を空にする（`one` の多重度が崩れる）
    let (text, _) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/temporal_specs/releases_seq.uso",
        "Mut.releases_blank",
    );
    let m4 = mutate_blank_state(&text, "cex_HotReleasesWarm", 0);
    assert_ne!(m4, text, "状態を空にする変異が効いていない（releases）");
    let f4 = out_dir.join("Mut_releases_blank.lean");
    std::fs::write(&f4, &m4).unwrap();
    let (ok4, out4) = lean_compile(&lake, &lean_dir, &f4);
    assert!(!ok4, "状態を空にした releases の反例が通ってしまいました");
    assert!(out4.contains("decide"), "decide で落ちていません:\n{out4}");
    checked += 1;
    eprintln!("時相の反例・例の変異 {checked} 件が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認（過去の演算子。Round 17）: 過去の演算子を使う仕様の反例・例の、ラッソの戻る位置をずらす・状態を入れ替える・
/// 状態を空にする（過去の値が変わる）と、Lean の `decide` が落ちる。元のものは通る。
#[test]
fn lean_rejects_mutated_past_counterexamples() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-past-mutation");
    let rel = "crates/uso800-lean/tests/temporal_specs/past_quant.uso";
    let (text, file) = export_file(&out_dir, rel, "Mut.pq");
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    assert!(
        text.contains("instance : Uso800.PLasso cex_check_2 2 1"),
        "{text}"
    );
    // (反例・例の名前, 戻る位置の差し替え先の一覧, 入れ替える状態の組, 空にする状態)
    type Case<'a> = (&'a str, &'a [usize], (usize, usize), usize);
    let cases: &[Case] = &[
        ("cex_check_2", &[0, 1], (0, 1), 0),
        ("cex_check_7", &[0, 1], (0, 1), 1),
        ("cex_run_16", &[0, 1], (0, 1), 0),
        ("cex_run_17", &[0, 1], (0, 2), 1),
    ];
    let mut checked = 0;
    let mut reject = |label: &str, m: String, original: &str| {
        assert_ne!(m, original, "{label}: 変異が効いていない");
        let f = out_dir.join(format!("mut_{checked}.lean"));
        std::fs::write(&f, &m).unwrap();
        let (ok, out) = lean_compile(&lake, &lean_dir, &f);
        assert!(!ok, "{label}: 変異した反例・例が通ってしまいました");
        assert!(
            out.contains("decide") || out.contains("failed"),
            "{label}: 落ち方が想定と違います:\n{out}"
        );
        checked += 1;
    };
    for (cex, loops, (sa, sb), blank) in cases {
        assert!(text.contains(&format!("def {cex} ")), "{cex} がない");
        for l in *loops {
            reject(
                &format!("{cex}: 戻る位置を {l} に"),
                mutate_loop(&text, cex, *l),
                &text,
            );
        }
        reject(
            &format!("{cex}: 状態 {sa} と {sb} を入れ替え"),
            mutate_swap_states(&text, cex, *sa, *sb),
            &text,
        );
        reject(
            &format!("{cex}: 状態 {blank} を空に"),
            mutate_blank_state(&text, cex, *blank),
            &text,
        );
    }
    eprintln!(
        "過去の演算子を使う反例・例の変異 {checked} 件が、Lean の decide で落ちることを確かめた"
    );
}

/// 帰納法の骨組み: 利用者が 2 つの補題（`X_init`・`X_step`）を手で証明すると、全体が `sorry` なしで通る。
#[test]
fn inductive_skeleton_closes_with_hand_proved_lemmas() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-skeleton");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/temporal_specs/invariant_follows.uso",
        "Skel.invariant_follows",
    );
    // 書き出したまま: 補題 2 つだけが `sorry`
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "骨組みが Lean を通りません:\n{out}");
    assert_eq!(
        out.matches("declaration uses `sorry`").count(),
        2,
        "sorry は補題 2 つだけのはず:\n{out}"
    );
    // 補題の証明を手で書く（表明は invariant `SeenHasVal` そのものなので、仮定から取り出せる）
    let proved = text
        .replace(
            "(hv : m.stateInv) :\n    m.SeenHasValAlways_inv := by\n  sorry",
            "(hv : m.stateInv) :\n    m.SeenHasValAlways_inv := by\n  exact hv.2",
        )
        .replace(
            ").SeenHasValAlways_inv := by\n  sorry",
            ").SeenHasValAlways_inv := by\n  exact hv'.2",
        );
    assert_ne!(proved, text);
    let f2 = out_dir.join("Skel_invariant_follows_proved.lean");
    std::fs::write(&f2, &proved).unwrap();
    let (ok2, out2) = lean_compile(&lake, &lean_dir, &f2);
    assert!(ok2, "手で証明した版が通りません:\n{out2}");
    assert!(
        !out2.contains("sorry"),
        "手で証明した版に sorry が残っています:\n{out2}"
    );
    // 本体が sorry の公理に頼っていないこと
    let with_axioms =
        format!("{proved}\n#print axioms InvariantFollowsInst.thm.SeenHasValAlways\n");
    let f3 = out_dir.join("Skel_invariant_follows_axioms.lean");
    std::fs::write(&f3, &with_axioms).unwrap();
    let (ok3, out3) = lean_compile(&lake, &lean_dir, &f3);
    assert!(ok3, "{out3}");
    assert!(
        !out3.contains("sorryAx"),
        "sorryAx に依存しています:\n{out3}"
    );
}

/// 縮約の補題（`lean/Uso800/Lasso.lean`）と、そこから作る `Decidable` のインスタンスは、`sorry` に頼っていない。
/// 信頼の根は Lean のカーネルと、この補題だけ（`native_decide` や追加の公理は使わない）。
#[test]
fn lasso_lemmas_depend_on_no_sorry_or_native_code() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-axioms");
    std::fs::create_dir_all(&out_dir).unwrap();
    let names = [
        "Uso800.Lasso.shift",
        "Uso800.Lasso.shift_sub",
        "Uso800.Lasso.forall_iff",
        "Uso800.Lasso.exists_reduce",
        "Uso800.Lasso.exists_iff",
        "Uso800.Lasso.until_iff",
        "Uso800.Lasso.notUntil_iff",
        "Uso800.Lasso.fold_period",
        "Uso800.Always.decidable",
        "Uso800.Eventually.decidable",
        "Uso800.Until.decidable",
        "Uso800.NotUntil.decidable",
        "Uso800.Releases.iff_not_until",
        "Uso800.Releases.decidable",
        // 過去の演算子（Round 17。Past.lean）
        "Uso800.PastN.once_per",
        "Uso800.PastN.hist_per",
        "Uso800.PastN.since_per",
        "Uso800.PastN.triggered_per",
        "Uso800.PerM.fold",
        "Uso800.forall_reduce",
        "Uso800.until_reduce",
        "Uso800.notUntil_reduce",
        "Uso800.PerM.atNow",
        "Uso800.PerM.not",
        "Uso800.PerM.and",
        "Uso800.PerM.or",
        "Uso800.PerM.imp",
        "Uso800.PerM.iff",
        "Uso800.PerM.forallMem",
        "Uso800.PerM.existsMem",
        "Uso800.PerM.always",
        "Uso800.PerM.eventually",
        "Uso800.PerM.until",
        "Uso800.PerM.notUntil",
        "Uso800.PerM.releases",
        "Uso800.PerM.once",
        "Uso800.PerM.historically",
        "Uso800.PerM.before",
        "Uso800.PerM.notBefore",
        "Uso800.PerM.since",
        "Uso800.PerM.triggered",
        "Uso800.Based.back",
        "Uso800.Based.shift",
        "Uso800.Always.pdecidable",
        "Uso800.Eventually.pdecidable",
        "Uso800.Until.pdecidable",
        "Uso800.NotUntil.pdecidable",
        "Uso800.Releases.pdecidable",
        "Uso800.Once.decidable",
        "Uso800.Historically.decidable",
        "Uso800.Before.decidable",
        "Uso800.Since.decidable",
        "Uso800.Triggered.decidable",
    ];
    let mut text = String::from("import Uso800.Past\n");
    for n in names {
        text.push_str(&format!("#print axioms {n}\n"));
    }
    let f = out_dir.join("axioms.lean");
    std::fs::write(&f, &text).unwrap();
    let (ok, out) = lean_compile(&lake, &lean_dir, &f);
    assert!(ok, "{out}");
    for bad in ["sorryAx", "ofReduceBool", "Classical.choice"] {
        assert!(!out.contains(bad), "{bad} に依存しています:\n{out}");
    }
    eprintln!("縮約の補題が依存する公理:\n{out}");
}

// ---- 文字列・整数と原子が混ざる宇宙: 感度の確認（Round 14）----

/// 反例 `cex`（`def cex : … where` から次の空行まで）の行に `f` をかける。
fn mutate_cex_lines(text: &str, cex: &str, f: impl Fn(&[String]) -> Vec<String>) -> String {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = format!("def {cex} ");
    let Some(start) = lines.iter().position(|l| l.starts_with(&head)) else {
        panic!("{cex} の定義がありません");
    };
    let end = lines[start..]
        .iter()
        .position(|l| l.is_empty())
        .map_or(lines.len(), |k| start + k);
    let mut out: Vec<String> = lines[..start].to_vec();
    out.extend(f(&lines[start..end]));
    out.extend_from_slice(&lines[end..]);
    out.join("\n") + "\n"
}

/// `  lit_k := (値 : Fin n)` の行の値（`:` の前）を取り出す。
fn lit_value(line: &str) -> String {
    let at = line.find(":= (").unwrap() + 4;
    line[at..].split(" :").next().unwrap().to_string()
}

fn is_lit_line(l: &str) -> bool {
    l.trim_start().starts_with("lit_")
}

/// `lit_k` の行の値を `values[k]` に差し替える。
fn set_lit_values(ls: &[String], values: &[String]) -> Vec<String> {
    let mut i = 0;
    ls.iter()
        .map(|l| {
            if is_lit_line(l) {
                let (name, tail) = l.split_once(" := (").unwrap();
                let tail = tail.split_once(" :").unwrap().1;
                let v = &values[i];
                i += 1;
                format!("{name} := ({v} :{tail}")
            } else {
                l.clone()
            }
        })
        .collect()
}

/// 感度の確認: 文字列のリテラルの原子を取り違える・2 つのリテラルを同じ原子にする・`String` の集合を
/// 空にすると、Lean の `decide` が落ちる。
#[test]
fn lean_rejects_mutated_string_atoms() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-string-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/string_specs/sens.uso",
        "Mut.sens",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    let mut checked = 0;
    // `run`（`"x"` を名前に持つ A があり、`"y"` を名前に持つ A はない）と、`check`（`"x"` を名前に持つ A がある反例）
    for cex in ["cex_run_0", "cex_check_1"] {
        assert!(text.contains(&format!("def {cex} ")), "{cex} がありません");
        let swap = |ls: &[String]| -> Vec<String> {
            let mut v: Vec<String> = ls
                .iter()
                .filter(|l| is_lit_line(l))
                .map(|l| lit_value(l))
                .collect();
            v.rotate_left(1);
            set_lit_values(ls, &v)
        };
        let merge = |ls: &[String]| -> Vec<String> {
            let first = ls
                .iter()
                .find(|l| is_lit_line(l))
                .map(|l| lit_value(l))
                .unwrap();
            let n = ls.iter().filter(|l| is_lit_line(l)).count();
            set_lit_values(ls, &vec![first; n])
        };
        let drop_strs = |ls: &[String]| -> Vec<String> {
            ls.iter()
                .map(|l| {
                    if l.trim_start().starts_with("strs :=") {
                        "  strs := fun _ => false".to_string()
                    } else {
                        l.clone()
                    }
                })
                .collect()
        };
        type Mutation<'a> = (&'a str, &'a dyn Fn(&[String]) -> Vec<String>);
        let mutations: [Mutation; 3] = [
            ("lits_swapped", &swap),
            ("lits_merged", &merge),
            ("strs_dropped", &drop_strs),
        ];
        for (tag, f) in mutations {
            // `check` の反例は、このコマンドから届くリテラルが `"x"` だけ（`"y"` の原子は何でもよい）なので、
            // 2 つのリテラルを同じ原子にしても Lean の文脈 `strCtx` は崩れない
            if cex == "cex_check_1" && tag == "lits_merged" {
                continue;
            }
            let m = mutate_cex_lines(&text, cex, f);
            assert_ne!(m, text, "{cex} {tag}: 変異が効いていない");
            let fm = out_dir.join(format!("Mut_sens_{cex}_{tag}.lean"));
            std::fs::write(&fm, &m).unwrap();
            let (okm, outm) = lean_compile(&lake, &lean_dir, &fm);
            assert!(!okm, "{cex} {tag}: 変異した例が通ってしまいました");
            assert!(
                outm.contains("decide"),
                "{cex} {tag}: decide で落ちていません:\n{outm}"
            );
            checked += 1;
        }
    }
    eprintln!("文字列の原子の変異 {checked} 件が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認: 整数と原子が混ざる宇宙 `m.allM` から整数の原子を落とすと、整数の原子が鍵になる反例
/// （`all x: univ | x in Acct` の反例は整数の原子）が Lean の `decide` で落ちる。
#[test]
fn lean_rejects_universe_without_int_atoms() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-univ-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/int_specs/univ.uso",
        "Mut.univ",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    let m = text.replace(
        "m.univ.map Sum.inl ++ (allBV N).map Sum.inr",
        "m.univ.map Sum.inl",
    );
    assert_ne!(m, text, "変異が効いていない");
    let fm = out_dir.join("Mut_univ_noints.lean");
    std::fs::write(&fm, &m).unwrap();
    let (okm, outm) = lean_compile(&lake, &lean_dir, &fm);
    assert!(!okm, "整数の原子を落とした宇宙で反例が通ってしまいました");
    assert!(outm.contains("decide"), "decide で落ちていません:\n{outm}");
    eprintln!("整数の原子の入る宇宙の変異が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認: コマンドごとの文字列の文脈（`strCtx_k`）を取り違えると、Lean の `decide` が落ちる
/// （`String` に入るリテラルがコマンドごとに違うことを、Lean の側でも確かめている）。
#[test]
fn lean_rejects_wrong_string_context() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-ctx-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/string_specs/ctx.uso",
        "Mut.ctx",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    let good = "example : cex_TwoStrings.facts ∧ cex_TwoStrings.strCtx_2 ∧";
    assert!(text.contains(good), "{text}");
    // 3 つのリテラルを `String` に入れる文脈に取り違える
    let m = text.replace(
        good,
        "example : cex_TwoStrings.facts ∧ cex_TwoStrings.strCtx_3 ∧",
    );
    let f = out_dir.join("Mut_ctx_wrong.lean");
    std::fs::write(&f, &m).unwrap();
    let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
    assert!(!okm, "取り違えた文脈の例が通ってしまいました");
    assert!(outm.contains("decide"), "decide で落ちていません:\n{outm}");
    // 文脈の定義の中身を壊す（`String` の集合の条件を落とす）と、定理の仮定が弱くなるだけで例は通るが、
    // 反例の `strs` を空にすると落ちる
    let m2 = mutate_cex_lines(&text, "cex_TwoStrings", |ls| {
        ls.iter()
            .map(|l| {
                if l.trim_start().starts_with("strs :=") {
                    "  strs := fun _ => false".to_string()
                } else {
                    l.clone()
                }
            })
            .collect()
    });
    assert_ne!(m2, text);
    let f2 = out_dir.join("Mut_ctx_nostrs.lean");
    std::fs::write(&f2, &m2).unwrap();
    let (ok2, out2) = lean_compile(&lake, &lean_dir, &f2);
    assert!(!ok2, "`String` が空の例が通ってしまいました");
    assert!(out2.contains("decide"), "decide で落ちていません:\n{out2}");
    eprintln!("文字列の文脈の変異 2 件が、Lean の decide で落ちることを確かめた");
}

// ---- Round 15: 整数の帰納法の骨組み・集合を引数に取る操作・混ざる列の閉包 ----

/// 整数の仕様の帰納法の骨組み: 書き出したままでは補題 2 つだけが `sorry`（本体は 2 つの補題から閉じる）。
/// 補題を手で証明すると全体が `sorry` なしで通る（`X_inv` は「`P` の偽の側が成り立たない」なので、
/// invariant の「真の側」と矛盾することを示す）。
#[test]
fn int_inductive_skeleton_closes_with_hand_proved_lemmas() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-int-skeleton");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/int_specs/invariant_follows.uso",
        "Skel.IntInv",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "骨組みが Lean を通りません:\n{out}");
    assert_eq!(
        out.matches("declaration uses `sorry`").count(),
        2,
        "sorry は補題 2 つだけのはず:\n{out}"
    );
    let proof = |h: &str| {
        format!(
            "  unfold IntInvInst.NonNegAlways_inv\n  rintro ⟨a, ha, hacc, hlt⟩\n  exact absurd (hlt.symm.trans ({h}.2 a ha hacc)) (by simp)"
        )
    };
    let proved = text
        .replace(
            "(hv : m.stateInv) :\n    m.NonNegAlways_inv := by\n  sorry",
            &format!(
                "(hv : m.stateInv) :\n    m.NonNegAlways_inv := by\n{}",
                proof("hv")
            ),
        )
        .replace(
            ").NonNegAlways_inv := by\n  sorry",
            &format!(").NonNegAlways_inv := by\n{}", proof("hv'")),
        );
    assert_ne!(proved, text);
    let f2 = out_dir.join("Skel_IntInv_proved.lean");
    let with_axioms = format!("{proved}\n#print axioms IntInvInst.thm.NonNegAlways\n");
    std::fs::write(&f2, &with_axioms).unwrap();
    let (ok2, out2) = lean_compile(&lake, &lean_dir, &f2);
    assert!(ok2, "手で証明した版が通りません:\n{out2}");
    assert!(
        !out2.contains("sorry"),
        "手で証明した版に sorry が残っています:\n{out2}"
    );
    assert!(out2.contains("depends on axioms"), "{out2}");
}

/// 感度の確認（集合を引数に取る操作の時相の反例・例）: 状態の入れ替え・状態を空にする・操作の引数の部分集合の
/// 列挙を空にする（`subsetFns` を空のリストにする）と、Lean の `decide` が落ちる。
#[test]
fn lean_rejects_mutated_set_param_traces() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-setparam-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/temporal_specs/set_param_trace.uso",
        "Mut.setparam",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    let mut checked = 0;
    let mut try_mutation = |tag: &str, m: String| {
        assert_ne!(m, text, "{tag}: 変異が効いていない");
        let f = out_dir.join(format!("Mut_setparam_{tag}.lean"));
        std::fs::write(&f, &m).unwrap();
        let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
        assert!(!okm, "{tag}: 変異した例が通ってしまいました");
        assert!(
            outm.contains("decide"),
            "{tag}: decide で落ちていません:\n{outm}"
        );
        checked += 1;
    };
    // 状態 0（init を満たす）と状態 1 を入れ替える（init が崩れる）
    for cex in ["cex_NeverQ", "cex_run_2"] {
        assert!(text.contains(&format!("def {cex} ")), "{cex} がない");
        try_mutation(&format!("swap_{cex}"), mutate_swap_states(&text, cex, 0, 1));
    }
    // 状態 1 を空にする（`one` の多重度が崩れる）
    try_mutation(
        "blank_cex_NeverQ",
        mutate_blank_state(&text, "cex_NeverQ", 1),
    );
    // 引数の部分集合の列挙を空にする: 集合を引数に取る操作が実行できなくなり、遷移を説明できない
    assert!(text.contains("Uso800.subsetFns ("));
    try_mutation(
        "empty_subsets",
        text.replace("Uso800.subsetFns (", "(fun _ => ([] : List (_ → Bool))) ("),
    );
    eprintln!(
        "集合を引数に取る操作の時相の反例・例の変異 {checked} 件が、Lean の decide で落ちることを確かめた"
    );
}

/// 感度の確認（混ざる列を含む関係の閉包）: 反例・例の関係（`f`・`m`）を空にすると、閉包が元と同じになり、
/// 反例（`^f` が `f` からはみ出す）・例が Lean の `decide` で落ちる。
#[test]
fn lean_rejects_mutated_closure_over_mixed_columns() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-closure-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/int_specs/closure_mixed.uso",
        "Mut.closure",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    // （反例の名前, 空にする関係）。`f`（`A + Int` の混ざる列）と `m`（`Int -> Int`）
    let cases = [
        ("cex_check_0", "f"),
        ("cex_run_1", "f"),
        ("cex_check_5", "m"),
        ("cex_run_6", "m"),
    ];
    let mut checked = 0;
    for (cex, rel) in cases {
        assert!(text.contains(&format!("def {cex} ")), "{cex} がない");
        let blank = if rel == "f" {
            "  f := fun _ _ => false"
        } else {
            "  m := fun _ _ _ => false"
        };
        let m = mutate_cex_lines(&text, cex, |ls| {
            ls.iter()
                .map(|l| {
                    if l.trim_start().starts_with(&format!("{rel} := ")) {
                        blank.to_string()
                    } else {
                        l.clone()
                    }
                })
                .collect()
        });
        assert_ne!(m, text, "{cex}: 変異が効いていない");
        let f = out_dir.join(format!("Mut_closure_{cex}.lean"));
        std::fs::write(&f, &m).unwrap();
        let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
        assert!(!okm, "{cex}: 関係を空にした例が通ってしまいました");
        assert!(
            outm.contains("decide"),
            "{cex}: decide で落ちていません:\n{outm}"
        );
        checked += 1;
    }
    eprintln!("混ざる列の閉包の変異 {checked} 件が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認（整数の原子の有無がコマンドごとに違う仕様）: 文脈 `ctx_k` を取り違える・`ints` を反転すると、
/// Lean の `decide` が落ちる。
#[test]
fn lean_rejects_wrong_int_atom_context() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-ints-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/int_specs/univ_by_command.uso",
        "Mut.ints",
    );
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    // 整数の原子が入る例（`run hasInt`）の `ints` を反転する
    let m1 = mutate_cex_lines(&text, "cex_run_hasInt", |ls| {
        ls.iter()
            .map(|l| l.replace("ints := true", "ints := false"))
            .collect()
    });
    // 整数の原子が入らない例の `ints` を反転する
    let m2 = mutate_cex_lines(&text, "cex_run_2", |ls| {
        ls.iter()
            .map(|l| l.replace("ints := false", "ints := true"))
            .collect()
    });
    // 文脈を取り違える
    let m3 = text.replace(
        "example : cex_run_hasInt.facts ∧ cex_run_hasInt.ctx_2",
        "example : cex_run_hasInt.facts ∧ cex_run_hasInt.ctx_1",
    );
    let mut checked = 0;
    for (tag, m) in [("ints_off", m1), ("ints_on", m2), ("wrong_ctx", m3)] {
        assert_ne!(m, text, "{tag}: 変異が効いていない");
        let f = out_dir.join(format!("Mut_ints_{tag}.lean"));
        std::fs::write(&f, &m).unwrap();
        let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
        assert!(!okm, "{tag}: 変異した例が通ってしまいました");
        assert!(
            outm.contains("decide"),
            "{tag}: decide で落ちていません:\n{outm}"
        );
        checked += 1;
    }
    eprintln!("整数の原子の文脈の変異 {checked} 件が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認（列。Round 16）: 反例の列の長さの上限 `seqN` を変えると、Lean の `decide` が落ちる。
/// 小さくすると（`seqN := 2`）長さ 3 の列が構造の制約を破り、大きくすると（`seqN := 5`）いっぱいの列への `add` が
/// 変わらなくなる（反例の前提が崩れる）。
#[test]
fn lean_rejects_wrong_seq_bound() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-seq-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-core/tests/seq_specs/modify.uso",
        "Mut.seq",
    );
    assert!(text.contains("seqN := 3"), "反例に seqN がありません");
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    let mut checked = 0;
    for (tag, to) in [("small", "seqN := 2"), ("large", "seqN := 5")] {
        let m = text.replace("seqN := 3", to);
        assert_ne!(m, text, "{tag}: 変異が効いていない");
        let f = out_dir.join(format!("Mut_seq_{tag}.lean"));
        std::fs::write(&f, &m).unwrap();
        let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
        assert!(!okm, "{tag}: 変異した反例が通ってしまいました");
        assert!(
            outm.contains("decide"),
            "{tag}: decide で落ちていません:\n{outm}"
        );
        checked += 1;
    }
    eprintln!("列の長さの上限の変異 {checked} 件が、Lean の decide で落ちることを確かめた");
}

// ---- Round 20: 公平性・述語の中の時相演算子・列の引数 ----

/// 反例 `cex` のラッソの形を `(k, l)`（状態の数と戻る位置）から `(new_k, new_l)` に差し替える。状態の表は変えない
/// （`new_k` が小さいと、後ろの状態は使われなくなる）。
fn mutate_shape(text: &str, cex: &str, new_k: usize, new_l: usize) -> String {
    let mut shape: Option<(usize, usize)> = None;
    for line in text.lines() {
        let mine = line.contains(&format!("{cex} ")) || line.contains(&format!("{cex}_v"));
        if mine && let Some(at) = line.find("Uso800.Lasso.fold ") {
            let mut it = line[at + "Uso800.Lasso.fold ".len()..].split_whitespace();
            let k: usize = it.next().unwrap().parse().unwrap();
            let l: usize = it.next().unwrap().parse().unwrap();
            shape = Some((k, l));
            break;
        }
    }
    let (k, l) = shape.expect("ラッソの形が見つからない");
    let p = k - l;
    let (np, nk, nl) = (new_k - new_l, new_k, new_l);
    let mut out = String::new();
    for line in text.lines() {
        let mut line = line.to_string();
        let mine = line.contains(&format!("{cex} "))
            || line.contains(&format!("{cex}_v"))
            || line.ends_with(cex);
        if mine {
            line = line
                .replace(
                    &format!("Uso800.Lasso.fold {k} {l} t"),
                    &format!("Uso800.Lasso.fold {nk} {nl} t"),
                )
                .replace(
                    &format!("(k := {k}) (l := {l}) (p := {p})"),
                    &format!("(k := {nk}) (l := {nl}) (p := {np})"),
                )
                .replace(
                    &format!("Lasso {cex} {l} {p} where"),
                    &format!("Lasso {cex} {nl} {np} where"),
                )
                .replace(
                    &format!("shift_per {cex} {l} {p}"),
                    &format!("shift_per {cex} {nl} {np}"),
                )
                .replace(
                    &format!("win_per {cex} {l} {p}"),
                    &format!("win_per {cex} {nl} {np}"),
                );
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// 公平性の仮定 `m.fairness`（`facts` の最後の連言）を外す。
fn strip_fairness(text: &str) -> String {
    let t = text.replace(" ∧\n  m.fairness\n", "\n");
    assert_ne!(t, text, "facts に fairness がない");
    t
}

/// 感度の確認（公平性。Round 20）: 公平でないラッソ（戻る先の輪が、公平な操作を実行できるのに実行しない）にすると、
/// Lean の `decide` が落ちる。元の例は通る。公平性の仮定 `m.fairness` を外した変異は通る（落ちた理由が公平性であることの確認）。
#[test]
fn lean_rejects_unfair_lassos() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-fair-mutation");
    // (題材, モジュール, 反例の名前, 差し替える形 (k, l))。1 状態が自分に戻る形は、stutter で成り立つが公平ではない
    type Case<'a> = (&'a str, &'a str, &'a str, (usize, usize));
    let cases: &[Case] = &[
        // 引数の組ごとの弱い公平性: どのプロセスも動かないまま
        (
            "crates/uso800-core/tests/fairness/alternate.uso",
            "Fair.alternate",
            "cex_check_5",
            (1, 0),
        ),
        // 弱い公平性（toggle）: 扉が閉まったまま
        (
            "crates/uso800-core/tests/fairness/door_weak.uso",
            "Fair.door_weak",
            "cex_Passes",
            (1, 0),
        ),
        // 操作全体の弱い公平性（`fair any`）: 誰も動かないまま
        (
            "crates/uso800-core/tests/fairness/serve_any.uso",
            "Fair.serve_any",
            "cex_AllServed",
            (1, 0),
        ),
        // 整数の引数の組ごとの公平性（Round 25）: 輪を「残高 1 のまま」の 1 状態にする（`dep`・`reset` が有効なのに実行されない）
        (
            "crates/uso800-lean/tests/temporal_specs/fair_int_arg.uso",
            "Fair.int_arg",
            "cex_Never",
            (2, 1),
        ),
    ];
    let mut checked = 0;
    for (rel, module, cex, (nk, nl)) in cases {
        let (text, file) = export_file(&out_dir, rel, module);
        let (ok, out) = lean_compile(&lake, &lean_dir, &file);
        assert!(ok, "{module}: 元の反例が通りません:\n{out}");
        assert!(text.contains("m.fairness"), "{module}: 公平性の仮定がない");
        let m = mutate_shape(&text, cex, *nk, *nl);
        assert_ne!(m, text, "{module}: 変異が効いていない");
        // 公平性を外すと通る（落ちる理由は公平性だけ）
        let f_off = out_dir.join(format!("{}_nofair.lean", module.replace('.', "_")));
        std::fs::write(&f_off, strip_fairness(&m)).unwrap();
        let (ok_off, out_off) = lean_compile(&lake, &lean_dir, &f_off);
        assert!(
            ok_off,
            "{module}: 公平性を外した変異が通りません（変異が公平性以外も壊しています）:\n{out_off}"
        );
        // 公平性つきでは落ちる
        let f = out_dir.join(format!("{}_unfair.lean", module.replace('.', "_")));
        std::fs::write(&f, &m).unwrap();
        let (ok_m, out_m) = lean_compile(&lake, &lean_dir, &f);
        assert!(!ok_m, "{module}: 公平でないラッソが通ってしまいました");
        assert!(
            out_m.contains("decide"),
            "{module}: decide で落ちていません:\n{out_m}"
        );
        checked += 1;
    }
    eprintln!("公平でないラッソの変異 {checked} 件が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認（述語・invariant・操作の中の過去の演算子。Round 20）: 反例・例の戻る位置・状態・空にする変異が落ちる。
#[test]
fn lean_rejects_mutated_counterexamples_with_temporal_definitions() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-past-defs-mutation");
    let mut checked = 0;
    // (題材, モジュール, 反例・例の名前の候補)。実際に書き出された名前だけを使う
    let specs: &[(&str, &str, &[&str])] = &[
        (
            "crates/uso800-lean/tests/temporal_specs/past_defs.uso",
            "Mut.defs",
            &["cex_Wrong", "cex_run_5", "cex_run_6"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/past_items.uso",
            "Mut.items",
            &["cex_Wrong", "cex_Live", "cex_run_4", "cex_run_5"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/fair_past.uso",
            "Mut.fairpast",
            &["cex_Wrong", "cex_run_3"],
        ),
        // `var` を読む引数を渡す述語の呼び出し（Round 25）
        (
            "crates/uso800-lean/tests/temporal_specs/past_pred_var_args.uso",
            "Mut.varargs",
            &["cex_B", "cex_C", "cex_D", "cex_run_5"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/past_pred_var_int_args.uso",
            "Mut.varintargs",
            &["cex_B", "cex_run_3"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/rel_action_param.uso",
            "Mut.relparam",
            &["cex_Small", "cex_Loopless", "cex_run_2"],
        ),
        // 本体に時相の演算子がある関数（Round 26）: 内包表記・条件式・集合演算・2 項の関係・未来の演算子
        (
            "crates/uso800-lean/tests/temporal_specs/past_fun_comp.uso",
            "Mut.funcomp",
            &[
                "cex_B",
                "cex_M",
                "cex_Q",
                "cex_R",
                "cex_S",
                "cex_T",
                "cex_V",
                "cex_run_21",
                "cex_run_22",
                "cex_run_23",
                "cex_run_24",
                "cex_run_25",
            ],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/past_fun_rel.uso",
            "Mut.funrel",
            &[
                "cex_C",
                "cex_E",
                "cex_H",
                "cex_J",
                "cex_R",
                "cex_S",
                "cex_run_19",
                "cex_run_20",
                "cex_run_21",
            ],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/past_fun_future.uso",
            "Mut.funfuture",
            &[
                "cex_B",
                "cex_H",
                "cex_J",
                "cex_K",
                "cex_run_11",
                "cex_run_12",
            ],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/past_fun_int.uso",
            "Mut.funint",
            &["cex_B", "cex_E", "cex_run_6", "cex_run_7"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/past_fun_var_sig.uso",
            "Mut.funvarsig",
            &["cex_B", "cex_C", "cex_run_7", "cex_run_8"],
        ),
        // 整数の引数の公平性・整数の列の引数（Round 25）
        (
            "crates/uso800-lean/tests/temporal_specs/fair_int_arg.uso",
            "Mut.fairint",
            &["cex_Never", "cex_run_2"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/seq_int_action_param.uso",
            "Mut.seqint",
            &["cex_Short", "cex_NoNeg", "cex_run_2"],
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/seq_mixed_action_param.uso",
            "Mut.seqmixed",
            &["cex_Short", "cex_Empty", "cex_run_2"],
        ),
    ];
    for (rel, module, cexes) in specs {
        let (text, file) = export_file(&out_dir, rel, module);
        let (ok, out) = lean_compile(&lake, &lean_dir, &file);
        assert!(ok, "{module}: 元の反例・例が通りません:\n{out}");
        let mut reject = |label: &str, m: String| {
            if m == text {
                // 変えようとした状態がもともと空など、効かない変異は数えない
                return;
            }
            let f = out_dir.join(format!("mut_{checked}.lean"));
            std::fs::write(&f, &m).unwrap();
            let (ok, out) = lean_compile(&lake, &lean_dir, &f);
            assert!(
                !ok,
                "{module} {label}: 変異した反例・例が通ってしまいました"
            );
            assert!(
                out.contains("decide") || out.contains("failed"),
                "{module} {label}: 落ち方が想定と違います:\n{out}"
            );
            checked += 1;
        };
        let mut used = 0;
        for cex in *cexes {
            if !text.contains(&format!("def {cex} ")) {
                continue;
            }
            used += 1;
            // ラッソの形を `(k, l)` から 1 状態に（戻る位置を最初に）して、状態を空にする
            reject(
                &format!("{cex}: 状態 0 を空に"),
                mutate_blank_state(&text, cex, 0),
            );
            reject(
                &format!("{cex}: 状態 1 を空に"),
                mutate_blank_state(&text, cex, 1),
            );
            reject(
                &format!("{cex}: 状態 0 と 1 を入れ替え"),
                mutate_swap_states(&text, cex, 0, 1),
            );
        }
        assert!(used >= 2, "{module}: 変異できる反例・例が少なすぎます");
        assert!(
            checked >= 3,
            "{module}: 効いた変異が少なすぎます: {checked}"
        );
    }
    eprintln!(
        "述語・invariant・操作の中に時相の演算子がある仕様の反例・例の変異 {checked} 件が、Lean の decide で落ちることを確かめた"
    );
}

/// 感度の確認（列の引数。Round 20）: 列を引数に取る操作の反例・例の長さの上限 `seqN` を小さくすると、`load` で渡せる列が
/// 短くなり、`decide` が落ちる。
#[test]
fn lean_rejects_wrong_seq_bound_for_action_params() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-seq-action-mutation");
    // 原子の列（Round 20）と、整数の列（Round 25）
    for (rel, module) in [
        (
            "crates/uso800-lean/tests/temporal_specs/seq_action_param.uso",
            "Mut.seqact",
        ),
        (
            "crates/uso800-lean/tests/temporal_specs/seq_int_action_param.uso",
            "Mut.seqintact",
        ),
    ] {
        let (text, file) = export_file(&out_dir, rel, module);
        assert!(text.contains("seqN := 2"), "反例に seqN がありません");
        assert!(text.contains("Uso800.seqFns N"), "{text}");
        let (ok, out) = lean_compile(&lake, &lean_dir, &file);
        assert!(ok, "{module}: 元の反例・例が通りません:\n{out}");
        let m = text.replace("seqN := 2", "seqN := 1");
        let f = out_dir.join(format!("{}_small.lean", module.replace('.', "_")));
        std::fs::write(&f, &m).unwrap();
        let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
        assert!(!okm, "{module}: seqN を小さくした反例が通ってしまいました");
        assert!(
            outm.contains("decide"),
            "{module}: decide で落ちていません:\n{outm}"
        );
    }
    eprintln!("列の引数の長さの上限の変異が、Lean の decide で落ちることを確かめた");
}

/// 感度の確認（2 項の関係の引数。Round 25）: 引数の列挙 `Uso800.subsetFns2` を空にすると、操作を実行できなくなり、
/// 反例・例の `decide` が落ちる。引数の列挙が空でなければ通る（元の例）。
#[test]
fn lean_rejects_empty_enumeration_for_relation_action_params() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-rel-action-mutation");
    let (text, file) = export_file(
        &out_dir,
        "crates/uso800-lean/tests/temporal_specs/rel_action_param.uso",
        "Mut.relact",
    );
    assert!(text.contains("Uso800.subsetFns2 m.univ m.univ"), "{text}");
    assert!(text.contains("set_option maxRecDepth"), "{text}");
    let (ok, out) = lean_compile(&lake, &lean_dir, &file);
    assert!(ok, "元の反例・例が通りません:\n{out}");
    let m = text.replace(
        "Uso800.subsetFns2 m.univ m.univ",
        "([] : List (α → α → Bool))",
    );
    let f = out_dir.join("Mut_relact_empty.lean");
    std::fs::write(&f, &m).unwrap();
    let (okm, outm) = lean_compile(&lake, &lean_dir, &f);
    assert!(!okm, "列挙を空にした反例が通ってしまいました");
    assert!(outm.contains("decide"), "decide で落ちていません:\n{outm}");
    eprintln!("2 項の関係の引数の列挙を空にした変異が、Lean の decide で落ちることを確かめた");
}

/// 列の列挙の補題（`lean/Uso800/Rel.lean`）は、`sorry` や追加の公理に頼っていない。
#[test]
fn seq_enumeration_lemmas_depend_on_no_sorry_or_native_code() {
    let Some((lake, lean_dir)) = lean_env() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lean-seq-axioms");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut text = String::from("import Uso800.Rel\n");
    for n in [
        "Uso800.mem_seqLists",
        "Uso800.mem_seqFns",
        "Uso800.seqLists",
        "Uso800.seqFns",
    ] {
        text.push_str(&format!("#print axioms {n}\n"));
    }
    let f = out_dir.join("axioms.lean");
    std::fs::write(&f, &text).unwrap();
    let (ok, out) = lean_compile(&lake, &lean_dir, &f);
    assert!(ok, "{out}");
    for bad in ["sorryAx", "ofReduceBool", "Classical.choice"] {
        assert!(!out.contains(bad), "{bad} に依存しています:\n{out}");
    }
    eprintln!("列の列挙の補題が依存する公理:\n{out}");
}
