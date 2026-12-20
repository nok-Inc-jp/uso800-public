//! `--certify`: 「反例なし」「例なし」（UNSAT）の証明書。docs/spec/certificate.md。
//!
//! 流れ（CNF ごと）:
//! 1. CNF を DIMACS にして sha256 を取る（assumption を使った求解の CNF なら、単位節にして足してある）
//! 2. 変換の検算: CNF を作る直前の回路の書き出しを、Lean の `uso800-cnf-check` に渡す。
//!    Lean が回路から CNF を作り直し、uso800 の CNF と節の集まりが一致することを確かめる
//! 3. 新しい CaDiCaL に assumption なしで解かせ、LRAT の証明を書かせる
//! 4. LRAT を確かめる。
//!    - `native`（既定）: Lean の検査器（`uso800-lrat-check`）を外部プロセスで呼び、
//!      `Std.Tactic.BVDecide.LRAT.check`（`check_sound` が証明済み）に通す（Lean のコンパイラを信じる）
//!    - `kernel`: CNF と LRAT を Lean のファイルに埋め込み、`decide +kernel` で Lean のカーネルだけに確かめさせる
//!
//! 確かめるのは「この CNF が充足不能」と「この CNF が回路の Tseitin 変換と一致する」まで。
//! 仕様から回路への翻訳は確かめていない。

use std::path::PathBuf;

use uso800_core::result::{CertStatus, CertificateJson, TrustJson};
use uso800_core::run::{Outcome, OutcomeKind};

/// このビルドで証明書を作れるか（feature `cadical`）。
pub const AVAILABLE: bool = cfg!(feature = "cadical");

/// LRAT をどう確かめるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Lean の検査器をネイティブに動かす（速い。Lean のコンパイラを信じる）。
    #[default]
    Native,
    /// Lean のカーネルだけで確かめる（遅い。小さい CNF 向け）。
    Kernel,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Native => "native",
            Mode::Kernel => "kernel",
        }
    }
}

/// 証明書の設定。
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// CNF と LRAT を残すディレクトリ。`None` なら一時ディレクトリに作って、検査後に消す。
    #[cfg_attr(not(feature = "cadical"), allow(dead_code))]
    pub dir: Option<PathBuf>,
    #[cfg_attr(not(feature = "cadical"), allow(dead_code))]
    pub mode: Mode,
}

/// 結果の `certificate.trust`。確かめたことと、信じていること。
pub fn trust(mode: Mode) -> TrustJson {
    let (lrat, base) = match mode {
        Mode::Native => (
            "CaDiCaL の LRAT 証明を、Lean 4 の検証済み LRAT 検査器 Std.Tactic.BVDecide.LRAT.check が受理した",
            "Lean のカーネルとコンパイラ（検査器をネイティブで動かす）、DIMACS の読み取り（lean/certcheck/Uso800Cert/Dimacs.lean の短い parseDimacs）",
        ),
        Mode::Kernel => (
            "CaDiCaL の LRAT 証明を、Lean のカーネルだけが評価して受理した（decide +kernel。Lean.ofReduceBool を使わない。検査器の健全性は lean/certcheck/Uso800Cert/Kernel.lean の定理 sound）",
            "Lean のカーネル（コンパイラは信じない）、CNF の意味の定義（lean/certcheck/Uso800Cert/Kernel.lean の Sat・litVal）、Lean のファイルに埋め込んだ CNF のデータ（uso800 が DIMACS と同じ CNF から書き出したもの）",
        ),
    };
    TrustJson {
        verified: format!(
            "(1) ソルバーに渡した CNF が充足不能であること（{lrat}）。\
             (2) その CNF が、uso800 が書き出した回路から別の実装（Lean の uso800-cnf-check）で作り直した Tseitin 変換と、節の集まりまで一致すること"
        ),
        assumed: vec![
            "仕様から回路（Circuit-IR）への翻訳（型検査・スコープ確定・Rel-IR・回路の構築・ハッシュコンシング）の正しさ。確かめていない".to_string(),
            "回路の書き出し（cert_export）が、変換器に渡した回路を忠実に写していること（書き出しは uso800 の関数）。変換の検算は、いまの作り方（Tseitin の両方向の節・根の AND を平坦に要求）に対するもの".to_string(),
            "変換の検算の検査器（lean/certcheck/CnfCheck.lean）は、ネイティブに動かしている（Lean のコンパイラを信じる）".to_string(),
            "証明書の CNF は、ソルバーに渡した CNF を同じ変換器で作り直したもの（変数の数・節の数は照合済み。中身の一致までは確かめていない）".to_string(),
            base.to_string(),
            "有界の検査であること（bounds のスコープより大きいインスタンスは調べていない）".to_string(),
        ],
    }
}

