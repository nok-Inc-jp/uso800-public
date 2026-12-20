//! 結果の大きさの上限と切り詰め（counterexample-json.md の 4 章）。
//!
//! 上限を超えたら、先頭から残して、省いた数を `omitted` に数える。省いた部分は `explain` で取れる。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 入力の `limits`。省いた項目は既定値。
#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema)]
pub struct LimitsArg {
    /// 載せる atom の数の上限。
    pub max_atoms: Option<usize>,
    /// 関係・値 1 つあたりの組の数の上限。
    pub max_tuples: Option<usize>,
    /// 載せる状態の数の上限（時相のトレース）。
    pub max_states: Option<usize>,
}

/// 決まった上限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub atoms: usize,
    pub tuples: usize,
    pub states: usize,
}

impl Limits {
    /// `check` の既定（MCP では小さめ）。
    pub const CHECK: Limits = Limits {
        atoms: 40,
        tuples: 40,
        states: 12,
    };
    /// `explain` と `eval` の既定（続きを取るので大きめ）。
    pub const EXPLAIN: Limits = Limits {
        atoms: 400,
        tuples: 400,
        states: 200,
    };

    /// 上限の最大（これより大きい指定は丸める）。
    pub const HARD_MAX: usize = 100_000;

    pub fn resolve(base: Limits, arg: Option<LimitsArg>) -> Limits {
        let a = arg.unwrap_or_default();
        let cap = |v: usize| v.min(Self::HARD_MAX);
        Limits {
            atoms: a.max_atoms.map_or(base.atoms, cap),
            tuples: a.max_tuples.map_or(base.tuples, cap),
            states: a.max_states.map_or(base.states, cap),
        }
    }
}

/// 省いた数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Omitted {
    pub atoms: usize,
    pub tuples: usize,
    pub states: usize,
}

impl Omitted {
    pub fn any(&self) -> bool {
        self.atoms + self.tuples + self.states > 0
    }

    pub fn add(&mut self, o: Omitted) {
        self.atoms += o.atoms;
        self.tuples += o.tuples;
        self.states += o.states;
    }
}

fn cut(v: &mut Value, max: usize) -> usize {
    match v {
        Value::Array(a) if a.len() > max => {
            let n = a.len() - max;
            a.truncate(max);
            n
        }
        _ => 0,
    }
}

/// `tuples` を持つ関係（`{ "tuples": [...] }`）の並びを切り詰める。
fn cut_relations(v: Option<&mut Value>, lim: &Limits, om: &mut Omitted) {
    if let Some(Value::Array(rels)) = v {
        for r in rels {
            if let Some(t) = r.get_mut("tuples") {
                om.tuples += cut(t, lim.tuples);
            }
        }
    }
}

/// 値（`ValueJson`: atom の配列か組の配列）を切り詰める。
fn cut_value(v: &mut Value, lim: &Limits, om: &mut Omitted) {
    om.tuples += cut(v, lim.tuples);
}

fn cut_values_of(obj: Option<&mut Value>, lim: &Limits, om: &mut Omitted) {
    if let Some(Value::Object(m)) = obj {
        for (_, v) in m.iter_mut() {
            cut_value(v, lim, om);
        }
    }
}

fn cut_action(a: Option<&mut Value>, lim: &Limits, om: &mut Omitted) {
    if let Some(a) = a {
        cut_values_of(a.get_mut("args"), lim, om);
    }
}

/// 結果 JSON（`ResultJson` を `Value` にしたもの）の `result` を切り詰める。省いた数を返す。
pub fn truncate_result(json: &mut Value, lim: &Limits) -> Omitted {
    let mut om = Omitted::default();
    let Some(result) = json.get_mut("result") else {
        return om;
    };
    if let Some(inst) = result.get_mut("instance") {
        if let Some(a) = inst.get_mut("atoms") {
            om.atoms += cut(a, lim.atoms);
        }
        cut_relations(inst.get_mut("relations"), lim, &mut om);
        if let Some(Value::Array(sk)) = inst.get_mut("skolems") {
            for s in sk {
                if let Some(v) = s.get_mut("value") {
                    cut_value(v, lim, &mut om);
                }
            }
        }
    }
    if let Some(tr) = result.get_mut("trace") {
        if let Some(st) = tr.get_mut("static") {
            if let Some(a) = st.get_mut("atoms") {
                om.atoms += cut(a, lim.atoms);
            }
            cut_relations(st.get_mut("relations"), lim, &mut om);
        }
        if let Some(states) = tr.get_mut("states") {
            om.states += cut(states, lim.states);
            if let Value::Array(states) = states {
                for s in states {
                    cut_relations(s.get_mut("relations"), lim, &mut om);
                    cut_action(s.get_mut("action"), lim, &mut om);
                    if let Some(Value::Array(chs)) = s.get_mut("changes") {
                        for c in chs {
                            for k in ["removed", "added"] {
                                if let Some(t) = c.get_mut(k) {
                                    om.tuples += cut(t, lim.tuples);
                                }
                            }
                        }
                    }
                }
            }
        }
        cut_action(tr.get_mut("loop_action"), lim, &mut om);
        if let Some(Value::Array(sk)) = tr.get_mut("skolems") {
            for s in sk {
                if let Some(v) = s.get_mut("value") {
                    cut_value(v, lim, &mut om);
                }
            }
        }
    }
    if let Some(v) = result.get_mut("violation") {
        cut_values_of(v.get_mut("witness"), lim, &mut om);
    }
    om
}
