//! `uso800 check` / `uso800 run` / `uso800 test`。
//!
//! 結果 JSON（`uso800_core::result`）が正本で、テキスト表示もここから作る。
//! 時間は `std::time::Instant` でここで測る（core は時間を測らない）。

use std::process::ExitCode;
use std::time::Instant;

use uso800_core::model::{CheckTarget, CommandKind, Model};
use uso800_core::result::{
    ActionJson, BoundsJson, CoreItemJson, CoreJson, ExploreJson, InstanceJson, ResultJson,
    SolutionJson, SourceInfo, Status, TestEntryJson, TestOutcome, TestsJson, Timing, TraceJson,
    ValueJson, build_result_nth,
};
use uso800_core::run::explore::ExploreOp;
use uso800_core::run::prepare_command;
use uso800_core::sat::{BatSatBackend, SatBackend};

use crate::certify;
use uso800_syntax::{Diagnostic, LineIndex, Severity};

use crate::face;
use crate::parse_cmd::{display_width, print_json, render_text};
use crate::{EXIT_SPEC_ERROR, EXIT_USAGE};

/// 上限（時間・メモリ）に当たったときの終了コード。
const EXIT_LIMIT: u8 = 3;
/// 内部エラー（自己検査の失敗）の終了コード（sysexits の EX_SOFTWARE）。
const EXIT_INTERNAL: u8 = 70;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Check,
    Run,
    Test,
}

impl Mode {
    fn word(self) -> &'static str {
        match self {
            Mode::Check => "check",
            Mode::Run => "run",
            Mode::Test => "test",
        }
    }
}

/// `--solver` で選べるソルバー。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Solver {
    Batsat,
    Cadical,
}

struct Args {
    solver: Solver,
    /// `--certify`: 「反例なし」（UNSAT）の証明書を作る。
    certify: bool,
    /// `--certify=kernel` か（Lean のカーネルだけで確かめる）。
    certify_kernel: bool,
    /// `--certify-dir`: CNF と LRAT を残すディレクトリ。
    certify_dir: Option<String>,
    file: String,
    cmd: Option<String>,
    /// `--next N`: 互いに異なるインスタンスを合計 N 個まで探す。
    next: Option<usize>,
    /// `--fork K` / `--new init|config|trace`: 前のインスタンスから変えて探す（Round 19）。
    explore: Option<ExploreOp>,
    /// `--anchor N`: 前のインスタンスにするインスタンスの番号（`--next` の並びの何番目か。既定は 1）。
    anchor: usize,
    json: bool,
    plain: bool,
    /// `--brief`: 結果をコマンドごとに 1 行にする（`check`・`run` だけ。`--json` とは一緒に使えない。Round 37）。
    brief: bool,
    /// `--all`: ファイルのすべてのコマンド（`check` も `run` も）を 1 回で回し、集計をつける（#23）。
    all: bool,
    /// `--unbounded`: 使える `check`（`always P` の安全性）を、トレースの長さに上限のない検査にする。
    unbounded: bool,
    /// `--no-vacuity`: 「反例なし」の `check` の前提（`P implies Q` の `P`）が成り立つかの確認をしない（Round 31）。
    no_vacuity: bool,
    /// `--no-fairness`: この実行だけ、公平性の仮定（`fair action`）を外す（`option fairness = off` と同じ効き目。`check`・`run`。Round 45）。
    no_fairness: bool,
    /// `--no-overflow-check`: 桁あふれで反例を見落としていないかの確認（警告 `E0333`）をしない（`check` だけ。Round 45）。
    no_overflow_check: bool,
    /// `--max-k N`: 無界の検査で k を増やす上限。
    max_k: Option<usize>,
    /// `--liveness METHOD`: 活性の無界の検査の方式（既定は `recurrence-diameter`。`k-liveness` を追加で使える。Round 25）。
    liveness: Option<uso800_core::run::UnboundedLiveness>,
    /// `--timeout SEC`: コマンドごとの SAT の時間の上限（秒）。既定は上限なし（Round 24）。
    timeout: Option<f64>,
    /// `--against REF`: テストを、この参照の仕様でも実行して比べる（`uso800 test` だけ。Round 26）。
    against: Option<String>,
    /// `--mutants N`: 参照の仕様の変異を N 個作って、テストが殺すかを測る（`--against` と一緒に）。
    mutants: usize,
    /// `--seed S`: 変異を選ぶ種。
    seed: u64,
    /// `--minimize SPEC`・`--maximize SPEC`: 最小（最大）の反例・例を探す（目的の文字列と、`--maximize` か。Round 26）。
    minimize: Option<(String, bool)>,
    /// `--inst-from FILE.json`: 外の JSON から部分インスタンスを読み、`inst` のないコマンドに付ける（Round 31）。
    inst_from: Vec<String>,
    /// `--loop-state`: トレースに、戻り先へ戻る最後の遷移のあとの状態（`trace.loop_state`）を足す（Round 31）。
    loop_state: bool,
    /// `--permute-labels N`: 見つけたインスタンスの原子の名前を、同じ sig の中で並べ替えた版も N 通りまで出す（Round 35）。
    permute_labels: Option<usize>,
    /// `--violators`: 反例のある `check` で、表明を破る原子の件数と一覧を足す（`check` だけ。Round 112）。
    violators: bool,
    /// 仕様の sig（enum を除く）と欄の数。`--brief` と `--inst-from` の「束縛した数」の分母（Round 112）。
    spec_counts: (usize, usize),
}

/// `--timeout` の値（正の有限な数。小数も可）。
pub fn parse_timeout(v: &str) -> Result<f64, String> {
    match v.parse::<f64>() {
        Ok(s) if s.is_finite() && s > 0.0 => Ok(s),
        _ => Err(format!("--timeout には正の数（秒）が必要です（{v}）")),
    }
}

/// `--timeout` の値を引数の列から読む（`--timeout SEC` と `--timeout=SEC`）。値を読んだ位置まで `i` を進める。
/// `trace`・`simulate`・`testgen`・`enabled` が共通で使う（Round 25）。
pub fn timeout_arg(inline: Option<String>, args: &[String], i: &mut usize) -> Result<f64, String> {
    let v = match inline {
        Some(v) => v,
        None => {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| "--timeout には値が必要です".to_string())?
        }
    };
    parse_timeout(&v)
}

/// 時間の上限（`--timeout`）で決着がつかなかったときの出力と終了コード（`3`）。
/// `--json` なら `status: "timeout"` と `E0902` を JSON で、そうでなければ標準エラーに出す。
pub fn report_timeout(cmd: &str, file: &str, json: bool) -> ExitCode {
    let d = uso800_core::result::timeout_error(file);
    if json {
        let v = serde_json::json!({
            "schema_version": uso800_core::result::SCHEMA_VERSION,
            "tool": { "name": "uso800", "version": env!("CARGO_PKG_VERSION"), "solver": "batsat" },
            "command": { "index": null, "kind": cmd, "name": null },
            "status": "timeout",
            "diagnostics": [d],
        });
        match serde_json::to_string_pretty(&v) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 {cmd}: JSON にできません: {e}"),
        }
    } else {
        eprintln!("uso800 {cmd}: [{}] {}", d.code, d.message);
    }
    ExitCode::from(EXIT_LIMIT)
}

fn usage(mode: Mode) -> String {
    match mode {
        Mode::Test => "使い方: uso800 test <file.uso> [--against REF.uso [--mutants N [--seed S]]] [--json] [--plain] [--brief] [--solver batsat|cadical] [--timeout SEC]"
            .to_string(),
        m => format!(
            "使い方: uso800 {} <file.uso> [--cmd NAME|INDEX | --all] [--next N] [--fork K | --new init|config|trace [--anchor N]] [--json] [--plain] [--brief] [--solver batsat|cadical] [--certify[=native|kernel] [--certify-dir DIR]] [--timeout SEC] [--minimize SPEC | --maximize SPEC] [--inst-from FILE.json]... [--loop-state] [--permute-labels N] [--no-fairness]{}",
            m.word(),
            if m == Mode::Check {
                " [--unbounded] [--max-k N] [--liveness recurrence-diameter|k-liveness|auto] [--no-vacuity] [--no-overflow-check] [--violators]"
            } else {
                ""
            }
        ),
    }
}

