//! 最小の反例・最小の例（`minimize`・`maximize`。Round 26。docs/spec/grammar.md の 22 章）。
//!
//! 通常の求解（`solve`。時相なら最短の長さの再探索まで）で見つけた解を出発点に、目的の値が
//! もっと良い解を、SAT ソルバーを繰り返し呼んで探す（MaxSAT も新しいソルバーも使わない）。
//!
//! - 目的は回路のビットベクタにする。`atoms` は「存在する原子」のゲートの個数（`bitvec::count` の加算回路）、
//!   整数の式は翻訳器の `int`。
//! - 「いまの値より良い」を表すゲート（定数との比較）を **assumption** にして解く。SAT なら新しい解で更新、
//!   UNSAT なら「その範囲に、これより良い解はない」が確かめられた（最適の証明）。加算回路は 1 度だけ作る。
//! - 項目が複数なら辞書式。先の項目が最適と分かったら、その値に固定（恒久の節）して、次の項目へ進む。
//! - 時間の上限（`--timeout`）で `Unknown` が返ったら、そこまでの最良の解を `proven: false` で返す。
//!   最適の主張は、UNSAT の答えを得たときだけ（`proven: true`）。
//! - 時相の仕様は、先に最短の長さを決め（既存の `shorten`）、その長さのうえで目的を最小化する
//!   （長さが優先。長さを延ばせば原子が減るかどうかは見ない）。
//! - 目的の値は、求めた解（復元した `Instance`）から評価器で数え直し、回路の値と食い違えば内部エラーにする。

use super::*;
use crate::bitvec::{self, BitVec};
use crate::eval::Evaluator;
use crate::translate::TransError;

/// 目的の 1 項目の結果への書き出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinTerm {
    pub maximize: bool,
    /// `atoms`・`#Order` など元の書き方。
    pub text: String,
}

/// 最小化の結果（Round 26）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinimizedInfo {
    /// 目的（書いた順）。
    pub terms: Vec<MinTerm>,
    /// 見つけた解の、項目ごとの値。
    pub value: Vec<i64>,
    /// 最適と確かめられたか（すべての項目で、より良い解がないと UNSAT で確かめた。時間切れ・未定義なら `false`）。
    pub proven: bool,
    /// ソルバーを呼んだ回数（最初の解を探した 1 回、改善のたび、最後の UNSAT の確認を含む）。
    pub iterations: usize,
    /// 時間の上限で途中で止まったか。
    pub timed_out: bool,
}

/// 目的の 1 項目の回路。
struct Term {
    maximize: bool,
    bv: BitVec,
    /// 値が未定義（桁あふれ・0 での除算）になる条件。`atoms` は常に偽。
    ov: Gate,
}

/// 最小化の探索の結果。
pub(super) struct Searched<'m> {
    pub outcome: Outcome,
    /// 目的の項目の回路を足した翻訳（`--next` で、同じ最適値の別の解を探すのに使う。根は「最良以上」を課したもの）。
    pub ready: Option<Ready<'m>>,
}

impl<'m> Prepared<'m> {
    /// このコマンドの目的（`minimize`・`maximize`）。
    pub fn objective(&self) -> Option<&Objective> {
        self.objective.as_ref()
    }

    /// 目的の値を、解から評価器で数え直す（回路を使わない）。未定義（桁あふれなど）なら `Err`。
    ///
    /// `atoms` は、存在する原子（根の sig の置き場の原子のうち、どれかの状態に入っているもの。
    /// `one sig`・enum の専用の原子は数えない）。整数の式は状態 0 で評価する。
    pub fn objective_values(&self, solved: &Solved) -> Result<Vec<i64>, String> {
        let Some(obj) = &self.objective else {
            return Ok(Vec::new());
        };
        let bounds = self
            .bounds
            .as_ref()
            .ok_or_else(|| "スコープが決まっていません".to_string())?;
        let states: Vec<&Instance> = match &solved.trace {
            Some(t) => t.states.iter().collect(),
            None => vec![&solved.instance],
        };
        let uni = &bounds.universe;
        let mut out = Vec::new();
        for it in &obj.items {
            match &it.kind {
                ObjectiveKind::Atoms => {
                    let mut n = 0i64;
                    for a in 0..uni.root_of.len() {
                        if uni.dedicated_to[a].is_some() {
                            continue;
                        }
                        let root = uni.root_of[a].index();
                        if states.iter().any(|s| s.sig_members[root][a]) {
                            n += 1;
                        }
                    }
                    out.push(n);
                }
                ObjectiveKind::Int(e) => {
                    let mut ev = match &solved.trace {
                        Some(t) => Evaluator::for_trace(self.model, t),
                        None => Evaluator::new(self.model, &solved.instance),
                    };
                    ev.set_time(0);
                    for p in &solved.params {
                        ev.bind(p.var, p.value.clone());
                    }
                    let v = ev
                        .eval_int(e)
                        .map_err(|x| format!("目的 {} を評価できません: {x}", it.text))?;
                    if v.ov {
                        return Err(format!("目的 {} の値が未定義です", it.text));
                    }
                    out.push(v.v);
                }
            }
        }
        Ok(out)
    }