fn skipped(reason: impl Into<String>, mode: Mode) -> CertificateJson {
    CertificateJson {
        status: CertStatus::Skipped,
        reason: Some(reason.into()),
        format: "lrat",
        mode: mode.name(),
        solver: None,
        checker: None,
        checks: Vec::new(),
        trust: trust(mode),
    }
}

/// 結果 1 つ分の証明書を作る。`o` が UNSAT でなければ `None`（SAT の反例は評価器で検算済みなので作らない）。
/// `label` はファイル名の元（`cmd0` など）。
pub fn certify(o: &Outcome, label: &str, opts: &Options) -> Option<CertificateJson> {
    if !matches!(o.kind, OutcomeKind::Unsat) {
        return None;
    }
    if o.cnfs.is_empty() {
        return Some(skipped(
            "この結果には CNF がありません（翻訳の段階で矛盾と分かったか、調べる状態の数が 0 です）",
            opts.mode,
        ));
    }
    Some(imp::certify_cnfs(&o.cnfs, &o.circuits, label, opts))
}

#[cfg(not(feature = "cadical"))]
mod imp {
    use super::*;
    use uso800_core::sat::Cnf;

    pub fn certify_cnfs(_: &[Cnf], _: &[String], _: &str, opts: &Options) -> CertificateJson {
        skipped(
            "このビルドには CaDiCaL がありません（--features cadical でビルドしてください）",
            opts.mode,
        )
    }
}

#[cfg(feature = "cadical")]
mod imp {
    use super::*;
    use crate::certify_kernel;
    use std::path::Path;
    use std::process::Command;
    use std::sync::OnceLock;
    use std::time::Instant;
    use uso800_core::result::{CertCheckJson, KernelJson, TranslationJson};

    use sha2::{Digest, Sha256};
    use uso800_core::sat::{CadicalBackend, Cnf, SatResult, lrat_solve};

    /// Lean の道具の場所。
    struct Tools {
        lrat: PathBuf,
        /// 変換の検算の検査器（見つからなければ `None`。検算は `skipped` になる）。
        cnf_check: Option<PathBuf>,
        /// `lean/certcheck`（カーネルの検査に要る。環境変数で実行ファイルだけ指定したときは `None`）。
        dir: Option<PathBuf>,
        label: String,
    }