fn parse_args(mode: Mode, args: &[String]) -> Result<Args, String> {
    let mut file: Option<String> = None;
    let mut cmd: Option<String> = None;
    let mut next: Option<usize> = None;
    let mut explore: Option<ExploreOp> = None;
    let mut anchor: usize = 1;
    let mut solver = Solver::Batsat;
    let mut certify = false;
    let mut certify_kernel = false;
    let mut certify_dir: Option<String> = None;
    let (mut json, mut plain) = (false, false);
    let mut brief = false;
    let mut unbounded = false;
    let mut no_vacuity = false;
    let mut no_fairness = false;
    let mut no_overflow_check = false;
    let mut all = false;
    let mut max_k: Option<usize> = None;
    let mut liveness: Option<uso800_core::run::UnboundedLiveness> = None;
    let mut timeout: Option<f64> = None;
    let mut against: Option<String> = None;
    let mut mutants: Option<usize> = None;
    let mut seed: Option<u64> = None;
    let mut minimize: Option<(String, bool)> = None;
    let mut inst_from: Vec<String> = Vec::new();
    let mut loop_state = false;
    let mut permute_labels: Option<usize> = None;
    let mut violators = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let (key, inline) = match a.split_once('=') {
            Some((k, v)) if k.starts_with("--") => (k, Some(v.to_string())),
            _ => (a, None),
        };
        match key {
            "--json" => json = true,
            "--plain" => plain = true,
            "--brief" if mode == Mode::Test => {
                return Err(
                    "uso800 test では --brief は使えません（check と run で使えます）".into(),
                );
            }
            "--brief" => brief = true,
            "--violators" if mode != Mode::Check => {
                return Err(
                    "--violators は check だけで使えます（表明を破る原子を数えます）".into(),
                );
            }
            "--violators" => violators = true,
            "--all" if mode == Mode::Test => {
                return Err(
                    "uso800 test では --all は使えません（test は常に全部実行します）".into(),
                );
            }
            "--all" => all = true,
            "--unbounded" if mode == Mode::Check => unbounded = true,
            "--no-vacuity" if mode == Mode::Check => no_vacuity = true,
            "--no-vacuity" => {
                return Err(format!(
                    "uso800 {} では --no-vacuity は使えません",
                    mode.word()
                ));
            }
            "--no-overflow-check" if mode == Mode::Check => no_overflow_check = true,
            "--no-overflow-check" => {
                return Err(format!(
                    "uso800 {} では --no-overflow-check は使えません",
                    mode.word()
                ));
            }
            "--no-fairness" if mode != Mode::Test => no_fairness = true,
            "--no-fairness" => {
                return Err("uso800 test では --no-fairness は使えません".to_string());
            }
            "--unbounded" | "--max-k" | "--liveness" if mode != Mode::Check => {
                return Err(format!("uso800 {} では {key} は使えません", mode.word()));
            }
            "--liveness" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match uso800_core::run::UnboundedLiveness::parse(&v) {
                    Some(m) => liveness = Some(m),
                    None => {
                        return Err(format!(
                            "--liveness には recurrence-diameter・k-liveness・auto のどれかが必要です（{v}）"
                        ));
                    }
                }
            }
            "--max-k" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match v.parse::<usize>() {
                    Ok(n) if (1..=uso800_core::run::MAX_UNBOUNDED_K).contains(&n) => {
                        max_k = Some(n);
                    }
                    _ => {
                        return Err(format!(
                            "--max-k には 1〜{} の整数が必要です（{v}）",
                            uso800_core::run::MAX_UNBOUNDED_K
                        ));
                    }
                }
            }
            "--against" | "--mutants" | "--seed" if mode != Mode::Test => {
                return Err(format!("uso800 {} では {key} は使えません", mode.word()));
            }
            "--against" | "--mutants" | "--seed" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match key {
                    "--against" => against = Some(v),
                    "--mutants" => match v.parse::<usize>() {
                        Ok(n) if (1..=uso800_core::against::MAX_MUTANTS).contains(&n) => {
                            mutants = Some(n);
                        }
                        _ => {
                            return Err(format!(
                                "[{}] --mutants には 1〜{} の整数が必要です（{v}）",
                                uso800_syntax::codes::AGAINST_MUTANT_LIMIT,
                                uso800_core::against::MAX_MUTANTS
                            ));
                        }
                    },
                    _ => match v.parse::<u64>() {
                        Ok(n) => seed = Some(n),
                        Err(_) => {
                            return Err(format!("--seed には 0 以上の整数が必要です（{v}）"));
                        }
                    },
                }
            }
            "--loop-state" if mode == Mode::Test => {
                return Err("uso800 test では --loop-state は使えません".into());
            }
            "--loop-state" => loop_state = true,
            "--permute-labels" if mode == Mode::Test => {
                return Err("uso800 test では --permute-labels は使えません".into());
            }
            "--permute-labels" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match v.parse::<usize>() {
                    Ok(n) if (1..=1000).contains(&n) => permute_labels = Some(n),
                    _ => {
                        return Err(format!(
                            "--permute-labels には 1〜1000 の整数が必要です（{v}）"
                        ));
                    }
                }
            }
            "--inst-from" if mode == Mode::Test => {
                return Err("uso800 test では --inst-from は使えません".into());
            }
            "--inst-from" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には JSON のファイルが必要です"))?
                    }
                };
                inst_from.push(v);
            }
            "--minimize" | "--maximize" if mode == Mode::Test => {
                return Err(format!("uso800 test では {key} は使えません"));
            }
            "--minimize" | "--maximize" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i).cloned().ok_or_else(|| {
                            format!("{key} には値（atoms・sig の名前・整数の式）が必要です")
                        })?
                    }
                };
                if minimize.replace((v, key == "--maximize")).is_some() {
                    return Err("--minimize と --maximize は、1 回だけ指定できます（項目は , でつなげます。例: --minimize 'Order, Item'）".into());
                }
            }
            "--timeout" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                timeout = Some(parse_timeout(&v)?);
            }
            "--certify" if mode != Mode::Test => {
                match inline.as_deref() {
                    None | Some("native") => {}
                    Some("kernel") => certify_kernel = true,
                    Some(v) => {
                        return Err(format!("--certify の値は native か kernel です（{v}）"));
                    }
                }
                certify = true;
            }
            "--cmd" | "--next" | "--certify-dir" if mode == Mode::Test => {
                return Err(format!("uso800 test では {key} は使えません"));
            }
            "--certify" => {
                return Err("uso800 test では --certify は使えません".into());
            }
            "--fork" | "--new" | "--anchor" if mode == Mode::Test => {
                return Err(format!("uso800 test では {key} は使えません"));
            }
            "--fork" | "--new" | "--anchor" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                match key {
                    "--anchor" => match v.parse::<usize>() {
                        Ok(n) if n >= 1 => anchor = n,
                        _ => return Err(format!("--anchor には 1 以上の整数が必要です（{v}）")),
                    },
                    _ => {
                        let op = if key == "--fork" {
                            match v.parse::<usize>() {
                                Ok(k) => ExploreOp::Fork(k),
                                _ => {
                                    return Err(format!(
                                        "--fork には 0 以上の整数（状態の番号）が必要です（{v}）"
                                    ));
                                }
                            }
                        } else {
                            match v.as_str() {
                                "init" => ExploreOp::NewInit,
                                "config" => ExploreOp::NewConfig,
                                "trace" => ExploreOp::NewTrace,
                                _ => {
                                    return Err(format!(
                                        "--new の値は init・config・trace のどれかです（{v}）"
                                    ));
                                }
                            }
                        };
                        if explore.replace(op).is_some() {
                            return Err("--fork と --new は、どれか 1 つだけ指定できます".into());
                        }
                    }
                }
            }
            "--cmd" | "--solver" | "--next" | "--certify-dir" => {
                let v = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("{key} には値が必要です"))?
                    }
                };
                if key == "--cmd" {
                    cmd = Some(v);
                } else if key == "--certify-dir" {
                    certify_dir = Some(v);
                } else if key == "--next" {
                    match v.parse::<usize>() {
                        Ok(n) if n >= 1 => next = Some(n),
                        _ => return Err(format!("--next には 1 以上の整数が必要です（{v}）")),
                    }
                } else {
                    solver = match v.as_str() {
                        "batsat" => Solver::Batsat,
                        "cadical" if cfg!(feature = "cadical") => Solver::Cadical,
                        "cadical" => {
                            return Err(
                                "ソルバー「cadical」はこのビルドに入っていません（cargo build --features cadical でビルドしてください。いまは batsat を使えます）"
                                    .into(),
                            );
                        }
                        _ => {
                            return Err(format!(
                                "ソルバー「{v}」はまだ使えません（使えるのは batsat と cadical です）"
                            ));
                        }
                    };
                }
            }
            s if s.starts_with("--") => return Err(format!("知らないオプション {s}")),
            s => {
                if file.replace(s.to_string()).is_some() {
                    return Err("ファイルは 1 つだけ指定してください".into());
                }
            }
        }
        i += 1;
    }
    let file = file.ok_or_else(|| "ファイルを指定してください".to_string())?;
    if certify && !certify::AVAILABLE {
        return Err(
            "--certify はこのビルドでは使えません（CaDiCaL が入っていません。cargo build --features cadical でビルドしてください）"
                .into(),
        );
    }
    if brief && json {
        return Err(
            "--brief は --json と一緒には使えません（--brief は人が読む 1 行の表示です。JSON は常に全部を出します）"
                .into(),
        );
    }
    if all {
        if cmd.is_some() {
            return Err(
                "--all と --cmd は一緒には使えません（--all は全部のコマンドを回します）".into(),
            );
        }
        if next.is_some() || explore.is_some() {
            return Err("--all は --next・--fork・--new と一緒には使えません（1 つのコマンド向けのオプションです）".into());
        }
    }
    if violators && explore.is_some() {
        return Err("--violators は --fork・--new と一緒には使えません".into());
    }
    if explore.is_none() && anchor != 1 {
        return Err("--anchor は --fork か --new と一緒に使います".into());
    }
    if explore.is_some() && certify {
        return Err("--certify は --fork・--new と一緒には使えません".into());
    }
    if minimize.is_some() && certify {
        return Err("[E0369] --certify は --minimize・--maximize と一緒には使えません（「これより小さいインスタンスはない」の UNSAT は、証明書の対象にしていません）".into());
    }
    if certify_dir.is_some() && !certify {
        return Err("--certify-dir は --certify と一緒に使います".into());
    }
    if against.is_none() && (mutants.is_some() || seed.is_some()) {
        return Err("--mutants と --seed は --against と一緒に使います".into());
    }
    if mutants.is_none() && seed.is_some() {
        return Err("--seed は --mutants と一緒に使います".into());
    }
    Ok(Args {
        solver,
        certify,
        certify_kernel,
        certify_dir,
        file,
        cmd,
        next,
        explore,
        anchor,
        json,
        plain,
        brief,
        all,
        unbounded,
        no_vacuity,
        no_fairness,
        no_overflow_check,
        max_k,
        liveness,
        timeout,
        against,
        mutants: mutants.unwrap_or(0),
        seed: seed.unwrap_or(0),
        minimize,
        inst_from,
        loop_state,
        permute_labels,
        violators,
        spec_counts: (0, 0),
    })
}

pub fn run(mode: Mode, args: &[String]) -> ExitCode {
    let mut a = match parse_args(mode, args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("uso800 {}: {e}\n{}", mode.word(), usage(mode));
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let source = match crate::read_spec(mode.word(), &a.file) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let (source, loaded) = match crate::load_spec(mode.word(), &a.file, source, &a.inst_from) {
        Ok(x) => x,
        Err(code) => return code,
    };
    if mode == Mode::Test
        && let Some(reference) = a.against.clone()
    {
        return match a.solver {
            Solver::Batsat => {
                crate::against_cmd::run::<BatSatBackend>(&against_args(&a, &reference), &source)
            }
            #[cfg(feature = "cadical")]
            Solver::Cadical => crate::against_cmd::run::<uso800_core::sat::CadicalBackend>(
                &against_args(&a, &reference),
                &source,
            ),
            #[cfg(not(feature = "cadical"))]
            Solver::Cadical => unreachable!("cadical はビルドに入っていないので選べない"),
        };
    }
    if loaded.has_errors() || loaded.model.is_none() {
        let mut parsed = loaded.parsed;
        parsed.diagnostics = loaded.diagnostics;
        if a.json {
            print_json(&parsed);
        } else {
            print!("{}", render_text(&parsed, a.plain));
        }
        return ExitCode::from(EXIT_SPEC_ERROR);
    }
    let Some(mut model) = loaded.model else {
        return ExitCode::from(EXIT_SPEC_ERROR);
    };
    // `--brief` と `--inst-from` の「束縛した数」の分母（enum と標準ライブラリの順序の sig は、事実で束縛する対象ではない）
    a.spec_counts = (
        model
            .sigs
            .iter()
            .filter(|s| s.enum_kind.is_none() && !s.order_ord)
            .count(),
        model
            .fields
            .iter()
            .filter(|f| !model.sigs[f.owner.index()].order_ord)
            .count(),
    );
    // この実行だけ、公平性の仮定を外す（`option fairness = off` と同じ。Round 45）
    if a.no_fairness {
        model.options.fairness = false;
    }
    let src = SourceInfo {
        file: &a.file,
        text: &source,
    };
    let warnings: Vec<Diagnostic> = loaded
        .diagnostics
        .iter()
        .filter(|d| !d.is_error())
        .cloned()
        .collect();
    if mode == Mode::Test {
        // 上限はテストごと（run_all_tests が数え直す）
        let _limit = uso800_core::sat::set_time_limit(a.timeout);
        return match a.solver {
            Solver::Batsat => run_tests::<BatSatBackend>(&model, &src, &a),
            #[cfg(feature = "cadical")]
            Solver::Cadical => run_tests::<uso800_core::sat::CadicalBackend>(&model, &src, &a),
            #[cfg(not(feature = "cadical"))]
            Solver::Cadical => unreachable!("cadical はビルドに入っていないので選べない"),
        };
    }
    let picked = match select(&model, mode, a.cmd.as_deref(), a.all) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("uso800 {}: {e}", mode.word());
            return ExitCode::from(EXIT_USAGE);
        }
    };
    if picked.is_empty() && !a.all {
        let msg = match mode {
            Mode::Check => "check コマンドがありません",
            _ => "run コマンドがありません",
        };
        if a.json {
            println!("[]");
        } else {
            println!("{msg}");
        }
        return ExitCode::SUCCESS;
    }
    let cert = a.certify.then(|| certify::Options {
        dir: a.certify_dir.as_ref().map(std::path::PathBuf::from),
        mode: if a.certify_kernel {
            certify::Mode::Kernel
        } else {
            certify::Mode::Native
        },
    });
    // `--minimize`・`--maximize`: 選んだコマンドごとに、目的を付けたモデルを作る（Round 26）
    let mut over: std::collections::HashMap<usize, Model> = std::collections::HashMap::new();
    if let Some((spec, maximize)) = &a.minimize {
        for &i in &picked {
            match uso800_core::run::minimize::override_objective(
                &model,
                &loaded.parsed.file,
                &source,
                i,
                spec,
                *maximize,
            ) {
                Ok(m) => {
                    over.insert(i, m);
                }
                // `--all` では、付けられないコマンド（`deadlock` など）は、そのまま実行する
                Err(ds) if a.all && ds.iter().any(|d| d.code == "E0365") => {
                    eprintln!(
                        "uso800 {}: コマンド {i} には最小化を付けられないので、そのまま実行します（[E0365]）",
                        mode.word()
                    );
                }
                Err(ds) => {
                    for d in &ds {
                        eprintln!("uso800 {}: [{}] {}", mode.word(), d.code, d.message);
                    }
                    return ExitCode::from(EXIT_USAGE);
                }
            }
        }
    }
    let objective_of = |i: usize| {
        over.get(&i)
            .unwrap_or(&model)
            .commands
            .get(i)
            .is_some_and(|c| c.objective.is_some())
    };
    if a.certify && picked.iter().any(|&i| objective_of(i)) {
        eprintln!(
            "uso800 {}: [E0369] --certify は、minimize・maximize のあるコマンドには使えません（「これより小さいインスタンスはない」の UNSAT は、証明書の対象にしていません）",
            mode.word()
        );
        return ExitCode::from(EXIT_USAGE);
    }
    // 結果を出す前に消す（`finish` の手前で捨てる）
    let looking = face::Looking::start(a.plain || a.json);
    if let Some(op) = a.explore {
        let mut all: Vec<ResultJson> = Vec::new();
        for &i in &picked {
            let _limit = uso800_core::sat::set_time_limit(a.timeout);
            let m = command_model(over.get(&i).unwrap_or(&model), i, &a);
            let r = match a.solver {
                Solver::Batsat => explore_one::<BatSatBackend>(&m, i, op, &src, &warnings, &a),
                #[cfg(feature = "cadical")]
                Solver::Cadical => {
                    explore_one::<uso800_core::sat::CadicalBackend>(&m, i, op, &src, &warnings, &a)
                }
                #[cfg(not(feature = "cadical"))]
                Solver::Cadical => unreachable!("cadical はビルドに入っていないので選べない"),
            };
            match r {
                Ok(v) => all.extend(v),
                Err(e) => {
                    drop(looking);
                    eprintln!("uso800 {}: [{}] {}", mode.word(), e.0, e.1);
                    return ExitCode::from(EXIT_USAGE);
                }
            }
        }
        drop(looking);
        return finish(mode, &a, &source, &warnings, all);
    }
    let results: Vec<ResultJson> = picked
        .iter()
        .flat_map(|&i| {
            // コマンドごとに新しい期限（結果の組み立てが終わるまで、この束縛が生きている）
            let _limit = uso800_core::sat::set_time_limit(a.timeout);
            let mut rs = match a.solver {
                Solver::Batsat => {
                    let m = command_model(over.get(&i).unwrap_or(&model), i, &a);
                    run_one::<BatSatBackend>(
                        &m,
                        i,
                        &src,
                        &warnings,
                        &a,
                        cert.as_ref(),
                        &loaded.parsed.file,
                    )
                }
                #[cfg(feature = "cadical")]
                Solver::Cadical => run_one::<uso800_core::sat::CadicalBackend>(
                    &command_model(over.get(&i).unwrap_or(&model), i, &a),
                    i,
                    &src,
                    &warnings,
                    &a,
                    cert.as_ref(),
                    &loaded.parsed.file,
                ),
                #[cfg(not(feature = "cadical"))]
                Solver::Cadical => unreachable!("cadical はビルドに入っていないので選べない"),
            };
            let m = over.get(&i).unwrap_or(&model);
            mark_unbounded_fallback(&mut rs, m, i, &a);
            if a.next.is_none() {
                for r in &mut rs {
                    if !a.no_overflow_check {
                        match a.solver {
                            Solver::Batsat => uso800_core::result::diagnose_check_overflow::<
                                BatSatBackend,
                            >(m, i, r, &src),
                            #[cfg(feature = "cadical")]
                            Solver::Cadical => uso800_core::result::diagnose_check_overflow::<
                                uso800_core::sat::CadicalBackend,
                            >(m, i, r, &src),
                            #[cfg(not(feature = "cadical"))]
                            Solver::Cadical => {
                                unreachable!("cadical はビルドに入っていないので選べない")
                            }
                        }
                    }
                    if a.no_vacuity {
                        continue;
                    }
                    match a.solver {
                        Solver::Batsat => uso800_core::result::diagnose_check_vacuity::<
                            BatSatBackend,
                        >(m, i, r, &src),
                        #[cfg(feature = "cadical")]
                        Solver::Cadical => uso800_core::result::diagnose_check_vacuity::<
                            uso800_core::sat::CadicalBackend,
                        >(m, i, r, &src),
                        #[cfg(not(feature = "cadical"))]
                        Solver::Cadical => {
                            unreachable!("cadical はビルドに入っていないので選べない")
                        }
                    }
                }
            }
            rs
        })
        .collect();
    drop(looking);
    finish(mode, &a, &source, &warnings, results)
}