    fn min_info(
        &self,
        value: Vec<i64>,
        proven: bool,
        iterations: usize,
        timed_out: bool,
    ) -> MinimizedInfo {
        let terms = self
            .objective
            .iter()
            .flat_map(|o| o.items.iter())
            .map(|i| MinTerm {
                maximize: i.maximize,
                text: i.text.clone(),
            })
            .collect();
        MinimizedInfo {
            terms,
            value,
            proven,
            iterations,
            timed_out,
        }
    }

    /// 目的の項目を回路にする（`rm` の回路に足す）。
    fn objective_terms(
        &self,
        rm: &mut Ready<'m>,
        obj: &Objective,
    ) -> Result<Vec<Term>, TransError> {
        let mut terms = Vec::new();
        for it in &obj.items {
            match &it.kind {
                ObjectiveKind::Atoms => {
                    let uni = rm.tr.bounds.universe.clone();
                    let states = rm.tr.states();
                    let mut exist: Vec<Gate> = Vec::new();
                    for a in 0..uni.root_of.len() {
                        if uni.dedicated_to[a].is_some() {
                            continue;
                        }
                        let root = uni.root_of[a].index();
                        let per_state: Vec<Gate> = (0..states)
                            .map(|t| rm.tr.sig_mats[t][root].get(&[a]))
                            .collect();
                        let g = rm.tr.c.or(&per_state);
                        if g != Gate::FALSE {
                            exist.push(g);
                        }
                    }
                    // 個数が入る幅（符号ビットを足す）
                    let need = usize::BITS - exist.len().leading_zeros();
                    let w = (need as usize + 1).max(2);
                    let (bv, ov) = bitvec::count(&mut rm.tr.c, &exist, w);
                    terms.push(Term {
                        maximize: it.maximize,
                        bv,
                        ov,
                    });
                }
                ObjectiveKind::Int(e) => {
                    rm.tr.set_time(0);
                    let iv = rm.tr.int(e)?;
                    terms.push(Term {
                        maximize: it.maximize,
                        bv: iv.bv,
                        ov: iv.ov,
                    });
                }
            }
        }
        Ok(terms)
    }

    /// 通常の求解のあと、`first`（SAT）から目的を最小化する。`first` が SAT でないとき・翻訳できないときは `first` をそのまま返す。
    pub(super) fn minimize<B: SatBackend + Default>(
        &self,
        r: &Ready<'m>,
        first: Outcome,
    ) -> Searched<'m> {
        let (Some(obj), OutcomeKind::Sat(solved)) = (&self.objective, &first.kind) else {
            return Searched {
                outcome: first,
                ready: None,
            };
        };
        let (Some(bounds), Some(goal)) = (self.bounds.as_ref(), r.goal_opt()) else {
            return Searched {
                outcome: first,
                ready: None,
            };
        };
        // 最初の解と同じ長さで、順序の固定なしの翻訳に作り直す（目的の回路を足すので、自分で持つ）
        let steps = solved.trace.as_ref().map(|t| t.states.len()).or(r.steps);
        let Ok(mut rm) =
            translate_fixing(self.model, bounds, goal, steps, None, LoopMode::Free, false)
        else {
            return Searched {
                outcome: first,
                ready: None,
            };
        };
        let Ok(terms) = self.objective_terms(&mut rm, obj) else {
            return Searched {
                outcome: first,
                ready: None,
            };
        };
        // 最初の解の目的の値（評価器で数える）。未定義（桁あふれなど）でも、目的が定まる別の解があるかもしれない
        let first_vals = self.objective_values(solved).ok();