    fn sha256_hex(text: &str) -> String {
        Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// `lean/certcheck`（lakefile.toml のあるディレクトリ）を、カレントと実行ファイルの祖先から探す。
    fn find_certcheck_dir() -> Option<PathBuf> {
        let mut starts: Vec<PathBuf> = Vec::new();
        if let Ok(d) = std::env::current_dir() {
            starts.push(d);
        }
        if let Ok(e) = std::env::current_exe()
            && let Some(p) = e.parent()
        {
            starts.push(p.to_path_buf());
        }
        starts.iter().find_map(|s| {
            s.ancestors()
                .map(|a| a.join("lean").join("certcheck"))
                .find(|d| d.join("lakefile.toml").is_file())
        })
    }

    fn lake_exe() -> PathBuf {
        let from_home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".elan/bin/lake"));
        match from_home {
            Some(p) if p.is_file() => p,
            _ => PathBuf::from("lake"),
        }
    }

    fn toolchain_label(dir: Option<&Path>, what: &str) -> String {
        let ver = dir
            .and_then(|d| std::fs::read_to_string(d.join("lean-toolchain")).ok())
            .and_then(|t| t.trim().rsplit_once(":v").map(|(_, v)| v.to_string()));
        match ver {
            Some(v) => format!("Lean {v} {what}"),
            None => format!("Lean 4 {what}"),
        }
    }

    /// 一番短い `lake build` の失敗の理由。
    fn lake_failure(out: &std::process::Output) -> String {
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .chain(String::from_utf8_lossy(&out.stdout).lines())
            .last()
            .unwrap_or("")
            .to_string()
    }

    fn locate_tools() -> Result<Tools, String> {
        if let Some(p) = std::env::var_os("USO800_LRAT_CHECK") {
            let lrat = PathBuf::from(p);
            if !lrat.is_file() {
                return Err(format!(
                    "USO800_LRAT_CHECK が指す {} がありません",
                    lrat.display()
                ));
            }
            // 変換の検算の検査器は、環境変数か、LRAT の検査器と同じディレクトリから探す
            let cnf_check = std::env::var_os("USO800_CNF_CHECK")
                .map(PathBuf::from)
                .or_else(|| lrat.parent().map(|d| d.join("uso800-cnf-check")))
                .filter(|p| p.is_file());
            let dir = find_certcheck_dir();
            let label = toolchain_label(dir.as_deref(), "Std.Tactic.BVDecide.LRAT.check");
            return Ok(Tools {
                lrat,
                cnf_check,
                dir,
                label,
            });
        }
        let dir = find_certcheck_dir().ok_or_else(|| {
            "Lean の検査器（lean/certcheck）が見つかりません。リポジトリの中で実行するか、\
             USO800_LRAT_CHECK に uso800-lrat-check のパスを指定してください"
                .to_string()
        })?;
        let lrat = dir.join(".lake/build/bin/uso800-lrat-check");
        let cnf_check = dir.join(".lake/build/bin/uso800-cnf-check");
        let kernel_olean = dir.join(".lake/build/lib/lean/Uso800Cert/Kernel.olean");
        if !lrat.is_file() || !cnf_check.is_file() || !kernel_olean.is_file() {
            let out = Command::new(lake_exe())
                .arg("build")
                .current_dir(&dir)
                .output()
                .map_err(|e| format!("lake を実行できません（Lean を入れてください）: {e}"))?;
            if !out.status.success() || !lrat.is_file() || !cnf_check.is_file() {
                return Err(format!(
                    "lean/certcheck のビルドに失敗しました: {}",
                    lake_failure(&out)
                ));
            }
        }
        let label = toolchain_label(Some(&dir), "Std.Tactic.BVDecide.LRAT.check");
        Ok(Tools {
            lrat,
            cnf_check: Some(cnf_check),
            dir: Some(dir),
            label,
        })
    }

    fn tools() -> &'static Result<Tools, String> {
        static C: OnceLock<Result<Tools, String>> = OnceLock::new();
        C.get_or_init(locate_tools)
    }

    fn work_dir(opts: &Options) -> Result<(PathBuf, bool), String> {
        match &opts.dir {
            Some(d) => {
                std::fs::create_dir_all(d)
                    .map_err(|e| format!("{} を作れません: {e}", d.display()))?;
                Ok((d.clone(), false))
            }
            None => {
                use std::sync::atomic::{AtomicUsize, Ordering};
                static N: AtomicUsize = AtomicUsize::new(0);
                let d = std::env::temp_dir().join(format!(
                    "uso800-cert-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&d)
                    .map_err(|e| format!("{} を作れません: {e}", d.display()))?;
                Ok((d, true))
            }
        }
    }

    pub fn certify_cnfs(
        cnfs: &[Cnf],
        circuits: &[String],
        label: &str,
        opts: &Options,
    ) -> CertificateJson {
        let tools = match tools() {
            Ok(c) => c,
            Err(e) => return skipped(e.clone(), opts.mode),
        };
        if opts.mode == Mode::Kernel && tools.dir.is_none() {
            return skipped(
                "カーネルの検査には lean/certcheck のディレクトリが要ります（リポジトリの中で実行してください）",
                opts.mode,
            );
        }
        let (dir, temp) = match work_dir(opts) {
            Ok(x) => x,
            Err(e) => return skipped(e, opts.mode),
        };
        let checks: Vec<CertCheckJson> = cnfs
            .iter()
            .enumerate()
            .map(|(k, cnf)| {
                check_one(
                    cnf,
                    circuits.get(k).map(String::as_str),
                    &format!("{label}-{k}"),
                    &dir,
                    temp,
                    tools,
                    opts.mode,
                )
            })
            .collect();
        if temp {
            let _ = std::fs::remove_dir_all(&dir);
        }
        let status = if checks.iter().any(|c| c.status == CertStatus::Failed) {
            CertStatus::Failed
        } else if checks.iter().all(|c| c.status == CertStatus::Checked) {
            CertStatus::Checked
        } else {
            CertStatus::Skipped
        };
        let reason = checks
            .iter()
            .find(|c| c.status != CertStatus::Checked)
            .and_then(|c| c.reason.clone());
        let checker = match opts.mode {
            Mode::Native => tools.label.clone(),
            Mode::Kernel => toolchain_label(
                tools.dir.as_deref(),
                "カーネル（decide +kernel）。検査器 lean/certcheck/Uso800Cert/Kernel.lean",
            ),
        };
        CertificateJson {
            status,
            reason,
            format: "lrat",
            mode: opts.mode.name(),
            solver: Some(format!("cadical {}", CadicalBackend::version())),
            checker: Some(checker),
            checks,
            trust: trust(opts.mode),
        }
    }

    /// CaDiCaL は、読み込みの時点で矛盾が分かる CNF（空節・逆向きの単位節）には証明を書かない。
    /// 証明に節の追加が 1 行もないときだけ、単位伝播の反駁（空節の追加 1 行）を補う。
    /// 補った行が間違っていても、Lean の検査器が拒否するだけ。
    fn complete_trivial_proof(cnf: &Cnf, lrat_path: &Path) -> Result<(), String> {
        let text =
            std::fs::read_to_string(lrat_path).map_err(|e| format!("LRAT を読めません: {e}"))?;
        let has_addition = text
            .lines()
            .any(|l| l.split_whitespace().nth(1).is_some_and(|t| t != "d"));
        if has_addition {
            return Ok(());
        }
        let hints = cnf
            .bcp_refutation()
            .ok_or_else(|| "CaDiCaL の証明が空で、単位伝播でも矛盾を示せません".to_string())?;
        let hints: Vec<String> = hints.iter().map(usize::to_string).collect();
        let line = format!("{} 0 {} 0\n", cnf.clauses.len() + 1, hints.join(" "));
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(lrat_path)
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .map_err(|e| format!("LRAT に書けません: {e}"))
    }

    /// 変換の検算。`circuit` は回路の書き出し。
    fn check_translation(
        circuit: Option<&str>,
        cnf_path: &Path,
        stem: &str,
        dir: &Path,
        temp: bool,
        tools: &Tools,
    ) -> TranslationJson {
        let mut t = TranslationJson {
            status: CertStatus::Skipped,
            reason: None,
            expected_clauses: None,
            check_ms: None,
            circuit_file: None,
        };
        let Some(exe) = &tools.cnf_check else {
            t.reason = Some(
                "変換の検算の検査器（uso800-cnf-check）が見つかりません（lake build してください）"
                    .into(),
            );
            return t;
        };
        let Some(circuit) = circuit else {
            t.reason = Some("回路の書き出しがありません".into());
            return t;
        };
        let path = dir.join(format!("{stem}.circuit"));
        if let Err(e) = std::fs::write(&path, circuit) {
            t.reason = Some(format!("{} に書けません: {e}", path.display()));
            return t;
        }
        if !temp {
            t.circuit_file = Some(path.display().to_string());
        }
        let started = Instant::now();
        let run = Command::new(exe).arg(&path).arg(cnf_path).output();
        t.check_ms = Some(started.elapsed().as_millis() as u64);
        let run = match run {
            Ok(r) => r,
            Err(e) => {
                t.reason = Some(format!("変換の検算の検査器を実行できません: {e}"));
                return t;
            }
        };
        let json: Option<serde_json::Value> = String::from_utf8_lossy(&run.stdout)
            .lines()
            .rev()
            .find_map(|l| serde_json::from_str(l).ok());
        let status = json
            .as_ref()
            .and_then(|j| j.get("status"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        t.expected_clauses = json
            .as_ref()
            .and_then(|j| j.get("expected_clauses"))
            .and_then(|v| v.as_u64());
        let reason = json
            .as_ref()
            .and_then(|j| j.get("reason"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        if run.status.success() && status == "matched" {
            t.status = CertStatus::Checked;
        } else if status == "mismatch" {
            t.status = CertStatus::Failed;
            t.reason = Some(format!(
                "変換の検算が一致しませんでした: {}",
                reason.unwrap_or_default()
            ));
        } else {
            t.reason = Some(reason.unwrap_or_else(|| {
                format!(
                    "変換の検算の検査器が異常終了しました: {}",
                    String::from_utf8_lossy(&run.stderr).trim()
                )
            }));
        }
        t
    }

    /// LRAT をネイティブの検査器で確かめる。
    fn check_native(cnf_path: &Path, lrat_path: &Path, tools: &Tools, out: &mut CertCheckJson) {
        let t = Instant::now();
        let run = Command::new(&tools.lrat)
            .arg(cnf_path)
            .arg(lrat_path)
            .output();
        out.check_ms = Some(t.elapsed().as_millis() as u64);
        let run = match run {
            Ok(r) => r,
            Err(e) => {
                out.status = CertStatus::Skipped;
                out.reason = Some(format!("Lean の検査器を実行できません: {e}"));
                return;
            }
        };
        let stdout = String::from_utf8_lossy(&run.stdout);
        let json: Option<serde_json::Value> = stdout
            .lines()
            .rev()
            .find_map(|l| serde_json::from_str(l).ok());
        out.lrat_steps = json
            .as_ref()
            .and_then(|j| j.get("lrat_steps"))
            .and_then(|v| v.as_u64());
        let status = json
            .as_ref()
            .and_then(|j| j.get("status"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if run.status.success() && status == "checked" {
            out.status = CertStatus::Checked;
        } else {
            let why = json
                .as_ref()
                .and_then(|j| j.get("reason"))
                .and_then(|v| v.as_str())
                .map_or_else(
                    || {
                        format!(
                            "検査器が異常終了しました: {}",
                            String::from_utf8_lossy(&run.stderr).trim()
                        )
                    },
                    str::to_string,
                );
            out.reason = Some(why);
        }
    }

    /// カーネルの検査の大きさの上限（環境変数。0 は無制限）。
    fn kernel_limit(name: &str, default: usize) -> usize {
        match std::env::var(name)
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
        {
            Some(0) => usize::MAX,
            Some(n) => n,
            None => default,
        }
    }

    /// LRAT を Lean のカーネルだけで確かめる。
    fn check_kernel(
        cnf: &Cnf,
        sha: &str,
        lrat_path: &Path,
        lean_path: &Path,
        temp: bool,
        tools: &Tools,
        out: &mut CertCheckJson,
    ) {
        let Some(certcheck) = &tools.dir else {
            out.status = CertStatus::Skipped;
            out.reason = Some("lean/certcheck のディレクトリが見つかりません".into());
            return;
        };
        let text = match std::fs::read_to_string(lrat_path) {
            Ok(t) => t,
            Err(e) => {
                out.reason = Some(format!("LRAT を読めません: {e}"));
                return;
            }
        };
        let steps = match certify_kernel::parse_lrat(&text) {
            Ok(s) => s,
            Err(e) => {
                out.status = CertStatus::Skipped;
                out.reason = Some(e);
                return;
            }
        };
        out.lrat_steps = Some(steps.len() as u64);
        // カーネルの評価は遅く、メモリも使う（406 変数・1298 節で 3.3 GB、596 変数・2392 節で 7.3 GB）。大きすぎるものは断る
        let (max_clauses, max_steps) = (
            kernel_limit("USO800_KERNEL_MAX_CLAUSES", 3000),
            kernel_limit("USO800_KERNEL_MAX_STEPS", 800),
        );
        if cnf.clauses.len() > max_clauses || steps.len() > max_steps {
            out.status = CertStatus::Skipped;
            out.reason = Some(format!(
                "カーネルの検査には大きすぎます（{} 節・LRAT {} 行。上限は {max_clauses} 節・{max_steps} 行）。\
                 環境変数 USO800_KERNEL_MAX_CLAUSES・USO800_KERNEL_MAX_STEPS で上限を変えられます（0 は無制限）。--certify（native）なら確かめられます",
                cnf.clauses.len(),
                steps.len()
            ));
            return;
        }
        if let Err(e) = std::fs::write(lean_path, certify_kernel::lean_source(cnf, &steps, sha)) {
            out.status = CertStatus::Skipped;
            out.reason = Some(format!("{} に書けません: {e}", lean_path.display()));
            return;
        }
        // `lake env lean` は lean/certcheck で動くので、相対の `--certify-dir` でも見つかるように絶対パスにする
        let lean_abs = std::fs::canonicalize(lean_path).unwrap_or_else(|_| lean_path.to_path_buf());
        let t = Instant::now();
        let run = Command::new(lake_exe())
            .args(["env", "lean"])
            .arg(&lean_abs)
            .current_dir(certcheck)
            .output();
        let ms = Some(t.elapsed().as_millis() as u64);
        out.check_ms = ms;
        let run = match run {
            Ok(r) => r,
            Err(e) => {
                out.status = CertStatus::Skipped;
                out.reason = Some(format!("lake env lean を実行できません: {e}"));
                return;
            }
        };
        let stdout = String::from_utf8_lossy(&run.stdout);
        let axioms = certify_kernel::parse_axioms(&stdout);
        let lean_file = (!temp).then(|| lean_path.display().to_string());
        match (&axioms, run.status.success()) {
            (Some(ax), true) => {
                if let Some(bad) = certify_kernel::forbidden_axiom(ax) {
                    out.reason = Some(format!(
                        "定理が許していない公理 {bad} に依存しています（許すのは {}）",
                        certify_kernel::ALLOWED_AXIOMS.join("・")
                    ));
                } else {
                    out.status = CertStatus::Checked;
                }
            }
            _ => {
                let msg = stdout
                    .lines()
                    .find(|l| l.contains("error"))
                    .map(str::to_string)
                    .unwrap_or_else(|| String::from_utf8_lossy(&run.stderr).trim().to_string());
                out.reason = Some(format!("Lean のカーネルが証明を受理しませんでした: {msg}"));
            }
        }
        out.kernel = Some(KernelJson {
            axioms: axioms.unwrap_or_default(),
            check_ms: ms,
            lean_file,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn check_one(
        cnf: &Cnf,
        circuit: Option<&str>,
        stem: &str,
        dir: &Path,
        temp: bool,
        tools: &Tools,
        mode: Mode,
    ) -> CertCheckJson {
        let dimacs = cnf.to_dimacs();
        let sha = sha256_hex(&dimacs);
        let mut out = CertCheckJson {
            status: CertStatus::Failed,
            reason: None,
            cnf_sha256: sha.clone(),
            variables: cnf.num_vars,
            clauses: cnf.clauses.len(),
            lrat_steps: None,
            lrat_bytes: None,
            prove_ms: None,
            check_ms: None,
            cnf_file: None,
            lrat_file: None,
            translation: None,
            kernel: None,
        };
        let cnf_path = dir.join(format!("{stem}.cnf"));
        let lrat_path = dir.join(format!("{stem}.lrat"));
        if let Err(e) = std::fs::write(&cnf_path, &dimacs) {
            out.status = CertStatus::Skipped;
            out.reason = Some(format!("{} に書けません: {e}", cnf_path.display()));
            return out;
        }
        if !temp {
            out.cnf_file = Some(cnf_path.display().to_string());
            out.lrat_file = Some(lrat_path.display().to_string());
        }
        // 変換の検算（回路 → CNF）
        let translation = check_translation(circuit, &cnf_path, stem, dir, temp, tools);
        let t = Instant::now();
        let res = lrat_solve(&cnf_path, &lrat_path);
        out.prove_ms = Some(t.elapsed().as_millis() as u64);
        match res {
            Ok(SatResult::Unsat) => {
                if let Err(e) = complete_trivial_proof(cnf, &lrat_path) {
                    out.reason = Some(e);
                    out.translation = Some(translation);
                    return out;
                }
            }
            Ok(SatResult::Sat) => {
                out.reason = Some(
                    "CaDiCaL はこの CNF を充足可能と答えました（ソルバー同士の結果が食い違っています）"
                        .to_string(),
                );
                out.translation = Some(translation);
                return out;
            }
            Ok(SatResult::Unknown) => {
                out.reason = Some("CaDiCaL が決着をつけられませんでした".to_string());
                out.translation = Some(translation);
                return out;
            }
            Err(e) => {
                out.reason = Some(e);
                out.translation = Some(translation);
                return out;
            }
        }
        out.lrat_bytes = std::fs::metadata(&lrat_path).ok().map(|m| m.len());
        match mode {
            Mode::Native => check_native(&cnf_path, &lrat_path, tools, &mut out),
            Mode::Kernel => {
                let lean_path = dir.join(format!("{stem}.kernel.lean"));
                check_kernel(cnf, &sha, &lrat_path, &lean_path, temp, tools, &mut out);
            }
        }
        // 変換の検算の結果を合わせる（どちらかが失敗なら失敗。検算できなかったら、チェック済みとは言わない）
        match (out.status, translation.status) {
            (CertStatus::Failed, _) => {}
            (_, CertStatus::Failed) => {
                out.status = CertStatus::Failed;
                out.reason = translation.reason.clone();
            }
            (CertStatus::Checked, CertStatus::Skipped) => {
                out.status = CertStatus::Skipped;
                out.reason = Some(format!(
                    "LRAT は確かめましたが、変換の検算ができませんでした: {}",
                    translation.reason.clone().unwrap_or_default()
                ));
            }
            _ => {}
        }
        out.translation = Some(translation);
        out
    }
}
