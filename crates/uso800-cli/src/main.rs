//! `uso800` コマンド。
#![forbid(unsafe_code)]

use std::process::ExitCode;

/// 使い方の誤り・未実装のときの終了コード（sysexits の EX_USAGE）。
const EXIT_USAGE: u8 = 64;
/// 仕様のエラー（構文・型）があるときの終了コード。
const EXIT_SPEC_ERROR: u8 = 2;

/// 仕様のソースファイル（`.uso`）を上限（16 MB）つきで読む。読めないときは、メッセージを出して使い方の誤りの終了コード。
pub(crate) fn read_spec(cmd: &str, path: &str) -> Result<String, ExitCode> {
    use uso800_core::source_file::{MAX_SOURCE_LABEL, SourceReadError, read_source_file};
    read_source_file(path).map_err(|e| {
        match e {
            SourceReadError::TooLarge => {
                eprintln!(
                    "uso800 {cmd}: {path} が大きすぎます（ソースの上限は {MAX_SOURCE_LABEL}）"
                );
            }
            SourceReadError::Io(e) => eprintln!("uso800 {cmd}: {path} を読めません: {e}"),
        }
        ExitCode::from(EXIT_USAGE)
    })
}

/// 仕様を読んで型検査する。`inst_from`（`--inst-from FILE.json`）があれば、その JSON の部分インスタンスを足す（Round 31）。
/// 戻り値のソースは、`inst` の宣言を足したあとのもの（診断の位置・結果の `source` に使う）。
pub(crate) fn load_spec(
    cmd: &str,
    path: &str,
    source: String,
    inst_from: &[String],
) -> Result<(String, uso800_core::typeck::Loaded), ExitCode> {
    // `--inst-from` は複数回書ける（Round 111）。1 つなら、これまでどおりそのまま読む
    let json = match inst_from {
        [] => {
            let loaded = uso800_core::typeck::load(path, &source);
            return Ok((source, loaded));
        }
        [one] => read_spec(cmd, one)?,
        many => {
            let mut parts = Vec::new();
            for json_path in many {
                let text = read_spec(cmd, json_path)?;
                match uso800_core::inst_json::normalize(&text) {
                    Ok(top) => parts.push((json_path.clone(), top)),
                    Err(e) => {
                        eprintln!("uso800 {cmd}: {json_path}: {e}");
                        return Err(ExitCode::from(EXIT_USAGE));
                    }
                }
            }
            match uso800_core::inst_json::merge(parts) {
                Ok(j) => j,
                Err(e) => {
                    eprintln!("uso800 {cmd}: {e}");
                    return Err(ExitCode::from(EXIT_USAGE));
                }
            }
        }
    };
    let json_path = inst_from.join(" + ");
    match uso800_core::typeck::load_with_inst_json(path, &source, &json) {
        Ok(x) => Ok(x),
        Err(e) => {
            eprintln!("uso800 {cmd}: {json_path}: {e}");
            Err(ExitCode::from(EXIT_USAGE))
        }
    }
}

mod against_cmd;
mod certify;
mod certify_kernel;
mod diff_cmd;
mod dot_cmd;
mod dot_theme;
mod enabled_cmd;
mod eval_cmd;
mod export_cmd;
mod face;
mod formalize_cmd;
mod hook_cmd;
mod itf_cmd;
mod lean_cmd;
mod parse_cmd;
mod req_cmd;
mod simulate_cmd;
mod solve_cmd;
mod testgen_cmd;
mod trace_cmd;

fn parse_command(args: &[String]) -> ExitCode {
    parse_cmd::run(args)
}

/// `uso800 … | head` のように、読み手が先に閉じたときの終了コード（シェルの SIGPIPE と同じ 128 + 13）。
const EXIT_BROKEN_PIPE: i32 = 141;

/// 標準出力が閉じられていたら（`println!` が panic する）、バックトレースを出さずに静かに終わる。
/// Rust は SIGPIPE を無視するので、何もしないと `uso800 run … | head` が panic のメッセージを出す。
fn quiet_on_broken_pipe() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.to_string().contains("Broken pipe") {
            std::process::exit(EXIT_BROKEN_PIPE);
        }
        default(info);
    }));
}

fn main() -> ExitCode {
    quiet_on_broken_pipe();
    // 深い式（構文解析は左結合の鎖を 1000 まで受け付ける）でスタックがあふれないよう、大きなスタックのスレッドで動かす
    // （bugs.md の B22）
    uso800_core::stack::with_big_stack(real_main)
}