        let mut backend = B::default();
        let mut enc = CnfEncoder::new();
        enc.assert_true(&rm.tr.c, &mut backend, rm.root);
        // 目的が定まる解だけを調べる。ビットは先に変換して、ソルバーが値を持つようにする
        for t in &terms {
            enc.assert_true(&rm.tr.c, &mut backend, !t.ov);
            for &g in t.bv.bits() {
                enc.lit(&rm.tr.c, &mut backend, g);
            }
        }
        let mut iterations = 0usize;
        let mut timed_out = false;
        // 最初の求解（assumption なし）。ここで時間切れなら、最初の解を `proven: false` で返す
        iterations += 1;
        let mut best_vals: Vec<bool> = match backend.solve(&[]) {
            SatResult::Sat => self.model_vals(&rm, &enc, &backend),
            SatResult::Unsat => return self.undefined(first),
            SatResult::Unknown => {
                let mut o = first;
                // 最初の解の目的が未定義なら、値は空（定まらない）
                o.minimized =
                    Some(self.min_info(first_vals.unwrap_or_default(), false, iterations, true));
                return Searched {
                    outcome: o,
                    ready: None,
                };
            }
        };
        let mut cur: Vec<i64> = terms.iter().map(|t| bv_value(&best_vals, &t.bv)).collect();
        let w_of = |t: &Term| t.bv.width();
        // 項目ごとに、より良い解がなくなるまで改善する
        let mut stopped_at: Option<usize> = None;
        'items: for (k, t) in terms.iter().enumerate() {
            loop {
                let Some(c) = BitVec::constant(cur[k], w_of(t)) else {
                    break 'items;
                };
                let better = if t.maximize {
                    t.bv.gt(&mut rm.tr.c, &c)
                } else {
                    t.bv.lt(&mut rm.tr.c, &c)
                };
                if better == Gate::FALSE {
                    // 範囲の端（これ以上良い値がない）
                    break;
                }
                let lit = enc.lit(&rm.tr.c, &mut backend, better);
                iterations += 1;
                match backend.solve(&[lit]) {
                    SatResult::Sat => {
                        best_vals = self.model_vals(&rm, &enc, &backend);
                        let next: Vec<i64> =
                            terms.iter().map(|t| bv_value(&best_vals, &t.bv)).collect();
                        // 先の項目は、固定した値のまま（辞書式）。この項目は、いまの値より本当に良くなっているはず
                        // （そうでなければ比較の回路が壊れている。止まらなくなる前に、大きな声で失敗する）
                        let improved = (0..k).all(|j| next[j] == cur[j])
                            && next[k] != cur[k]
                            && ((next[k] < cur[k]) != t.maximize);
                        if !improved {
                            return Searched {
                                outcome: Outcome {
                                    kind: OutcomeKind::Internal(format!(
                                        "最小化の探索で、目的が改善していません（{cur:?} から {next:?}）"
                                    )),
                                    vars: backend.num_vars(),
                                    clauses: backend.num_clauses(),
                                    ..first
                                },
                                ready: None,
                            };
                        }
                        cur = next;
                    }
                    SatResult::Unsat => break,
                    SatResult::Unknown => {
                        timed_out = true;
                        stopped_at = Some(k);
                        break 'items;
                    }
                }
            }
            // この項目は最適と分かった。値に固定して、次の項目へ
            let Some(c) = BitVec::constant(cur[k], w_of(t)) else {
                break;
            };
            let eq = t.bv.eq(&mut rm.tr.c, &c);
            enc.assert_true(&rm.tr.c, &mut backend, eq);
        }
        let proven = !timed_out;

        // 最良の解を復元して、評価器で数え直した値と回路の値を突き合わせる
        let kind = self.finish_sat(&rm, &best_vals);
        let OutcomeKind::Sat(best) = &kind else {
            return Searched {
                outcome: Outcome {
                    kind,
                    vars: backend.num_vars(),
                    clauses: backend.num_clauses(),
                    ..first
                },
                ready: None,
            };
        };
        let counted = self.objective_values(best);
        let value = match counted {
            Ok(v) if v == cur => v,
            Ok(v) => {
                return Searched {
                    outcome: Outcome {
                        kind: OutcomeKind::Internal(format!(
                            "目的の値が、回路の値 {cur:?} と数え直した値 {v:?} で食い違います"
                        )),
                        vars: backend.num_vars(),
                        clauses: backend.num_clauses(),
                        ..first
                    },
                    ready: None,
                };
            }
            Err(e) => {
                return Searched {
                    outcome: Outcome {
                        kind: OutcomeKind::Internal(format!("目的の値を数え直せません: {e}")),
                        vars: backend.num_vars(),
                        clauses: backend.num_clauses(),
                        ..first
                    },
                    ready: None,
                };
            }
        };
        let info = self.min_info(value, proven, iterations, timed_out);

        // `--next` 用: 最適の値（時間切れなら止まった項目まで）以上の解だけを許す根
        let mut keep: Vec<Gate> = vec![rm.root];
        for (k, t) in terms.iter().enumerate() {
            keep.push(!t.ov);
            if stopped_at.is_some_and(|s| k > s) {
                break;
            }
            let Some(c) = BitVec::constant(cur[k], w_of(t)) else {
                break;
            };
            if stopped_at == Some(k) {
                let g = if t.maximize {
                    t.bv.ge(&mut rm.tr.c, &c)
                } else {
                    t.bv.le(&mut rm.tr.c, &c)
                };
                keep.push(g);
            } else {
                let g = t.bv.eq(&mut rm.tr.c, &c);
                keep.push(g);
            }
        }
        rm.root = rm.tr.c.and(&keep);

        Searched {
            outcome: Outcome {
                kind,
                vars: backend.num_vars(),
                clauses: backend.num_clauses(),
                core: None,
                cnfs: Vec::new(),
                circuits: Vec::new(),
                unbounded: None,
                minimized: Some(info),
            },
            ready: Some(rm),
        }
    }

    /// 目的が（桁あふれなどで）どのインスタンスでも定まらないとき: 最小化せずに最初の解を返す（`proven: false`）。
    fn undefined(&self, mut first: Outcome) -> Searched<'m> {
        first.minimized = Some(MinimizedInfo {
            terms: self.min_info(Vec::new(), false, 0, false).terms,
            value: Vec::new(),
            proven: false,
            iterations: 0,
            timed_out: false,
        });
        Searched {
            outcome: first,
            ready: None,
        }
    }

    fn model_vals<B: SatBackend>(
        &self,
        rm: &Ready<'m>,
        enc: &CnfEncoder,
        backend: &B,
    ) -> Vec<bool> {
        rm.tr.c.eval_all(&|id| {
            enc.input_lit(id)
                .and_then(|l| backend.value(l))
                .unwrap_or(false)
        })
    }
}