/// `--violators` が一覧に出す原子（組）の数の上限（`eval` の既定と同じ。超えたら `truncated`）。
const VIOLATORS_MAX_TUPLES: usize = 200;

/// `--unbounded` を頼んだ `check` が、無界にできず有界で調べられたとき、結果に印をつける（Round 31）。
fn mark_unbounded_fallback(rs: &mut [ResultJson], model: &Model, index: usize, a: &Args) {
    if !a.unbounded || !matches!(model.commands[index].kind, CommandKind::Check(_)) {
        return;
    }
    let blockers = uso800_core::run::unbounded_blockers(model, index);
    if blockers.is_empty() {
        return;
    }
    for r in rs {
        r.unbounded_fallback = Some(uso800_core::result::UnboundedFallbackJson {
            requested: true,
            reasons: blockers.iter().map(|b| b.ja.clone()).collect(),
            reasons_en: blockers.iter().map(|b| b.en.clone()).collect(),
        });
    }
}

fn against_args(a: &Args, reference: &str) -> crate::against_cmd::AgainstArgs {
    crate::against_cmd::AgainstArgs {
        file: a.file.clone(),
        reference: reference.to_string(),
        mutants: a.mutants,
        seed: a.seed,
        json: a.json,
        plain: a.plain,
        timeout: a.timeout,
    }
}

/// 結果を表示して、終了コードを返す。
fn finish(
    mode: Mode,
    a: &Args,
    source: &str,
    warnings: &[Diagnostic],
    mut results: Vec<ResultJson>,
) -> ExitCode {
    if a.loop_state {
        for r in &mut results {
            if let Some(t) = r.result.as_mut().and_then(|b| b.trace.as_mut()) {
                t.add_loop_state();
            }
        }
    }
    if let Some(n) = a.permute_labels {
        for r in &mut results {
            r.add_label_permutations(n);
        }
    }
    if !a.json {
        print_warnings(warnings, source);
    }
    if a.json && a.all {
        let s = serde_json::to_string_pretty(&all_json(&results));
        match s {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 {}: JSON にできません: {e}", mode.word()),
        }
    } else if a.json {
        let s = if results.len() == 1 {
            serde_json::to_string_pretty(&results[0])
        } else {
            serde_json::to_string_pretty(&results)
        };
        match s {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 {}: JSON にできません: {e}", mode.word()),
        }
    } else {
        if a.brief {
            for r in &results {
                println!("{}", brief_line(r, a.plain));
                if let Some(v) = &r.violators {
                    println!("{}", violators_text(v));
                }
            }
            if let Some(line) = inst_binding_line(&results, a) {
                println!("{line}");
            }
        } else {
            let blocks: Vec<String> = results
                .iter()
                .map(|r| {
                    let mut t = render_result(r, a.plain, source);
                    if let Some(v) = &r.violators {
                        t.push_str(&violators_text(v));
                        t.push('\n');
                    }
                    t
                })
                .collect();
            let text = blocks.join("\n");
            if a.plain {
                print!("{text}");
            } else {
                face::print(&text);
            }
        }
        if a.all {
            println!("{}", all_summary_text(&results));
        }
    }
    let code = results
        .iter()
        .map(|r| {
            // 証明書が通らないのは、ソルバー同士か検査器との食い違い（内部エラー）
            let cert_failed = r
                .certificate
                .as_ref()
                .is_some_and(|c| c.status == uso800_core::result::CertStatus::Failed);
            exit_code(r.status).max(if cert_failed { EXIT_INTERNAL } else { 0 })
        })
        .max()
        .unwrap_or(0);
    ExitCode::from(code)
}

/// `--all` の集計（#23）。種類（`command.kind`）と状態（`status`）ごとの数。
fn all_summary(results: &[ResultJson]) -> serde_json::Value {
    let count = |kind: &str, status: Status| {
        results
            .iter()
            .filter(|r| r.command.kind == kind && r.status == status)
            .count()
    };
    let total = |kind: &str| results.iter().filter(|r| r.command.kind == kind).count();
    let (checks, runs) = (total("check"), total("run"));
    let (ok, violation, deadlock) = (
        count("check", Status::Ok),
        count("check", Status::Violation),
        count("check", Status::Deadlock),
    );
    let (sat, unsat) = (count("run", Status::Sat), count("run", Status::Unsat));
    let unsupported = results
        .iter()
        .filter(|r| r.status == Status::Unsupported)
        .count();
    let limit = results
        .iter()
        .filter(|r| matches!(r.status, Status::Timeout | Status::ResourceLimit))
        .count();
    let error = results
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                Status::SyntaxError | Status::TypeError | Status::InternalError
            )
        })
        .count();
    serde_json::json!({
        "commands": results.len(),
        "check": { "total": checks, "ok": ok, "violation": violation, "deadlock": deadlock },
        "run": { "total": runs, "sat": sat, "unsat": unsat },
        "unsupported": unsupported,
        "limit": limit,
        "error": error,
    })
}

/// `--all --json` の形。`results` は MCP の `check` ツールの `results` と同じ並びと形
/// （MCP だけが足す `result_id`・`truncated`・`omitted` を除く）。
fn all_json(results: &[ResultJson]) -> serde_json::Value {
    serde_json::json!({
        "schema_version": uso800_core::result::SCHEMA_VERSION,
        "summary": all_summary(results),
        "results": results,
    })
}

/// `--all` のテキストの最後の集計。
fn all_summary_text(results: &[ResultJson]) -> String {
    let s = all_summary(results);
    let n = |a: &str, b: &str| s[a][b].as_u64().unwrap_or(0);
    let m = |a: &str| s[a].as_u64().unwrap_or(0);
    let mut line = format!(
        "集計: コマンド {} 個（check {}: 反例なし {}・反例あり {}・デッドロック {} / run {}: sat {}・unsat {}）",
        s["commands"].as_u64().unwrap_or(0),
        n("check", "total"),
        n("check", "ok"),
        n("check", "violation"),
        n("check", "deadlock"),
        n("run", "total"),
        n("run", "sat"),
        n("run", "unsat"),
    );
    if m("unsupported") + m("limit") + m("error") > 0 {
        line.push_str(&format!(
            "・未対応 {}・上限 {}・エラー {}",
            m("unsupported"),
            m("limit"),
            m("error")
        ));
    }
    format!("\n{line}")
}