fn real_main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `uso800 <コマンド> --help`（-h）も、使い方を標準出力に出して 0 で終わる（`uso800 --help` と同じ）
    if args.len() >= 2 && args[1..].iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match args.first().map(String::as_str) {
        #[cfg(feature = "mcp")]
        Some("mcp") => match uso800_mcp::serve_stdio() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("uso800 mcp: {e}");
                ExitCode::from(EXIT_USAGE)
            }
        },
        Some("parse") => parse_command(&args[1..]),
        Some("check") => solve_cmd::run(solve_cmd::Mode::Check, &args[1..]),
        Some("run") => solve_cmd::run(solve_cmd::Mode::Run, &args[1..]),
        Some("test") => solve_cmd::run(solve_cmd::Mode::Test, &args[1..]),
        Some("eval") => eval_cmd::run(&args[1..]),
        Some("dot") => dot_cmd::run(&args[1..]),
        Some("trace") => trace_cmd::run(&args[1..]),
        Some("testgen") => testgen_cmd::run(&args[1..]),
        Some("itf") => itf_cmd::run(&args[1..]),
        Some("simulate") => simulate_cmd::run(&args[1..]),
        Some("enabled") => enabled_cmd::run(&args[1..]),
        Some("lean") => lean_cmd::run(&args[1..]),
        Some("export") => export_cmd::run(&args[1..]),
        Some("req") => req_cmd::run(&args[1..]),
        Some("diff") => diff_cmd::run(&args[1..]),
        Some("formalize") => formalize_cmd::run(&args[1..]),
        Some("hook") => hook_cmd::run(&args[1..]),
        // --help は使い方を標準出力に出して 0 で終わる（引数なし・知らないコマンドは標準エラーと 64）
        Some("--help" | "-h" | "help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("uso800 {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}

const USAGE: &str = "\
使い方:
  uso800 check <file.uso> [--cmd NAME|INDEX | --all] [--next N] [--json] [--plain]   反例（仕様の嘘）を探す
  uso800 run   <file.uso> [--cmd NAME|INDEX | --all] [--next N] [--json] [--plain]   仕様を満たす例を探す
                            check・run の共通: [--fork K | --new init|config|trace [--anchor N]]（反例の周りを探す）
                            [--minimize SPEC | --maximize SPEC]（最小・最大の例）[--timeout SEC] [--solver batsat|cadical]
                            [--inst-from FILE.json]...（外の JSON の部分インスタンスを、inst のないコマンドに付ける。{ sigs, fields } の形か、結果 JSON そのもの。複数回書くと 1 つにまとめる。同じ sig・フィールドが重なると E0360）
                            [--loop-state]（--json の trace に、戻り先へ戻る最後の遷移のあとの状態 loop_state を足す）
                            [--permute-labels N]（--json の結果に、見つけたインスタンスの原子の名前を同じ sig の中で並べ替えた版を N 通りまで足す）
                            [--brief]（結果をコマンドごとに 1 行にする。--json とは一緒に使えない。--inst-from があれば、事実が束縛した sig・欄の数の行も足す）
                            [--certify[=native|kernel] [--certify-dir DIR]]（「反例なし」の証明書。cadical つきのビルド）
                            [--no-fairness]（この実行だけ公平性の仮定 fair action を外す。option fairness = off と同じ）
                            check だけ: [--unbounded] [--max-k N] [--liveness recurrence-diameter|k-liveness|auto]（無界の検査。既定は auto）
                                        [--no-vacuity]（前提の空振りの確認をしない）[--no-overflow-check]（桁あふれで見落としていないかの確認 E0333 をしない）
                                        [--violators]（反例で、表明 all x: S | … を破る原子の件数と一覧を足す。--json は violators に出す）
  uso800 test  <file.uso> [--json] [--plain] [--solver batsat|cadical] [--timeout SEC]   test expect と example を実行する
  uso800 test  <file.uso> --against REF.uso [--mutants N [--seed S]] [--json] [--plain] [--timeout SEC]
                            テストを参照の仕様（人が承認したもの）でも実行して、結果が食い違うか調べる
                            （--mutants は参照の変異をテストが見つけるかを測る）
  uso800 parse <file.uso> [--json] [--plain]   構文解析と型検査だけ（検査はしない）
  uso800 eval  <file.uso> [--cmd NAME|INDEX] [--state N] [--expr EXPR | --table NAME] [--inst-from FILE.json]... [--max-tuples N] [--json] [--plain]
                            反例・例の上で式を評価する（--expr なしは REPL）。--table は述語・関数の引数の組の全部と値の表
                            （インスタンスは --cmd のコマンドか --inst-from。なければ一番小さいスコープの 1 つ）
                            式の中では、inst・--inst-from の原子の名前（a1 か `a1）、原子の表示名（`A0）も書ける
                            --inst-from は { sigs, fields } の形か、check・run の結果 JSON（instance・trace の static）。複数回書くと 1 つにまとめる
  uso800 dot   <result.json|-> [--index N] [--state N] [--theme FILE] [--project SIG[=ATOM]] [--dark] [--plain]
                            結果 JSON から Graphviz の DOT を出す（--state はトレースの状態、--theme は図の見た目、
                            --project は sig の原子ごとの射影）
  uso800 trace <file.uso> <log.json> [--json] [--plain] [--next M] [--timeout SEC] [--max-events N] [--max-search N] [--max-assignments N]
                            実装のログ（トレース）が仕様で許されるかを調べる（--next は部分ログの埋め方を M 通りまで列挙）
  uso800 trace <file.uso> --itf <trace.itf.json> [--map map.json]   ITF（Quint・Apalache のトレース）を読んで調べる
  uso800 itf   export|import <file.uso> <入力> [--map FILE] [--out FILE] [--plain]   ログと ITF の相互変換
  uso800 testgen <file.uso> [--count N] [--steps K] [--scope N] [--bits N] [--rejects M]
                            [--cover ACTION[,ACTION…]] [--single-term] [--format json|itf|trace] [--json] [--out FILE] [--timeout SEC]
                            実装のテストケース（受け入れるべき・拒むべき）を、ログと同じ形で出す
                            （--cover は、指定した操作を必ず含む accept のトレースだけを作る。結果に操作ごとの網羅の表）
                            （reject は、ガードの項ごとに 1 つずつ。--single-term は 1 項だけ偽のものだけ。--format trace は run の trace と同じ形）
  uso800 simulate <file.uso> [--runs N] [--steps M] [--seed S] [--scope N] [--bits N] [--invariants claim|assume]
                            [--assert NAME] [--observe EXPR] [--out FILE] [--cases FILE] [--cases-format log|trace] [--rejects K]
                            [--cover ACTION[,ACTION…]] [--weight ACTION=N] [--timeout SEC]
                            ランダムなシミュレーション（乱択。見つからなくても成り立つとは言えない）
                            （--cover は指定の操作を先に選び、含むトレースだけをケースにする。--weight は操作を選ぶ重み）
  uso800 enabled <file.uso> (--cmd NAME|INDEX [--state N] | --log LOG.json [--step K]) [--body] [--timeout SEC]
                            その状態で起こせる操作と引数の一覧
  uso800 lean  <file.uso> [--out DIR] [--module NAME] [--no-results] [--plain]
                            仕様と反例を Lean 4 のコードに書き出す
  uso800 export kani <file.uso> [--out FILE] [--scope SPEC | --cmd NAME|INDEX] [--impl PATH] [--unwind N] [--plain]
  uso800 export ts   <file.uso> [--out FILE] [--pbt FILE] [--scope SPEC | --cmd NAME|INDEX] [--plain]
                            仕様から、Kani のハーネス（Rust）と実行できる仕様（TypeScript）を書き出す
  uso800 req   check <X.requirements.md> [<X.uso>] [--json] [--plain]
                            要件ファイル（`## 要件` の表）と仕様の宣言を突き合わせる（E1001〜E1012。SAT は使わない）
  uso800 diff  <before.uso> <after.uso> [--json] [--plain]
                            assert・invariant・init の追加・削除・変更と、強くなったか弱くなったか
                            （承認が要る変更があれば終了コード 1）
  uso800 formalize compare <file.uso> [NAME ...] [--formula EXPR ...] [--for SCOPE] [--timeout SEC] [--json] [--plain]
                            式の候補（引数のない pred・assert・式）どうしで答えが分かれる例を探す（解釈の分かれ目）
  uso800 formalize draft <X.requirements.md> [<X.uso>] [--out FILE] [--json] [--plain]
                            要件の表から、仕様にまだない宣言の下書きを作る
  uso800 formalize import <schema.sql|schema.json> [--format sql|json] [--out FILE] [--json] [--plain]
                            DB のスキーマ（SQL）・JSON Schema・OpenAPI から sig とフィールドの下書きを作る
  uso800 hook  post-tool-use | stop
                            Claude Code の hook から呼ぶ（標準入力に hook の JSON。終了コードは常に 0。
                            問題は .uso800/issues.json に残す）
  uso800 mcp                MCP サーバー（stdio）
  uso800 --help | -h | help この使い方を出す
  uso800 --version | -V     版を出す";