/// 回路の全ノードの値（`eval_all`）から、ビットベクタの値（2 の補数）を読む。
fn bv_value(vals: &[bool], bv: &BitVec) -> i64 {
    let w = bv.width();
    let mut x: i64 = 0;
    for (i, g) in bv.bits().iter().enumerate() {
        if vals[g.index()] ^ g.is_negated() {
            x |= 1 << i;
        }
    }
    if (x >> (w - 1)) & 1 == 1 {
        x -= 1 << w;
    }
    x
}

/// コマンド `index` の目的を、外から渡した文字列（`--minimize`・MCP の `minimize`）で決める（Round 26）。
///
/// `spec` は `atoms`・`Order, Item`・`#Order, maximize sum …`（先頭に `minimize`・`maximize` を書いてもよい）。
/// 向きを書かない項目は、`maximize` が `false` なら最小化。ソースに `minimize` が書いてあれば置き換える。
/// 返すのは、目的の式の変数を足した新しい `Model`（`commands[index].objective` を設定済み）。
/// 診断（位置は `spec` の中）は JSON で返す。`check deadlock`・`check inductive`・`unbounded steps` は E0365。
pub fn override_objective(
    model: &Model,
    file: &uso800_syntax::ast::File,
    source: &str,
    index: usize,
    spec: &str,
    maximize: bool,
) -> Result<Model, Vec<uso800_syntax::DiagnosticJson>> {
    use uso800_syntax::{Diagnostic, LineIndex, Span, codes};
    let li = LineIndex::new(spec);
    let to_json = |ds: &[Diagnostic]| -> Vec<uso800_syntax::DiagnosticJson> {
        ds.iter().map(|d| d.to_json(&li, "<minimize>")).collect()
    };
    let parsed = uso800_syntax::parse_objective_text(spec, maximize);
    let Some(items) = parsed.items else {
        return Err(to_json(&parsed.diagnostics));
    };
    let Some(cmd) = model.commands.get(index) else {
        return Err(to_json(&[Diagnostic::error(
            codes::UNEXPECTED_TOKEN,
            Span::new(0, spec.len()),
            "そのコマンドはありません",
            "no such command",
        )]));
    };
    let blocked = matches!(
        cmd.kind,
        CommandKind::Check(CheckTarget::Deadlock | CheckTarget::Inductive(_))
    ) || cmd.scope.unbounded_steps;
    if blocked {
        return Err(to_json(&[Diagnostic::error(
            codes::OBJ_COMMAND,
            Span::new(0, spec.len()),
            "`check deadlock`・`check inductive`・`unbounded steps` には最小化を付けられません（これらは探すインスタンスの形が違います）",
            "minimization cannot be used with `check deadlock`, `check inductive` or `unbounded steps`",
        )]));
    }
    let checked = crate::typeck::check_objective(file, source, &items, spec);
    let Some(obj) = checked.objective else {
        return Err(to_json(&checked.diagnostics));
    };
    let mut m = checked.model;
    m.commands[index].objective = Some(obj);
    Ok(m)
}