/// 実行するコマンドの番号を決める。
fn select(model: &Model, mode: Mode, cmd: Option<&str>, all: bool) -> Result<Vec<usize>, String> {
    let name_of = |i: usize| -> Option<String> {
        match &model.commands[i].kind {
            CommandKind::Check(CheckTarget::Assert(a) | CheckTarget::Inductive(a)) => {
                Some(model.assert(*a).name.clone())
            }
            CommandKind::Check(CheckTarget::Deadlock) => Some("deadlock".to_string()),
            CommandKind::Check(CheckTarget::Block(_)) => None,
            CommandKind::Run { name, pred, .. } => name
                .clone()
                .or_else(|| pred.map(|p| model.pred(p).name.clone())),
        }
    };
    let list = || {
        (0..model.commands.len())
            .map(|i| {
                let kind = match model.commands[i].kind {
                    CommandKind::Check(_) => "check",
                    CommandKind::Run { .. } => "run",
                };
                format!("  {i}: {kind} {}", name_of(i).unwrap_or_default())
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    if all {
        return Ok((0..model.commands.len()).collect());
    }
    if let Some(c) = cmd {
        if let Ok(i) = c.parse::<usize>() {
            return if i < model.commands.len() {
                Ok(vec![i])
            } else {
                Err(format!(
                    "コマンド番号 {i} はありません。あるのは次のとおりです:\n{}",
                    list()
                ))
            };
        }
        let hits: Vec<usize> = (0..model.commands.len())
            .filter(|&i| name_of(i).as_deref() == Some(c))
            .collect();
        return match hits.len() {
            1 => Ok(hits),
            0 => Err(format!(
                "コマンド「{c}」はありません。あるのは次のとおりです:\n{}",
                list()
            )),
            _ => Err(format!(
                "「{c}」という名前のコマンドが複数あります。番号で指定してください:\n{}",
                list()
            )),
        };
    }
    Ok((0..model.commands.len())
        .filter(|&i| {
            matches!(
                (&model.commands[i].kind, mode),
                (CommandKind::Check(_), Mode::Check) | (CommandKind::Run { .. }, Mode::Run)
            )
        })
        .collect())
}

/// 型検査などの警告を標準エラーに出す（JSON のときは結果の `diagnostics` に入る）。
fn print_warnings(warnings: &[Diagnostic], source: &str) {
    let index = LineIndex::new(source);
    for d in warnings {
        let lc = index.resolve(d.span);
        eprintln!("警告 [{}] {}:{}  {}", d.code, lc.line, lc.col, d.message);
    }
}

/// `--unbounded` のとき、使える `check`（`unbounded steps` の条件を満たすもの）だけ、トレースの長さに
/// 上限のない検査にしたモデルを返す（使えないコマンドは、書いたとおりの有界の検査のまま）。
fn command_model<'a>(model: &'a Model, index: usize, a: &Args) -> std::borrow::Cow<'a, Model> {
    let eligible = a.unbounded
        && matches!(model.commands[index].kind, CommandKind::Check(_))
        && uso800_core::run::unbounded_blockers(model, index).is_empty();
    if eligible && !model.commands[index].scope.unbounded_steps {
        let mut m = model.clone();
        m.commands[index].scope.unbounded_steps = true;
        std::borrow::Cow::Owned(m)
    } else {
        std::borrow::Cow::Borrowed(model)
    }
}

/// コマンド 1 つを解く。`a.next` が `Some(n)` なら、互いに異なるインスタンスを合計 `n` 個まで探し、
/// インスタンスごとに 1 つの結果にする（`solution` に何番目かを入れる）。
fn run_one<B: SatBackend + Default>(
    model: &Model,
    index: usize,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    a: &Args,
    cert: Option<&certify::Options>,
    file: &uso800_syntax::ast::File,
) -> Vec<ResultJson> {
    let next = a.next;
    let t0 = Instant::now();
    let Some(mut prepared) = prepare_command(model, index) else {
        return Vec::new();
    };
    prepared.set_certify(cert.is_some());
    if let Some(k) = a.max_k {
        prepared.set_unbounded_max_k(k);
    }
    if let Some(m) = a.liveness {
        prepared.set_unbounded_liveness(m);
    }
    let translate_ms = t0.elapsed().as_millis() as u64;
    let mut backend = B::default();
    let solver = backend.name().to_string();
    let mut results: Vec<ResultJson> = Vec::new();
    let mut clock = Instant::now();
    let mut first = true;
    let mut emit = |o: uso800_core::run::Outcome, solution: Option<SolutionJson>| {
        let solve_ms = clock.elapsed().as_millis() as u64;
        clock = Instant::now();
        // 証明書の対象は最初の求解だけ（`--next` の「これで全部」は blocking clause を足した求解なので対象外）
        let certificate = cert
            .filter(|_| std::mem::take(&mut first))
            .and_then(|opts| certify::certify(&o, &format!("cmd{index}"), opts));
        let mut r = build_result_nth(
            &prepared,
            &o,
            src,
            &solver,
            Timing {
                translate_ms,
                solve_ms,
            },
            warnings,
            solution,
        );
        r.certificate = certificate;
        // `--violators`: 反例のある `check` で、表明を破る原子を数える（評価器で。判定は変えない）
        if a.violators
            && r.status == Status::Violation
            && matches!(model.commands[index].kind, CommandKind::Check(_))
            && let uso800_core::run::OutcomeKind::Sat(solved) = &o.kind
        {
            let inst_atoms = prepared
                .bounds()
                .and_then(|b| b.inst.as_ref())
                .map(|p| p.atoms.clone())
                .unwrap_or_default();
            r.violators = Some(uso800_core::violators::compute(
                file,
                src.text,
                model,
                index,
                solved,
                &inst_atoms,
                VIOLATORS_MAX_TUPLES,
            ));
        }
        results.push(r);
    };
    match next {
        None => {
            let o = prepared.solve(&mut backend);
            emit(o, None);
        }
        Some(n) => {
            let mut count = 0;
            let exhausted = prepared.solve_many(&mut backend, n, |o| {
                let sat = matches!(o.kind, uso800_core::run::OutcomeKind::Sat(_));
                count += usize::from(sat);
                let solution = sat.then_some(SolutionJson {
                    index: count,
                    of_requested: n,
                    exhausted: false,
                    timed_out: false,
                });
                emit(o, solution);
            });
            if exhausted && let Some(sol) = results.last_mut().and_then(|r| r.solution.as_mut()) {
                sol.exhausted = true;
            }
            // 2 個目以降を探している途中で時間切れになったときは、「尽きた」ではなく「途中で止まった」と書く
            if !exhausted
                && uso800_core::sat::time_limit_hit()
                && let Some(last) = results.last_mut()
                && let Some(sol) = last.solution.as_mut()
            {
                sol.timed_out = true;
                last.diagnostics
                    .push(uso800_core::result::timeout_warning(src.file));
            }
        }
    }
    results
}

/// 探索の操作（`--fork`・`--new`）。`--anchor N` 番目のインスタンス（既定は最初のインスタンス）から、条件を満たすインスタンスを `--next M` 個まで探す。
/// 結果は、見つけたインスタンスごとに 1 つ（なければ「別のインスタンスはなかった」結果が 1 つ）。断るときは（診断コード, 理由）。
fn explore_one<B: SatBackend + Default>(
    model: &Model,
    index: usize,
    op: ExploreOp,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    a: &Args,
) -> Result<Vec<ResultJson>, (String, String)> {
    use uso800_core::run::OutcomeKind;
    use uso800_core::run::explore::codes;
    let t0 = Instant::now();
    let Some(prepared) = prepare_command(model, index) else {
        return Ok(Vec::new());
    };
    let translate_ms = t0.elapsed().as_millis() as u64;
    let mut backend = B::default();
    let solver = backend.name().to_string();
    // アンカー: `--next` と同じ並びの `--anchor` 番目のインスタンス
    let mut anchors: Vec<uso800_core::run::Solved> = Vec::new();
    prepared.solve_many(&mut backend, a.anchor, |o| {
        if let OutcomeKind::Sat(s) = o.kind {
            anchors.push(*s);
        }
    });
    let Some(anchor) = anchors.get(a.anchor - 1) else {
        if uso800_core::sat::time_limit_hit() {
            // 元にするインスタンスを探す途中で時間切れ（インスタンスがないのではなく、決着がつかなかった）
            let mut r = build_result_nth(
                &prepared,
                &uso800_core::run::Outcome::timed_out(0, 0),
                src,
                &solver,
                Timing {
                    translate_ms,
                    solve_ms: (t0.elapsed().as_millis() as u64).saturating_sub(translate_ms),
                },
                warnings,
                None,
            );
            r.explore = Some(ExploreJson {
                op: op.name(),
                k: match op {
                    ExploreOp::Fork(k) => Some(k),
                    _ => None,
                },
                anchor: a.anchor,
                found: 0,
                of_requested: a.next.unwrap_or(1),
                exhausted: false,
                timed_out: true,
            });
            return Ok(vec![r]);
        }
        return Err((
            codes::NO_ANCHOR.into(),
            format!(
                "探索の元にするインスタンス（{} 番目）がありません（このコマンドのインスタンスは {} 個）。反例・例のあるコマンドを選んでください",
                a.anchor,
                anchors.len()
            ),
        ));
    };
    let want = a.next.unwrap_or(1);
    let mut outs: Vec<uso800_core::run::Outcome> = Vec::new();
    let t1 = Instant::now();
    let exhausted = prepared
        .explore::<B>(anchor, op, want, |o| outs.push(o))
        .map_err(|e| (e.code.to_string(), e.ja))?;
    let solve_ms = t1.elapsed().as_millis() as u64;
    let found = outs
        .iter()
        .filter(|o| matches!(o.kind, OutcomeKind::Sat(_)))
        .count();
    // 探索が尽きずに止まったとき、時間切れによるものか（`--timeout`）を区別する（尽きたのではない）
    let timed_out = !exhausted && uso800_core::sat::time_limit_hit();
    if outs.is_empty() {
        outs.push(if timed_out {
            uso800_core::run::Outcome::timed_out(0, 0)
        } else {
            uso800_core::run::Outcome::exhausted_unsat(0, 0)
        });
    }
    let last_i = outs.len() - 1;
    let k = match op {
        ExploreOp::Fork(k) => Some(k),
        _ => None,
    };
    let mut results = Vec::new();
    let mut count = 0;
    for (oi, o) in outs.iter().enumerate() {
        let sat = matches!(o.kind, OutcomeKind::Sat(_));
        count += usize::from(sat);
        let mut r = build_result_nth(
            &prepared,
            o,
            src,
            &solver,
            Timing {
                translate_ms,
                solve_ms,
            },
            warnings,
            None,
        );
        r.explore = Some(ExploreJson {
            op: op.name(),
            k,
            anchor: a.anchor,
            found: count,
            of_requested: want,
            exhausted: exhausted && count == found,
            timed_out: timed_out && oi == last_i,
        });
        if timed_out && oi == last_i && sat {
            r.diagnostics
                .push(uso800_core::result::timeout_warning(src.file));
        }
        results.push(r);
    }
    Ok(results)
}

fn exit_code(s: Status) -> u8 {
    match s {
        Status::Ok | Status::Sat => 0,
        Status::Violation | Status::Unsat | Status::Deadlock => 1,
        Status::SyntaxError | Status::TypeError | Status::Unsupported => 2,
        Status::Timeout | Status::ResourceLimit => EXIT_LIMIT,
        Status::InternalError => EXIT_INTERNAL,
    }
}

// ---- テキスト表示 ----

/// スコープの表示（`Perm 4・Role 4`、`--plain` は `Perm 4, Role 4`）。
pub(crate) fn bounds_text(b: &BoundsJson, plain: bool) -> String {
    let mut items: Vec<String> = b.scopes.0.iter().map(|(k, v)| format!("{k} {v}")).collect();
    if let Some(n) = b.steps {
        items.push(format!("{n} steps"));
    }
    if b.steps_unbounded {
        items.push("unbounded steps".to_string());
    }
    if let Some(n) = b.seq {
        items.push(format!("{n} seq"));
    }
    if let Some(i) = &b.inst {
        items.push(format!("inst {}", i.name));
    }
    if items.is_empty() {
        return "なし".to_string();
    }
    items.join(if plain { ", " } else { "・" })
}

/// 最小・最大にした目的の値の 1 行（なければ空。Round 26）。最小・最大は、いつもスコープの中での話。
fn minimized_line(r: &ResultJson, plain: bool) -> String {
    let Some(m) = &r.minimized else {
        return String::new();
    };
    let sep = if plain { ", " } else { "・" };
    let terms: Vec<String> = if m.value.is_empty() {
        m.objective.iter().map(|o| o.term.clone()).collect()
    } else {
        m.objective
            .iter()
            .zip(&m.value)
            .map(|(o, v)| {
                let g = if o.goal == "maximize" {
                    "最大"
                } else {
                    "最小"
                };
                format!("{g} {} = {v}", o.term)
            })
            .collect()
    };
    let note = if m.value.is_empty() && !m.timed_out {
        "目的が定まらないので、最小化していません"
    } else if m.proven {
        "このスコープの中で最適と確かめました"
    } else if m.timed_out {
        "時間の上限で、最適とは確かめられていません（ここまでで最良のインスタンスです）"
    } else {
        "最適とは確かめられていません"
    };
    format!(
        "  最適化: {}（{note}。ソルバー {} 回）\n",
        terms.join(sep),
        m.iterations
    )
}

/// 部分インスタンス（`inst`）の原子が、インスタンスのどの原子にあたるかの 1 行（なければ空。Round 26）。
fn inst_line(r: &ResultJson, plain: bool) -> String {
    let Some(i) = &r.bounds.inst else {
        return String::new();
    };
    let Some(body) = &r.result else {
        return String::new();
    };
    let atoms = match (&body.instance, &body.trace) {
        (Some(x), _) => &x.atoms,
        (None, Some(t)) => &t.static_part.atoms,
        _ => return String::new(),
    };
    let pairs: Vec<String> = atoms
        .iter()
        .filter_map(|a| a.inst_name.as_ref().map(|n| format!("{n}={}", a.label)))
        .collect();
    if pairs.is_empty() {
        return String::new();
    }
    if plain {
        format!("  inst {}: {}\n", i.name, pairs.join(", "))
    } else {
        format!("  inst「{}」の原子: {}\n", i.name, pairs.join("・"))
    }
}

/// 公平性を仮定したコマンドの 1 行（なければ空）。`pay（弱い・引数ごと）`。
fn fairness_line(b: &BoundsJson, plain: bool) -> String {
    if b.fairness.is_empty() {
        return String::new();
    }
    let items: Vec<String> = b
        .fairness
        .iter()
        .map(|f| {
            let kind = if f.kind == "strong" {
                "強い"
            } else {
                "弱い"
            };
            let per = if f.per == "argument" {
                "引数の組ごと"
            } else {
                "操作全体"
            };
            format!("{}（{kind}・{per}）", f.action)
        })
        .collect();
    if plain {
        format!("  公平性を仮定: {}\n", items.join("、"))
    } else {
        format!(
            "  公平性を仮定しています（公平なトレースだけを調べました）: {}\n",
            items.join("、")
        )
    }
}

fn pad(s: &str, width: usize) -> String {
    let w: usize = s.chars().map(display_width).sum();
    format!("{s}{}", " ".repeat(width.saturating_sub(w)))
}

fn atom_label<'a>(labels: &'a std::collections::BTreeMap<String, String>, id: &'a str) -> &'a str {
    labels.get(id).map_or(id, String::as_str)
}

fn value_text(v: &ValueJson, labels: &std::collections::BTreeMap<String, String>) -> String {
    match v {
        ValueJson::Atoms(xs) => {
            if xs.is_empty() {
                "（空）".to_string()
            } else {
                xs.iter()
                    .map(|x| atom_label(labels, x))
                    .collect::<Vec<_>>()
                    .join(" + ")
            }
        }
        ValueJson::Tuples(ts) => {
            if ts.is_empty() {
                "（空）".to_string()
            } else {
                ts.iter()
                    .map(|t| {
                        t.iter()
                            .map(|x| atom_label(labels, x))
                            .collect::<Vec<_>>()
                            .join(" -> ")
                    })
                    .collect::<Vec<_>>()
                    .join(" + ")
            }
        }
    }
}

pub(crate) fn instance_text(inst: &InstanceJson, out: &mut String) {
    let labels = uso800_core::result::label_map(inst);
    // sig ごとの原子
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for a in &inst.atoms {
        let shown = labels
            .get(&a.id)
            .cloned()
            .unwrap_or_else(|| a.label.clone());
        match groups.iter_mut().find(|(s, _)| *s == a.sig) {
            Some((_, v)) => v.push(shown),
            None => groups.push((a.sig.clone(), vec![shown])),
        }
    }
    let w = groups
        .iter()
        .map(|(s, _)| s.chars().map(display_width).sum::<usize>())
        .max()
        .unwrap_or(0);
    out.push_str("  原子:\n");
    for (s, v) in &groups {
        out.push_str(&format!("    {}  {}\n", pad(s, w), v.join(" ")));
    }
    if groups.is_empty() {
        out.push_str("    （なし）\n");
    }
    // 部分集合 sig（`sig B in A`）の所属
    let mut subsets: Vec<(String, Vec<String>)> = Vec::new();
    for a in &inst.atoms {
        let shown = labels
            .get(&a.id)
            .cloned()
            .unwrap_or_else(|| a.label.clone());
        for s in &a.in_sigs {
            match subsets.iter_mut().find(|(n, _)| n == s) {
                Some((_, v)) => v.push(shown.clone()),
                None => subsets.push((s.clone(), vec![shown.clone()])),
            }
        }
    }
    if !subsets.is_empty() {
        let w = subsets
            .iter()
            .map(|(s, _)| s.chars().map(display_width).sum::<usize>())
            .max()
            .unwrap_or(0);
        out.push_str("  部分集合（in）:\n");
        for (s, v) in &subsets {
            out.push_str(&format!("    {}  {}\n", pad(s, w), v.join(" ")));
        }
    }
    out.push_str("  関係:\n");
    let dup = |name: &str| inst.relations.iter().filter(|r| r.name == name).count() > 1;
    let names: Vec<String> = inst
        .relations
        .iter()
        .map(|r| {
            if dup(&r.name) {
                format!("{}.{}", r.owner, r.name)
            } else {
                r.name.clone()
            }
        })
        .collect();
    let w = names
        .iter()
        .map(|s| s.chars().map(display_width).sum::<usize>())
        .max()
        .unwrap_or(0);
    for (r, n) in inst.relations.iter().zip(&names) {
        let body = if r.seq {
            // 列（`f: seq T`）は、持ち主ごとに `B0: [a, b, c]`。要素のない持ち主も `[]` と出す
            let mut rows = uso800_core::result::seq_rows(&r.tuples);
            for a in inst.atoms.iter().filter(|a| a.sig == r.owner) {
                if !rows.iter().any(|(o, _)| *o == a.id) {
                    rows.push((a.id.clone(), Vec::new()));
                }
            }
            if rows.is_empty() {
                "（なし）".to_string()
            } else {
                rows.iter()
                    .map(|(o, es)| {
                        format!(
                            "{}: [{}]",
                            atom_label(&labels, o),
                            es.iter()
                                .map(|e| atom_label(&labels, e))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        } else if r.tuples.is_empty() {
            "（空）".to_string()
        } else {
            r.tuples
                .iter()
                .map(|t| {
                    t.iter()
                        .map(|x| atom_label(&labels, x))
                        .collect::<Vec<_>>()
                        .join(" -> ")
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        out.push_str(&format!("    {}  {body}\n", pad(n, w)));
    }
    if inst.relations.is_empty() {
        out.push_str("    （なし）\n");
    }
}

// ---- トレースの表示 ----

type Labels = std::collections::BTreeMap<String, String>;

fn trace_labels(t: &TraceJson) -> Labels {
    uso800_core::result::display_labels(&t.static_part.atoms)
        .into_iter()
        .zip(&t.static_part.atoms)
        .map(|(shown, a)| (a.id.clone(), shown))
        .collect()
}

fn tuple_text(t: &[String], labels: &Labels, sep: &str) -> String {
    t.iter()
        .map(|x| atom_label(labels, x))
        .collect::<Vec<_>>()
        .join(sep)
}

/// 関係 1 つの値の表示（2 項は `a=b`、1 項は原子の並び、3 項以上は `a->b->c`）。
fn relation_text(
    name: &str,
    arity: usize,
    seq: bool,
    tuples: &[Vec<String>],
    labels: &Labels,
) -> String {
    if tuples.is_empty() {
        return format!("{name}: （空）");
    }
    if seq {
        // 列（`f: seq T`）は `持ち主: [a, b, c]`
        let rows: Vec<String> = uso800_core::result::seq_rows(tuples)
            .iter()
            .map(|(o, es)| {
                let l = |x: &String| labels.get(x).map_or(x.as_str(), String::as_str).to_string();
                format!(
                    "{}: [{}]",
                    l(o),
                    es.iter().map(l).collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        return format!("{name}: {}", rows.join("  "));
    }
    let items: Vec<String> = tuples
        .iter()
        .map(|t| match arity {
            1 => tuple_text(t, labels, ""),
            2 => tuple_text(t, labels, "="),
            _ => tuple_text(t, labels, "->"),
        })
        .collect();
    let sep = if arity == 1 { " " } else { "  " };
    format!("{name}: {}", items.join(sep))
}

/// 列（`seq`）の差分の表示。変わった持ち主ごとに `Q0 [I0] → [I0, I1]`（前と後の列）。
fn seq_change_text(
    c: &uso800_core::result::ChangeJson,
    before: &[Vec<String>],
    after: &[Vec<String>],
    labels: &Labels,
) -> String {
    let rows = |ts: &[Vec<String>], o: &str| -> String {
        let es = uso800_core::result::seq_rows(ts)
            .into_iter()
            .find(|(k, _)| k == o)
            .map(|(_, v)| v)
            .unwrap_or_default();
        format!(
            "[{}]",
            es.iter()
                .map(|e| atom_label(labels, e))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let mut owners: Vec<&String> = Vec::new();
    for t in c.removed.iter().chain(&c.added) {
        if !owners.contains(&&t[0]) {
            owners.push(&t[0]);
        }
    }
    let per: Vec<String> = owners
        .into_iter()
        .map(|o| {
            format!(
                "{} {} → {}",
                atom_label(labels, o),
                rows(before, o),
                rows(after, o)
            )
        })
        .collect();
    format!("{}: {}", c.relation, per.join("  "))
}

/// 差分の表示。2 項は先頭の原子ごとに `a 旧 → 新`、それ以外は `-旧 +新`。
fn change_text(c: &uso800_core::result::ChangeJson, labels: &Labels) -> String {
    let arity = c
        .removed
        .iter()
        .chain(&c.added)
        .map(Vec::len)
        .next()
        .unwrap_or(2);
    if arity == 2 {
        let mut keys: Vec<&String> = Vec::new();
        for t in c.removed.iter().chain(&c.added) {
            if !keys.contains(&&t[0]) {
                keys.push(&t[0]);
            }
        }
        let per_key: Vec<String> = keys
            .into_iter()
            .map(|k| {
                let side = |ts: &Vec<Vec<String>>| -> String {
                    let v: Vec<&str> = ts
                        .iter()
                        .filter(|t| &t[0] == k)
                        .map(|t| atom_label(labels, &t[1]))
                        .collect();
                    if v.is_empty() {
                        "（なし）".to_string()
                    } else {
                        v.join("+")
                    }
                };
                format!(
                    "{} {} → {}",
                    atom_label(labels, k),
                    side(&c.removed),
                    side(&c.added)
                )
            })
            .collect();
        return format!("{}: {}", c.relation, per_key.join("  "));
    }
    let mut parts: Vec<String> = Vec::new();
    for t in &c.removed {
        parts.push(format!("-{}", tuple_text(t, labels, "->")));
    }
    for t in &c.added {
        parts.push(format!("+{}", tuple_text(t, labels, "->")));
    }
    format!("{}: {}", c.relation, parts.join(" "))
}

fn action_text(a: &Option<ActionJson>, labels: &Labels) -> String {
    match a {
        None => "（不明な遷移）".to_string(),
        Some(a) if a.name == "stutter" => "（何も起きない）".to_string(),
        Some(a) => {
            let args: Vec<String> = a.args.as_ref().map_or_else(Vec::new, |m| {
                m.0.iter()
                    .map(|(k, v)| format!("{k}={}", value_text(v, labels).replace(" + ", "+")))
                    .collect()
            });
            format!("{}[{}]", a.name, args.join(", "))
        }
    }
}

/// トレースの本体（トレース）。
pub(crate) fn trace_text(t: &TraceJson, plain: bool, out: &mut String) {
    trace_text_with(t, plain, false, out);
}

/// `inductive` のときは、有限の道の最後に「行き止まり」ではなく CTI の印をつける。
fn trace_text_with(t: &TraceJson, plain: bool, inductive: bool, out: &mut String) {
    let labels = trace_labels(t);
    let last = t.states.len().saturating_sub(1);
    // 列（`seq`）の関係は、差分ではなく前後の列で見せる（状態を順にたどって、いまの値を持っておく）
    let mut cur: std::collections::BTreeMap<String, Vec<Vec<String>>> =
        std::collections::BTreeMap::new();
    let mut seq_rels: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for r in t
        .states
        .first()
        .and_then(|s| s.relations.as_deref())
        .unwrap_or(&[])
    {
        cur.insert(r.name.clone(), r.tuples.clone());
        if r.seq {
            seq_rels.insert(r.name.clone());
        }
    }
    // `var` でないフィールド（設定など）の値。トレースの全状態で同じなので、state 0 の前に 1 度だけ出す
    // （Round 31。どの設定の反例かが見えるように）。組が多い関係は先頭だけにして、残りの数を添える
    const MAX_STATIC_ROWS: usize = 8;
    let static_lines: Vec<String> = t
        .static_part
        .relations
        .iter()
        .filter(|r| !r.tuples.is_empty())
        .map(|r| {
            let name = display_name_static(t, r);
            let shown = &r.tuples[..r.tuples.len().min(MAX_STATIC_ROWS)];
            let text = relation_text(&name, r.arity, r.seq, shown, &labels);
            if r.tuples.len() > MAX_STATIC_ROWS {
                format!("{text}  …（全 {} 組）", r.tuples.len())
            } else {
                text
            }
        })
        .collect();
    for (k, l) in static_lines.iter().enumerate() {
        if k == 0 {
            out.push_str(&format!("  static   {l}\n"));
        } else {
            out.push_str(&format!("{}{l}\n", " ".repeat(11)));
        }
    }
    for st in &t.states {
        let mut lines: Vec<String> = Vec::new();
        if st.i == 0 {
            for r in st.relations.as_deref().unwrap_or(&[]) {
                lines.push(relation_text(
                    &display_name(t, r),
                    r.arity,
                    r.seq,
                    &r.tuples,
                    &labels,
                ));
            }
        } else {
            lines.push(action_text(&st.action, &labels));
            let is_stutter = st.action.as_ref().is_some_and(|a| a.name == "stutter");
            let changes = st.changes.as_deref().unwrap_or(&[]);
            if changes.is_empty() && !is_stutter {
                lines.push("（値は変わりません）".to_string());
            }
            for c in changes {
                if seq_rels.contains(&c.relation) {
                    let before = cur.get(&c.relation).cloned().unwrap_or_default();
                    let mut after = before.clone();
                    after.retain(|x| !c.removed.contains(x));
                    after.extend(c.added.iter().cloned());
                    lines.push(seq_change_text(c, &before, &after, &labels));
                    cur.insert(c.relation.clone(), after);
                } else {
                    lines.push(change_text(c, &labels));
                }
            }
        }
        if lines.is_empty() {
            lines.push("（var の値はありません）".to_string());
        }
        // 輪の入口・行き止まりの印は最後の状態の最初の行につける
        if st.i == last {
            let mark = match (t.loop_to, plain) {
                (None, false) if inductive => "  ← ここで性質が破れます".to_string(),
                (None, true) if inductive => "  [P が破れる]".to_string(),
                (None, false) => "  ← ここで行き止まり（どの操作も実行できません）".to_string(),
                (None, true) => "  [行き止まり]".to_string(),
                (Some(l), false) if l == last => {
                    format!("  ← ここから state {l} に戻り続けます")
                }
                (Some(l), false) => format!("  ← このあと state {l} に戻って繰り返します"),
                (Some(l), true) if l == last => format!("  [state {l} に戻り続ける]"),
                (Some(l), true) => format!("  [このあと state {l} に戻る]"),
            };
            lines[0].push_str(&mark);
        }
        for (k, l) in lines.iter().enumerate() {
            if k == 0 {
                out.push_str(&format!("  state {}  {l}\n", st.i));
            } else {
                out.push_str(&format!("{}{l}\n", " ".repeat(11 + digits(st.i) - 1)));
            }
        }
    }
}

fn digits(n: usize) -> usize {
    n.to_string().len()
}

/// `static` の関係の表示名（同じ名前が複数あれば `持ち主.名前`）。
fn display_name_static(t: &TraceJson, r: &uso800_core::result::RelationJson) -> String {
    let dup = t
        .static_part
        .relations
        .iter()
        .filter(|x| x.name == r.name)
        .count()
        > 1;
    if dup {
        format!("{}.{}", r.owner, r.name)
    } else {
        r.name.clone()
    }
}

/// 同じ名前の関係が複数あるときは `持ち主.名前`。
fn display_name(t: &TraceJson, r: &uso800_core::result::RelationJson) -> String {
    let dup = t
        .states
        .iter()
        .filter_map(|s| s.relations.as_ref())
        .flatten()
        .filter(|x| x.name == r.name)
        .count()
        > 1;
    if dup {
        format!("{}.{}", r.owner, r.name)
    } else {
        r.name.clone()
    }
}

/// 説明文の中の atom の id（`Order$0`）を、表示用のラベル（`O0`）に置き換える。
fn relabel(text: &str, labels: &Labels) -> String {
    let mut pairs: Vec<(&String, &String)> = labels.iter().collect();
    pairs.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
    let mut out = text.to_string();
    for (id, label) in pairs {
        out = out.replace(id.as_str(), label);
    }
    out
}

/// 詳細化の責務の呼び名（`GRD ship → A/ship`・`SIM auth → （stuttering）`・`INV Order.status`・`EN`）。
fn refinement_label(rf: &uso800_core::result::RefinementJson) -> String {
    match &rf.concrete_action {
        Some(c) => format!(
            "{} {} → {}",
            rf.obligation,
            c,
            rf.abstract_action.as_deref().unwrap_or("（stuttering）")
        ),
        None => match &rf.abstract_invariant {
            Some(i) => format!("{} {i}", rf.obligation),
            None => rf.obligation.to_string(),
        },
    }
}

/// `--brief` と `--inst-from`: 事実が束縛した sig・欄の数を 1 行にする（Round 112。r109-007）。
/// 判定は変えない。`--inst-from` を付けたのに、どのコマンドにも事実が付かなかった（E0377）ときは出さない。
fn inst_binding_line(results: &[ResultJson], a: &Args) -> Option<String> {
    if a.inst_from.is_empty() {
        return None;
    }
    let inst = results
        .iter()
        .filter_map(|r| r.bounds.inst.as_ref())
        .find(|i| i.name == "inst_from_json")?;
    Some(format!(
        "事実で束縛: sig {} / 欄 {}（仕様の sig {} / 欄 {} のうち）",
        inst.sigs.len(),
        inst.fields.len(),
        a.spec_counts.0,
        a.spec_counts.1
    ))
}

/// 原子の表示名の並びを、連番（`p2`・`p3`・`p4`…）が 3 つ以上続くところだけ `p2〜p4` にまとめて並べる。
fn compact_names(names: &[String]) -> String {
    fn split(n: &str) -> Option<(&str, u64)> {
        let at = n.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        let (p, d) = n.split_at(at);
        if d.is_empty() || d.len() >= 18 {
            return None;
        }
        Some((p, d.parse().ok()?))
    }
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < names.len() {
        let mut j = i;
        if let Some((p, mut last)) = split(&names[i]) {
            while j + 1 < names.len()
                && split(&names[j + 1]).is_some_and(|(q, v)| q == p && v == last + 1)
            {
                j += 1;
                last += 1;
            }
        }
        if j - i >= 2 {
            out.push(format!("{}〜{}", names[i], names[j]));
        } else {
            out.extend(names[i..=j].iter().cloned());
        }
        i = j + 1;
    }
    out.join("、")
}

/// `--violators` の 1 行（Round 112）。数えられなかったときは、理由と `eval --expr` の案内。
fn violators_text(v: &uso800_core::violators::ViolatorsJson) -> String {
    if !v.available {
        return format!(
            "  違反の件数: {}。破る原子の一覧は `eval --expr` で調べられます",
            v.reason.as_deref().unwrap_or("出せません")
        );
    }
    let name =
        |a: &uso800_core::query::AtomRef| a.inst_name.clone().unwrap_or_else(|| a.label.clone());
    let count = v.count.unwrap_or(0);
    let single = v.vars.len() == 1;
    let head = if single {
        v.vars[0].clone()
    } else {
        format!("({})", v.vars.join(", "))
    };
    let of = match (&v.domain, v.total) {
        (Some(d), Some(t)) => format!("（{d} {t} 個のうち）"),
        _ => String::new(),
    };
    let unit = if single { "個" } else { "組" };
    let list = if single {
        let names: Vec<String> = v.tuples.iter().map(|t| name(&t[0])).collect();
        compact_names(&names)
    } else {
        v.tuples
            .iter()
            .map(|t| format!("({})", t.iter().map(&name).collect::<Vec<_>>().join(", ")))
            .collect::<Vec<_>>()
            .join("、")
    };
    let more = match v.omitted {
        Some(n) if n > 0 => format!("、ほか {n} {unit}"),
        _ => String::new(),
    };
    format!("  違反した {head}: {count} {unit}{of}: {list}{more}")
}

/// `--brief` の 1 行（コマンドの種類と名前・結果・スコープ。反例のときは違反した表明と、あれば証人。Round 37）。
fn brief_line(r: &ResultJson, plain: bool) -> String {
    let name = r.command.name.clone().unwrap_or_default();
    let inductive = r.result.as_ref().is_some_and(|b| b.inductive.is_some());
    let kind = if inductive {
        format!("{} inductive", r.command.kind)
    } else {
        r.command.kind.to_string()
    };
    let head = if name.is_empty() {
        kind
    } else {
        format!("{kind} {name}")
    };
    let mut bounds = bounds_text(&r.bounds, plain);
    if r.diagnostics.iter().any(|d| d.code == "E0330") {
        let bits = format!("{} bits", r.bounds.bits);
        let sep = if plain { ", " } else { "・" };
        bounds = if bounds == "なし" {
            bits
        } else {
            format!("{bounds}{sep}{bits}")
        };
    }
    let word = match r.status {
        Status::Ok if inductive => "帰納的",
        Status::Ok => "反例なし",
        Status::Violation if inductive => "帰納的でない",
        Status::Violation => "反例あり",
        Status::Sat => "例あり",
        Status::Unsat => "例なし",
        Status::Deadlock => "デッドロックあり",
        Status::SyntaxError => "構文エラー",
        Status::TypeError => "型エラー",
        Status::Timeout => "時間切れ",
        Status::ResourceLimit => "上限超過",
        Status::Unsupported => "未対応",
        Status::InternalError => "内部エラー",
    };
    let mut line = format!("{head}: {word}（{bounds}）");
    if let Some(body) = &r.result
        && r.status == Status::Violation
        && let Some(v) = &body.violation
    {
        line.push_str(&format!("  違反: {}", v.property));
        let labels = match (&body.trace, &body.instance) {
            (Some(tr), _) => trace_labels(tr),
            (None, Some(inst)) => uso800_core::result::label_map(inst),
            _ => Labels::new(),
        };
        let parts: Vec<String> = v
            .witness
            .0
            .iter()
            .map(|(k, val)| format!("{k} = {}", value_text(val, &labels)))
            .collect();
        if !parts.is_empty() {
            line.push_str(&format!("  証人: {}", parts.join("、")));
        }
    }
    for d in r
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
    {
        line.push_str(&format!("  [{}] {}", d.code, d.message));
    }
    // 桁あふれで反例を見落としているかもしれない「反例なし」は、1 行にも出す（E0333。Round 44）
    for d in r.diagnostics.iter().filter(|d| d.code == "E0333") {
        line.push_str(&if plain {
            format!("  警告 [E0333] {}", d.message)
        } else {
            format!("  桁あふれ注意！ {}", d.message)
        });
    }
    // 前提だけで矛盾していて、どんな表明も通ってしまう「反例なし」（空振り）も、1 行に出す（E0331。Round 72。B56）
    for d in r.diagnostics.iter().filter(|d| d.code == "E0331") {
        line.push_str(&if plain {
            format!("  警告 [E0331] {}", d.message)
        } else {
            format!("  {} 空振り注意！ [E0331] {}", face::VACUOUS, d.message)
        });
    }
    line
}

fn render_result(r: &ResultJson, plain: bool, source: &str) -> String {
    let mut out = String::new();
    let name = r.command.name.clone().unwrap_or_default();
    let kind = if r.result.as_ref().is_some_and(|b| b.inductive.is_some()) {
        format!("{} inductive", r.command.kind)
    } else {
        r.command.kind.to_string()
    };
    let rf_label = r.refinement.as_ref().map(refinement_label);
    let head = if let Some(l) = &rf_label {
        format!("# {kind} refinement {l}")
    } else if name.is_empty() {
        format!("# {kind}")
    } else {
        format!("# {kind} {name}")
    };
    out.push_str(&head);
    out.push('\n');
    // 整数を使うコマンドには警告 E0330 が付く。そのときはスコープにビット幅も出し、警告を末尾に表示する
    let int_notes: Vec<&str> = r
        .diagnostics
        .iter()
        .filter(|d| d.code == "E0330")
        .map(|d| d.message.as_str())
        .collect();
    let bounds = if int_notes.is_empty() {
        bounds_text(&r.bounds, plain)
    } else {
        let b = bounds_text(&r.bounds, plain);
        let bits = format!("{} bits", r.bounds.bits);
        let sep = if plain { ", " } else { "・" };
        if b == "なし" {
            bits
        } else {
            format!("{b}{sep}{bits}")
        }
    };
    let ub = r.result.as_ref().and_then(|b| b.unbounded.as_ref());
    let range_line = match (ub, plain) {
        (Some(u), true) => format!(
            "  スコープ: {bounds}（原子は有界、トレースの長さは無制限。{}{}）\n",
            u.method,
            u.k.map_or(String::new(), |k| format!("、反例は状態 {k} 個"))
        ),
        (Some(u), false) => format!(
            "  スコープ: {bounds}（原子の数は有界、トレースの長さは無制限の検査です。最短の反例は状態 {} 個）\n",
            u.k.unwrap_or(0)
        ),
        (None, true) => format!("  スコープ: {bounds}（有界の検査）\n"),
        (None, false) => format!("  スコープ: {bounds}（有界の検査です）\n"),
    };
    // `--unbounded` を頼んだのに有界で調べたときは、そのことと理由を 1 行足す（Round 31）
    let fallback_line = match &r.unbounded_fallback {
        Some(f) if plain => format!(
            "  注意: --unbounded を頼まれましたが、無界にできなかったので有界で調べました（{}）\n",
            f.reasons.join(" / ")
        ),
        Some(f) => format!(
            "  注意: --unbounded を頼まれましたが、無界の検査にできなかったので、有界で調べました。{}\n",
            f.reasons.join(" ")
        ),
        None => String::new(),
    };
    let range_line = format!("{range_line}{fallback_line}");
    let mut fair_line = fairness_line(&r.bounds, plain);
    for d in r.diagnostics.iter().filter(|d| d.code == "E0424") {
        let label = if plain {
            "警告 [E0424]"
        } else {
            "重くなる注意！"
        };
        fair_line.push_str(&format!("  {label} {}\n", d.message));
    }
    let range_line = format!(
        "{range_line}{fair_line}{}{}",
        inst_line(r, plain),
        minimized_line(r, plain)
    );
    // `--next` の 2 つ目以降のインスタンス
    let nth = r.solution.filter(|s| s.index > 1);
    if let Some(e) = &r.explore {
        let label = match e.op {
            "fork" => format!("fork {}", e.k.unwrap_or(0)),
            "new_init" => "new init".to_string(),
            "new_config" => "new config".to_string(),
            _ => "new trace".to_string(),
        };
        let none = e.found == 0 || !matches!(r.status, Status::Violation | Status::Sat);
        if none && e.timed_out {
            // 尽きたのではなく、時間切れ（下の「時間切れです」の表示に続く）
            out.push_str(&if plain {
                format!(
                    "探索 [{label}] インスタンス #{} から: 時間の上限で決着がつきませんでした\n",
                    e.anchor
                )
            } else {
                format!(
                    "インスタンス #{} から {label} で探しましたが、時間の上限に達して決着がつきませんでした\n",
                    e.anchor
                )
            });
        }
        if !(none && e.timed_out) {
            out.push_str(&match (none && !e.timed_out, plain) {
                (true, true) => {
                    format!("探索 [{label}] インスタンス #{} から: 別のインスタンスはありません\n", e.anchor)
                }
                (true, false) => format!(
                    "インスタンス #{} から {label} で探しましたが、もう別のインスタンスはありませんでした\n",
                    e.anchor
                ),
                (false, true) => format!(
                    "探索 [{label}] インスタンス #{} から: {}/{}\n",
                    e.anchor, e.found, e.of_requested
                ),
                (false, false) => format!(
                    "インスタンス #{} から {label} で見つけたインスタンス（{}/{}）\n",
                    e.anchor, e.found, e.of_requested
                ),
            });
        }
        if none && !e.timed_out {
            out.push_str(&format!(
                "  スコープ: {bounds}（有界の検査です。このスコープでは、ほかにありません）\n"
            ));
            return out;
        }
    }
    let prop = match &rf_label {
        Some(l) => format!("詳細化の責務 {l}"),
        None => r
            .result
            .as_ref()
            .and_then(|b| b.violation.as_ref())
            .map_or_else(|| name.clone(), |v| v.property.clone()),
    };
    let inductive = r.result.as_ref().and_then(|b| b.inductive.as_ref());
    match r.status {
        Status::Ok if inductive.is_some() => {
            if plain {
                out.push_str(&format!("帰納的（スコープ: {bounds}）\n"));
            } else {
                out.push_str(&format!("帰納的です！（{bounds} のスコープで）\n"));
            }
            out.push_str(
                "  base（init なら P）と step（P を満たす状態から 1 回遷移しても P）の両方で、CTI は見つかりませんでした\n",
            );
            out.push_str("  このスコープのうえでの結果です。Lean で無界に証明する前の見込みとして使ってください\n");
        }
        Status::Violation if inductive.is_some() => {
            let phase = inductive.and_then(|i| i.phase).unwrap_or("");
            if plain {
                out.push_str(&format!("帰納的でない: {phase}\n"));
            } else {
                out.push_str(&format!(
                    "帰納的ではありません（CTI はっけん）: {prop}（{phase}）\n"
                ));
            }
            out.push_str(&range_line);
            out.push('\n');
            if let Some(body) = &r.result
                && let Some(tr) = &body.trace
            {
                trace_text_with(tr, plain, true, &mut out);
                out.push('\n');
                if let Some(v) = &body.violation {
                    let labels = trace_labels(tr);
                    out.push_str(&format!("  {}\n", relabel(&v.hint, &labels)));
                    if let Some(sp) = &v.span {
                        let index = LineIndex::new(source);
                        let text = index.line_text(sp.line).trim();
                        out.push_str(&format!("  （{}:{}  {text}）\n", sp.file, sp.line));
                    }
                }
            }
            if phase == "base" {
                out.push_str(
                    "  注意: init が P を満たさないので、P は本当に成り立たないのかもしれません（嘘の可能性が高い）\n",
                );
            }
        }
        Status::Ok if ub.is_some_and(|u| u.verdict == "holds") => {
            let k = ub.and_then(|u| u.k).unwrap_or(0);
            if plain {
                out.push_str(&format!(
                    "反例なし: どの長さのトレースでも成り立つ（k = {k}。スコープ: {bounds}）\n"
                ));
            } else {
                out.push_str(&format!(
                    "{} どんなに長いトレースでも、嘘は見つかりません！（k = {k} で決着。{bounds} のスコープで）\n",
                    face::NEVER
                ));
            }
            if ub.is_some_and(|u| u.method == "k-liveness") {
                let (rounds, depth) = ub
                    .and_then(|u| u.k_liveness.as_ref())
                    .map_or((0, 0), |p| (p.rounds, p.depth));
                out.push_str(&format!(
                    "  k-liveness: 反例の条件（公平なまま、監視がずっと真）が続く間に、公平性の証拠が 1 周する回数は {rounds} 回を超えない（深さ {depth} の k-帰納法）。回数に上限があるので、輪は作れず、反例はない\n"
                ));
            } else if ub.is_some_and(|u| u.method == "recurrence-diameter") {
                out.push_str(&format!(
                    "  base: 状態 {k} 個までの輪つきのトレース（公平なものだけ）に反例なし。道: 初期状態から始まる「どの状態も違う道」は、{} 状態では作れないので、これより長い反例は縮められる\n",
                    k + 1
                ));
            } else {
                out.push_str(&format!(
                    "  base: 長さ {k} までのトレースに反例なし。step: 長さ {} の「どの状態も違う道」で、前の {k} 状態が成り立つのに最後で破れることはない\n",
                    k + 1
                ));
            }
            out.push_str(
                "  トレースの長さは無制限ですが、原子の数（スコープ）は有限のままです。スコープを超えた原子の数の話ではありません\n",
            );
            if ub.is_some_and(|u| u.vacuous) {
                out.push_str(if plain {
                    "  注意: 前提（invariant・init など）だけで矛盾していて、初期状態がありません。この結果は空振りです\n"
                } else {
                    "  （空振りの注意）前提だけで矛盾していて、初期状態が 1 つもありません。どんな表明も通ってしまいます\n"
                });
            }
        }
        Status::Ok if name == "deadlock" => {
            if plain {
                out.push_str(&format!("デッドロックなし（スコープ: {bounds}）\n"));
            } else {
                out.push_str(&format!(
                    "{} 行き止まりは見つかりませんでした（{bounds} のスコープで）\n",
                    face::NOT_FOUND
                ));
            }
        }
        Status::Ok => {
            if plain {
                out.push_str(&format!("反例なし（スコープ: {bounds}）\n"));
            } else {
                out.push_str(&format!(
                    "{} 嘘は見つかりませんでした（{bounds} のスコープで）\n",
                    face::NOT_FOUND
                ));
            }
            out.push_str(&fallback_line);
            out.push_str(&fair_line);
        }
        Status::Violation => {
            if let Some(sol) = nth {
                out.push_str(&format!("別の反例（{}/{}）\n", sol.index, sol.of_requested));
            } else if plain {
                out.push_str(&format!("違反: {prop}\n"));
            } else {
                out.push_str(&format!(
                    "{} 嘘はっけん！ {prop} は守られていません\n",
                    face::FOUND
                ));
            }
            out.push_str(&range_line);
            out.push('\n');
            if let Some(body) = &r.result
                && let Some(tr) = &body.trace
            {
                trace_text(tr, plain, &mut out);
                out.push('\n');
                if let Some(v) = &body.violation {
                    let labels = trace_labels(tr);
                    out.push_str(&format!("  {}\n", relabel(&v.hint, &labels)));
                    if let Some(sp) = &v.span {
                        let index = LineIndex::new(source);
                        let text = index.line_text(sp.line).trim();
                        out.push_str(&format!("  （{}:{}  {text}）\n", sp.file, sp.line));
                    }
                }
            } else if let Some(body) = &r.result
                && let Some(inst) = &body.instance
            {
                instance_text(inst, &mut out);
                out.push('\n');
                let labels = uso800_core::result::label_map(inst);
                if let Some(v) = &body.violation {
                    let parts: Vec<String> = v
                        .witness
                        .0
                        .iter()
                        .map(|(k, val)| format!("{k} = {}", value_text(val, &labels)))
                        .collect();
                    if parts.is_empty() {
                        out.push_str(&format!("  {prop} が成り立たないインスタンスです\n"));
                    } else {
                        out.push_str(&format!(
                            "  {} のとき {prop} が成り立ちません\n",
                            parts.join("、")
                        ));
                    }
                    static_subterms_text(&v.subterms, plain, &mut out);
                    if let Some(sp) = &v.span {
                        let index = LineIndex::new(source);
                        let text = index.line_text(sp.line).trim();
                        out.push_str(&format!("  （{}:{}  {text}）\n", sp.file, sp.line));
                    }
                }
            }
        }
        Status::Sat => {
            if let Some(sol) = nth {
                out.push_str(&format!("別の例（{}/{}）\n", sol.index, sol.of_requested));
            } else {
                out.push_str(if plain {
                    "例あり\n"
                } else {
                    "ほんとの例も見つけました\n"
                });
            }
            out.push_str(&range_line);
            out.push('\n');
            if let Some(tr) = r.result.as_ref().and_then(|b| b.trace.as_ref()) {
                trace_text(tr, plain, &mut out);
                if !tr.skolems.is_empty() {
                    let labels = trace_labels(tr);
                    out.push('\n');
                    let parts: Vec<String> = tr
                        .skolems
                        .iter()
                        .map(|s| format!("{} = {}", s.name, value_text(&s.value, &labels)))
                        .collect();
                    out.push_str(&format!("  例の値: {}\n", parts.join("、")));
                }
            } else if let Some(inst) = r.result.as_ref().and_then(|b| b.instance.as_ref()) {
                instance_text(inst, &mut out);
                if !inst.skolems.is_empty() {
                    let labels = uso800_core::result::label_map(inst);
                    out.push('\n');
                    let parts: Vec<String> = inst
                        .skolems
                        .iter()
                        .map(|s| format!("{} = {}", s.name, value_text(&s.value, &labels)))
                        .collect();
                    out.push_str(&format!("  例の値: {}\n", parts.join("、")));
                }
            }
        }
        Status::Unsat => {
            if plain {
                out.push_str(&format!("例なし（スコープ: {bounds}）\n"));
            } else {
                out.push_str(&format!(
                    "その条件を満たす例は見つかりませんでした（{bounds} のスコープで）\n"
                ));
            }
            out.push_str(&fair_line);
        }
        Status::Unsupported => {
            out.push_str(if plain {
                "未対応:\n"
            } else {
                "まだ対応していません:\n"
            });
            // 警告（lint など）は先に stderr へ出しているので、ここでは理由（エラー）だけを出す
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                out.push_str(&format!("  [{}] {}\n", d.code, d.message));
            }
        }
        Status::ResourceLimit if ub.is_some() => {
            let max_k = ub.map_or(0, |u| u.max_k);
            if plain {
                out.push_str(&format!(
                    "未決着: k = {max_k} まで。長さ {max_k} までのトレースでは反例なし、それより長いものは未確認\n"
                ));
            } else {
                out.push_str(&format!(
                    "決着がつきませんでした（k = {max_k} まで試しました）\n"
                ));
                out.push_str(&format!(
                    "  長さ {max_k} までのトレースには、嘘は見つかっていません。もっと長いトレースのことは、まだ分かりません\n"
                ));
            }
            out.push_str(&format!("  スコープ: {bounds}\n"));
            if ub.is_some_and(|u| u.method == "k-liveness") {
                out.push_str(
                    "  k-liveness と再帰の直径の両方を試しましたが、どちらも決着しませんでした。--max-k で上限を増やすか、スコープ（原子の数）を小さくしてください\n",
                );
            } else if ub.is_some_and(|u| u.method == "recurrence-diameter") {
                out.push_str(
                    "  活性の無界の検査は、初期状態から始まる「どの状態も違う道」の最大の長さまで調べると決着します。--max-k で上限を増やすか、スコープ（原子の数）を小さくしてください。`--liveness auto` を付けると、k-liveness で先に示せることもあります\n",
                );
            } else {
                out.push_str(
                    "  --max-k で k の上限を増やすか、不変条件（invariant）を強めてください。`check inductive` の CTI が手がかりになります\n",
                );
            }
        }
        Status::ResourceLimit => {
            out.push_str(if plain {
                "上限超過:\n"
            } else {
                "大きすぎて調べきれません:\n"
            });
            // 警告（lint など）は先に stderr へ出しているので、ここでは理由（エラー）だけを出す
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                out.push_str(&format!("  [{}] {}\n", d.code, d.message));
            }
        }
        Status::Timeout => {
            out.push_str(if plain {
                "タイムアウト\n"
            } else {
                "時間切れです\n"
            });
            // どこまで調べようとしていたか（決着はついていない）
            out.push_str(&format!("  スコープ: {bounds}（決着はついていません）\n"));
            // 警告（lint など）は先に stderr へ出しているので、ここでは理由（エラー）だけを出す
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                out.push_str(&format!("  [{}] {}\n", d.code, d.message));
            }
        }
        Status::InternalError => {
            out.push_str(if plain {
                "内部エラー:\n"
            } else {
                "内部エラーです（これは uso800 のバグです）:\n"
            });
            // 警告（lint など）は先に stderr へ出しているので、ここでは理由（エラー）だけを出す
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                out.push_str(&format!("  [{}] {}\n", d.code, d.message));
            }
        }
        Status::Deadlock => {
            let tr = r.result.as_ref().and_then(|b| b.trace.as_ref());
            let k = tr.map_or(0, |t| t.states.len().saturating_sub(1));
            if plain {
                out.push_str(&format!("デッドロック: state {} で行き止まり\n", k));
            } else {
                out.push_str(&format!(
                    "{} 行き止まりはっけん！ 何もできない状態があります\n",
                    face::FOUND
                ));
            }
            out.push_str(&range_line);
            out.push('\n');
            if let Some(tr) = tr {
                trace_text(tr, plain, &mut out);
                out.push('\n');
                out.push_str(&format!("  state {k} では、どの操作も実行できません\n"));
            }
        }
        Status::SyntaxError | Status::TypeError => {
            out.push_str(&format!("{}\n", r.status.as_str()));
        }
    }
    if r.solution.is_some_and(|s| s.timed_out)
        || r.explore
            .as_ref()
            .is_some_and(|e| e.timed_out && e.found > 0)
    {
        out.push_str(if plain {
            "時間の上限で探索を止めました（これ以上ないとは確かめられていません。E0902）\n"
        } else {
            "時間の上限に達したので、探索を途中で止めました（「これで全部」とは言えません）\n"
        });
    }
    if let Some(sol) = r.solution.filter(|s| s.exhausted) {
        out.push_str(&if plain {
            format!("全 {} 件（これ以上ありません）\n", sol.index)
        } else {
            format!("これで全部です（全 {} 個）\n", sol.index)
        });
    }
    core_text(r, plain, &mut out);
    vacuity_text(r, plain, &mut out);
    certificate_text(r, plain, &bounds, &mut out);
    for note in int_notes {
        out.push_str(&format!(
            "  {}{note}\n",
            if plain {
                "注意: "
            } else {
                "（整数の注意）"
            }
        ));
    }
    for d in r
        .diagnostics
        .iter()
        .filter(|d| d.code == "E0332" || d.code == "E0333")
    {
        out.push_str(&if plain {
            format!("  警告 [{}] {}\n", d.code, d.message)
        } else {
            format!("  桁あふれ注意！ {}\n", d.message)
        });
    }
    // 行き止まりが sig の空のインスタンスだったときの注意（Round 42）
    for d in r.diagnostics.iter().filter(|d| d.code == "E0355") {
        out.push_str(&if plain {
            format!("  警告 [E0355] {}\n", d.message)
        } else {
            format!("  空っぽのインスタンスかも！ {}\n", d.message)
        });
    }
    out
}

/// 証明書（`--certify`）の表示。確かめたことと、確かめていないことを、調べたスコープと一緒に出す。
fn certificate_text(r: &ResultJson, plain: bool, bounds: &str, out: &mut String) {
    use uso800_core::result::CertStatus;
    let Some(c) = &r.certificate else {
        return;
    };
    let how = if c.mode == "kernel" {
        "Lean のカーネルだけで"
    } else {
        "Lean の検査器で"
    };
    let tool = match (&c.solver, &c.checker) {
        (Some(s), Some(k)) => format!("{s} の LRAT 証明を {k} が検査"),
        _ => String::new(),
    };
    let n = c.checks.len();
    let sizes: Vec<String> = c
        .checks
        .iter()
        .map(|k| format!("{} 変数・{} 節", k.variables, k.clauses))
        .collect();
    let translated = c
        .checks
        .iter()
        .filter(|k| {
            k.translation
                .as_ref()
                .is_some_and(|t| t.status == CertStatus::Checked)
        })
        .count();
    match c.status {
        CertStatus::Checked => {
            if plain {
                out.push_str(&format!(
                    "証明書: checked（{}、CNF {n} 件、{}。{tool}。変換の検算: 回路から作り直した CNF との一致 {translated}/{n} 件）\n",
                    c.mode,
                    sizes.join(" / ")
                ));
            } else {
                out.push_str(&format!(
                    "  証明書つき！ 「この CNF は充足不能」を{how}確かめました（CNF {n} 件: {}）\n    {tool}\n    しかも CNF が回路の Tseitin 変換と一致することも、別の実装（Lean）で確かめました（{translated}/{n} 件）\n",
                    sizes.join(" / ")
                ));
            }
            out.push_str(&format!(
                "  確かめたのはここまでです。仕様から回路への翻訳は確かめていません（スコープ: {bounds} の有界の検査）\n"
            ));
        }
        CertStatus::Failed => {
            let why = c.reason.as_deref().unwrap_or("理由は不明です");
            if plain {
                out.push_str(&format!("証明書: failed（{why}）\n"));
            } else {
                out.push_str(&format!(
                    "  証明書がおかしい！ 検査を通りませんでした: {why}\n"
                ));
            }
            out.push_str("  この「反例なし」は証明で裏づけられていません\n");
        }
        CertStatus::Skipped => {
            let why = c.reason.as_deref().unwrap_or("理由は不明です");
            if plain {
                out.push_str(&format!("証明書: skipped（{why}）\n"));
            } else {
                out.push_str(&format!("  証明書は作りませんでした: {why}\n"));
            }
        }
    }
}

/// 前提が一度も成り立たない `check` の注意（E0353）と、調べられなかった理由（Round 31）。
fn vacuity_text(r: &ResultJson, plain: bool, out: &mut String) {
    let Some(v) = &r.vacuity else { return };
    if v.vacuous {
        out.push_str(&if plain {
            format!("  警告 [E0353] {}\n", v.reason)
        } else {
            format!("  {} 空振り注意！ {}\n", face::VACUOUS, v.reason)
        });
    } else if !v.only_when_empty.is_empty() {
        out.push_str(&if plain {
            format!("  警告 [E0354] {}\n", v.reason)
        } else {
            format!("  {} 空振り注意！ {}\n", face::VACUOUS, v.reason)
        });
    } else if !v.checked {
        out.push_str(&if plain {
            format!("  前提の確認: 飛ばしました（{}）\n", v.reason)
        } else {
            format!("  前提が成り立つかの確認は飛ばしました: {}\n", v.reason)
        });
    }
}

/// 矛盾の原因（unsat core）と、空振りの警告 E0331。
fn core_text(r: &ResultJson, plain: bool, out: &mut String) {
    for d in r.diagnostics.iter().filter(|d| d.code == "E0331") {
        // 原因の一覧は下の core の行で出すので、メッセージの前半だけを使う
        let msg = d
            .message
            .split_once("矛盾の原因:")
            .map_or(d.message.as_str(), |x| x.0);
        out.push_str(&if plain {
            format!("  警告 [E0331] {msg}\n")
        } else {
            format!("  {} 空振り注意！ {msg}\n", face::VACUOUS)
        });
    }
    if let Some(core) = r.result.as_ref().and_then(|b| b.core.as_ref()) {
        for l in core_lines(core, plain) {
            out.push_str(&format!("  {l}\n"));
        }
    }
}

/// core の表示（インデントなしの行）。
pub(crate) fn core_lines(core: &CoreJson, plain: bool) -> Vec<String> {
    let item = |c: &CoreItemJson| match &c.span {
        Some(sp) => format!("{}（{}:{}）", c.decl, sp.file, sp.line),
        None => c.decl.clone(),
    };
    let list = |xs: &[CoreItemJson]| xs.iter().map(item).collect::<Vec<_>>().join("、");
    let mut lines = Vec::new();
    if !core.must.is_empty() {
        let label = if plain {
            "矛盾の原因(must)"
        } else {
            "矛盾の原因"
        };
        lines.push(format!("{label}: {}", list(&core.must)));
    }
    if !core.may.is_empty() {
        let label = if plain {
            "矛盾の原因(may)"
        } else {
            "ほかに関わりうるもの"
        };
        lines.push(format!("{label}: {}", list(&core.may)));
    }
    if core.must.is_empty() && core.may.is_empty() {
        lines.push(
            if plain {
                "矛盾の原因: 宣言に結びつかない制約だけで矛盾しています"
            } else {
                "矛盾の原因: 宣言に結びつく制約は見当たりません（構造そのものの矛盾です）"
            }
            .to_string(),
        );
    }
    if !core.minimal {
        lines.push(
            "（原因が多いので最小化していません。実際には余分な制約を含むかもしれません）"
                .to_string(),
        );
    }
    lines
}

// ---- test ----

/// `assert P is … Q` の 1 行目の名前（ラベルと、書いた関係）。
fn relation_title(name: &str, r: &uso800_core::result::AssertRelationJson) -> String {
    let phrase = match r.kind {
        "sufficient" => "sufficient for",
        "necessary" => "necessary for",
        "consistent" => "consistent with",
        _ => "inconsistent with",
    };
    let written = format!("{} is {phrase} {}", r.p, r.q);
    if name == written || name.contains(" is ") {
        written
    } else {
        format!("{name}: {written}")
    }
}

/// `assert P is … Q` の結果の説明（日本語）。
fn relation_verdict_text(
    r: &uso800_core::result::AssertRelationJson,
    outcome: TestOutcome,
    plain: bool,
) -> String {
    let _ = outcome;
    let short = |x: &str, fallback: &str| {
        if x.chars().count() <= 28 {
            format!("`{x}`")
        } else {
            fallback.to_string()
        }
    };
    let (p, q) = (short(&r.p, "P"), short(&r.q, "Q"));
    let t = match (r.kind, r.verdict) {
        ("sufficient", "holds") => {
            format!("十分条件がスコープの中で成り立ちました（{p} ならば {q}）")
        }
        ("necessary", "holds") => {
            format!("必要条件がスコープの中で成り立ちました（{q} ならば {p}）")
        }
        ("sufficient", "counterexample") => {
            format!(
                "反例: {p} を満たすのに {q} を満たさないインスタンスがあります（十分条件ではありません）"
            )
        }
        ("necessary", "counterexample") => {
            format!(
                "反例: {q} を満たすのに {p} を満たさないインスタンスがあります（必要条件ではありません）"
            )
        }
        ("consistent", "consistent") => format!("{p} と {q} は同時に成り立ちます（例あり）"),
        ("consistent", "vacuous") => {
            let why = match (r.p_satisfiable, r.q_satisfiable) {
                (Some(false), _) => format!("{p} だけでも成り立ちません"),
                (_, Some(false)) => format!("{q} だけでも成り立ちません"),
                (Some(true), Some(true)) => {
                    "どちらも単独では成り立つのに、同時には成り立ちません".to_string()
                }
                _ => "同時に成り立つインスタンスがありません".to_string(),
            };
            format!("空振り: {why}（{p} と {q} は両立しません）")
        }
        ("inconsistent", "inconsistent") => {
            format!("{p} と {q} は同時には成り立ちません（両立しません）")
        }
        ("inconsistent", "consistent") => {
            format!("{p} と {q} は同時に成り立ってしまいます（例あり）")
        }
        _ => "決着しませんでした".to_string(),
    };
    if plain {
        format!("[{}] {t}", r.verdict)
    } else {
        format!("【{}】{t}", r.verdict)
    }
}

fn run_tests<B: SatBackend + Default>(model: &Model, src: &SourceInfo<'_>, a: &Args) -> ExitCode {
    let entries: Vec<TestEntryJson> = uso800_core::result::run_all_tests::<B>(model, src);
    let code = entries
        .iter()
        .map(|e| match (e.outcome, e.expect) {
            (TestOutcome::Pass, _) => 0u8,
            (TestOutcome::Fail, _) => 1,
            (TestOutcome::Skipped, _) => exit_code(e.status),
        })
        .max()
        .unwrap_or(0);
    if a.json {
        let suites = uso800_core::result::summarize_suites(&entries);
        let v = TestsJson {
            schema_version: uso800_core::result::SCHEMA_VERSION,
            tests: entries,
            suites,
        };
        match serde_json::to_string_pretty(&v) {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("uso800 test: JSON にできません: {e}"),
        }
        return ExitCode::from(code);
    }
    let plain = a.plain;
    let mut out = String::new();
    let (mut pass, mut fail, mut skipped) = (0, 0, 0);
    for e in &entries {
        let bounds = e
            .bounds
            .as_ref()
            .map_or(String::new(), |b| bounds_text(b, plain));
        let (mark, detail) = match e.outcome {
            TestOutcome::Pass => {
                pass += 1;
                (if plain { "PASS" } else { "合格" }, String::new())
            }
            TestOutcome::Fail => {
                fail += 1;
                (
                    if plain { "FAIL" } else { "不合格" },
                    if e.expect == "example" {
                        "（代入したインスタンスは、制約か本体を満たしません）".to_string()
                    } else {
                        format!("（{}・結果は {}）", e.expect, e.status.as_str())
                    },
                )
            }
            TestOutcome::Skipped => {
                skipped += 1;
                (
                    if plain { "SKIP" } else { "おやすみ" },
                    format!("（{}）", e.status.as_str()),
                )
            }
        };
        let range = if bounds.is_empty() {
            String::new()
        } else {
            format!("  スコープ: {bounds}")
        };
        if let Some(r) = &e.relation {
            out.push_str(&format!(
                "{mark}  {}  {}{range}\n",
                relation_title(&e.name, r),
                relation_verdict_text(r, e.outcome, plain)
            ));
        } else {
            out.push_str(&format!(
                "{mark}  {}  is {}{detail}{range}\n",
                e.name, e.expect
            ));
        }
        for d in &e.diagnostics {
            out.push_str(&format!("      [{}] {}\n", d.code, d.message));
        }
        if let Some(core) = &e.core {
            for l in core_lines(core, plain) {
                out.push_str(&format!("      {l}\n"));
            }
        }
        if e.relation.is_some()
            && let Some(body) = &e.result
        {
            let mut t = String::new();
            if let Some(tr) = &body.trace {
                trace_text(tr, plain, &mut t);
            } else if let Some(inst) = &body.instance {
                instance_text(inst, &mut t);
            }
            for l in t.lines() {
                out.push_str(&format!("      {l}\n"));
            }
        }
    }
    for s in uso800_core::result::summarize_suites(&entries) {
        out.push_str(&if plain {
            format!(
                "suite for {}: {} 件中 {} 件合格, {} 件不合格, {} 件スキップ\n",
                s.pred,
                s.tests.len(),
                s.pass,
                s.fail,
                s.skipped
            )
        } else {
            format!(
                "スイート {}: {} 件が合格、{} 件が不合格、{} 件はおやすみ（全 {} 件）\n",
                s.pred,
                s.pass,
                s.fail,
                s.skipped,
                s.tests.len()
            )
        });
    }
    if plain {
        out.push_str(&format!(
            "テスト: {} 件中 {pass} 件合格, {fail} 件不合格, {skipped} 件スキップ\n",
            entries.len()
        ));
    } else {
        out.push_str(&format!(
            "テスト {} 件: {pass} 件が合格、{fail} 件が不合格、{skipped} 件はおやすみ\n",
            entries.len()
        ));
    }
    print!("{out}");
    ExitCode::from(code)
}

/// 静的な反例の部分式の真偽（偽の項を目立たせる）。項が 1 つだけのときは性質そのものなので出さない。
fn static_subterms_text(
    subterms: &[uso800_core::result::SubtermJson],
    plain: bool,
    out: &mut String,
) {
    if subterms.len() < 2 {
        return;
    }
    out.push_str(if plain {
        "  部分式の値:\n"
    } else {
        "  どの項がうそ？\n"
    });
    for t in subterms {
        let v = t.values_by_state.first().copied().unwrap_or(false);
        let mark = match (v, plain) {
            (true, _) => "真",
            (false, true) => "偽",
            (false, false) => "偽 <-",
        };
        out.push_str(&format!("    {mark}  {}\n", t.expr));
    }
}
