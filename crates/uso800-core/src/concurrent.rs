//! 並行・分散の実装のログ（Round 14。`docs/spec/conformance.md` 9 章）。
//!
//! プロセスやノードごとに出るログ（ノードごとの出来事の列。全体の順序は分からない）を、
//! 「各ノードの順序と、分かっている前後関係（`after`）を守る全順序（線形化）のうち、仕様で許されるものがあるか」で調べる。
//! TLA+ のトレース検証や、線形化可能性の検査（Wing と Gong の方式）と同じ考え方。
//!
//! 意味: 並べ方を決めると、出来事を順に並べた**ふつうのログ**（状態 0 = `init` のスナップショット、状態 `i` = `i` 番目の出来事のあとに
//! 観測した値、`actions[i-1]` = その出来事の action）になる。観測していない値は `null`（未知）。
//! そのログが今の `uso800 trace` で `conforms` になる並べ方が 1 つでもあれば `conforms`。
//!
//! 探し方: 並べ方を深さ優先で作り、前半ができるたびに今の仕組み（`check_log_with`。未知がなければ評価器、
//! あれば SAT で未知を埋める）で調べて、通らない前半は捨てる。
//! 前半の判定が「あとを足しても直らない」（単調）のは、`init`・`invariant` が「いまの状態だけ」を見るとき
//! （`'`・`always` などを含まないとき）。そうでない仕様では枝刈りをせず、並べ終えたものだけを調べる。
//! 観測がすべて揃っている（未知がない）ときは、「各ノードでどこまで消化したか」と「最後の出来事」が同じ前半を
//! 覚えておいて、重複を避ける。未知があるときは、未知の値が過去の並べ方に依存するので覚えない（枝刈りだけ）。
//! 出来事の数と、前半の検査の回数に上限を設ける（超えたら `resource_limit`）。

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::Serialize;
use serde_json::{Map, Value};
use uso800_sat::SatBackend;
use uso800_syntax::{Diagnostic, Severity};

use crate::conformance::{
    ConformStatus, DivergenceJson, E_LOG_ACTIONS, E_LOG_LIMIT, E_LOG_SYNTAX, LogError, META_KEYS,
    NotCheckedJson, StateKey, TraceCheckJson, check_log_opts, field_key, field_varying, lookup_key,
    outer_result, plain_diag, sig_key, sig_varying, warnings_json,
};
use crate::model::{FactKind, Model};
use crate::result::{BoundsJson, OrderedMap, SourceInfo};

/// 前後関係の誤り（知らない出来事・自分自身への参照・循環）。
pub const E_LOG_ORDER: &str = "E0707";

/// 出来事の数の上限（既定）。
pub const DEFAULT_MAX_EVENTS: usize = 100;
/// 前半の検査の回数の上限（既定）。
pub const DEFAULT_MAX_SEARCH: usize = 20_000;

/// 並べ方の探索の上限。
#[derive(Clone, Debug)]
pub struct MergeOptions {
    /// 出来事の数の上限（超えると `invalid_log`、E0706）。
    pub max_events: usize,
    /// 前半の検査の回数の上限（超えると `resource_limit`、E0901）。
    pub max_search: usize,
    /// 部分ログ（`null`・`unobserved`）の埋め方を、最大この個数まで列挙する（`uso800 trace --next M`。0 は列挙しない = これまでと同じ。
    /// Round 25。`docs/spec/conformance.md` 8.9）。未知のないログ・`nodes` のログでは効かない。
    pub completions: usize,
    /// 1 つの遷移で試す引数の組の数の上限（超えると `resource_limit`、E0903。`uso800 trace --max-assignments N`。
    /// Round 117。`docs/spec/conformance.md` 3 章）。`nodes` のログでは、並べ方の探索が使う検査にも同じ上限がかかる。
    pub max_assignments: usize,
}

impl Default for MergeOptions {
    fn default() -> Self {
        MergeOptions {
            max_events: DEFAULT_MAX_EVENTS,
            max_search: DEFAULT_MAX_SEARCH,
            completions: 0,
            max_assignments: crate::conformance::DEFAULT_MAX_ASSIGNMENTS,
        }
    }
}

/// ログが並行・分散の形（`nodes` を持つ）か。
pub fn is_concurrent(log: &Value) -> bool {
    log.as_object().is_some_and(|m| m.contains_key("nodes"))
}

// ---- 結果 JSON ----

#[derive(Clone, Debug, Serialize)]
pub struct PrefixJson {
    /// 並べられた出来事の数。
    pub length: usize,
    /// 並べ方（出来事の id。`i` 番目の出来事は、並べたログの状態 `i + 1`。状態 0 は `init`）。
    pub order: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlockedJson {
    /// 出来事の id（`ノード#番号`）。
    pub event: String,
    pub node: String,
    /// `cannot_place`（いま置けるのに、置くと仕様に合わない）・`waiting`（前後関係の上で、先に置くべき出来事がまだ）。
    pub status: &'static str,
    /// `waiting` のとき、先に置くべき出来事（まだ置かれていないもの）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waiting_for: Vec<String>,
    /// `cannot_place` のとき、その出来事を前半のすぐあとに置いたときのずれ（`state` は並べたログの状態の番号）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub divergence: Option<DivergenceJson>,
    pub message: String,
    pub message_en: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MergeLimitsJson {
    pub max_events: usize,
    pub max_search: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct MergeJson {
    /// ノードごとの出来事の数。
    pub nodes: OrderedMap<usize>,
    pub events: usize,
    /// ノードの順序から来る前後関係の数。
    pub node_order_edges: usize,
    /// `after` で与えられた前後関係の数。
    pub after_edges: usize,
    /// 前半ごとに調べて枝を刈ったか（`init`・`invariant` が時相を含むときは `false`）。
    pub pruning: bool,
    /// 同じ状況（各ノードの消化と最後の出来事）を覚えて重複を避けたか（観測がすべて揃っているときだけ）。
    pub memo: bool,
    /// 前半の検査の回数。
    pub searched: usize,
    /// 覚えていた状況に当たって飛ばした回数。
    pub memo_hits: usize,
    pub limits: MergeLimitsJson,
    /// 探索が上限で打ち切られたか（`true` なら `diverges` ではなく `resource_limit`）。
    pub limit_hit: bool,
    /// `conforms` のとき、見つけた並べ方（出来事の id）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// `conforms` のとき、その並べ方で作ったふつうのログ（`trace` にそのまま渡せる。観測していない値は `null`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged_log: Option<Value>,
    /// `diverges` / `resource_limit` で、いちばん長く並べられた前半。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_prefix: Option<PrefixJson>,
    /// 前半から先で、残りの出来事がなぜ置けないか。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<BlockedJson>,
    /// 枝刈りをしないとき（時相の `init`・`invariant`）の `diverges` で、例として調べた並べ方。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example_order: Option<Vec<String>>,
    pub message: String,
    pub message_en: String,
}

// ---- 読む ----

struct Event {
    id: String,
    node: usize,
    index: usize,
    /// `actions` に入れる値（`null`、または `{name, args}`）。
    action: Value,
    /// 出来事のあとに観測した状態。`None` は観測なし（すべて未知）。
    state: Option<Value>,
    /// 他のノードの出来事への前後関係（ノード番号, ノード内の添字）。
    after: Vec<(usize, usize)>,
}

struct Concurrent {
    /// `sigs`・`static`・`bits`・`unobserved`・メタ情報（並べたログにそのまま写す）。
    base: Map<String, Value>,
    init: Option<Value>,
    node_names: Vec<String>,
    /// ノードごとの出来事（`events` の添字）。
    node_events: Vec<Vec<usize>>,
    events: Vec<Event>,
    node_order_edges: usize,
    after_edges: usize,
}

fn err(code: &'static str, path: &str, ja: String, en: String) -> LogError {
    LogError {
        code,
        path: path.to_string(),
        ja,
        en,
    }
}

fn parse(log: &Value, opts: &MergeOptions) -> Result<Concurrent, Vec<LogError>> {
    let mut errs: Vec<LogError> = Vec::new();
    let Some(top) = log.as_object() else {
        return Err(vec![err(
            E_LOG_SYNTAX,
            "$",
            "ログは JSON のオブジェクトでなければなりません".into(),
            "the log must be a JSON object".into(),
        )]);
    };
    let mut base = Map::new();
    let mut init = None;
    for (k, v) in top {
        match k.as_str() {
            "sigs" | "static" | "bits" | "unobserved" => {
                base.insert(k.clone(), v.clone());
            }
            "init" => {
                if v.is_object() {
                    init = Some(v.clone());
                } else {
                    errs.push(err(
                        E_LOG_SYNTAX,
                        "init",
                        "init は最初の状態（オブジェクト）でなければなりません".into(),
                        "`init` must be a state object".into(),
                    ));
                }
            }
            "nodes" => {}
            "states" | "actions" => errs.push(err(
                E_LOG_SYNTAX,
                k,
                format!(
                    "`nodes` のあるログに `{k}` は書けません（出来事は各ノードの配列に書きます）"
                ),
                format!("`{k}` cannot be used together with `nodes`"),
            )),
            s if META_KEYS.contains(&s) => {}
            _ => errs.push(err(
                E_LOG_SYNTAX,
                k,
                format!("知らないキー「{k}」です（sigs・static・init・nodes・bits・unobserved）"),
                format!("unknown key `{k}` (sigs, static, init, nodes, bits, unobserved)"),
            )),
        }
    }
    let mut node_names: Vec<String> = Vec::new();
    let mut node_events: Vec<Vec<usize>> = Vec::new();
    let mut events: Vec<Event> = Vec::new();
    // 出来事の id → (ノード, 添字)
    let mut ids: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut raw_after: Vec<(usize, String, String)> = Vec::new(); // (event, path, id)
    match top.get("nodes") {
        Some(Value::Object(nodes)) => {
            for (name, evs) in nodes {
                let ni = node_names.len();
                node_names.push(name.clone());
                node_events.push(Vec::new());
                let Some(arr) = evs.as_array() else {
                    errs.push(err(
                        E_LOG_SYNTAX,
                        &format!("nodes.{name}"),
                        "ノードの出来事は配列でなければなりません".into(),
                        "a node's events must be an array".into(),
                    ));
                    continue;
                };
                for (k, ev) in arr.iter().enumerate() {
                    let path = format!("nodes.{name}[{k}]");
                    let ei = events.len();
                    let id = format!("{name}#{}", k + 1);
                    ids.insert(id.clone(), (ni, k));
                    node_events[ni].push(ei);
                    let mut action = Value::Null;
                    let mut state = None;
                    let Some(m) = ev.as_object() else {
                        errs.push(err(
                            E_LOG_SYNTAX,
                            &path,
                            "出来事はオブジェクトでなければなりません".into(),
                            "an event must be an object".into(),
                        ));
                        events.push(Event {
                            id,
                            node: ni,
                            index: k,
                            action,
                            state,
                            after: Vec::new(),
                        });
                        continue;
                    };
                    let mut act_name: Option<&Value> = None;
                    let mut act_args: Option<&Value> = None;
                    for (key, v) in m {
                        match key.as_str() {
                            "name" => match v {
                                Value::Null => {}
                                Value::String(_) => act_name = Some(v),
                                _ => errs.push(err(
                                    E_LOG_SYNTAX,
                                    &format!("{path}.name"),
                                    "name は action の名前（文字列）でなければなりません".into(),
                                    "`name` must be an action name (string)".into(),
                                )),
                            },
                            "args" => match v {
                                Value::Null => {}
                                Value::Object(_) => act_args = Some(v),
                                _ => errs.push(err(
                                    E_LOG_ACTIONS,
                                    &format!("{path}.args"),
                                    "args は引数名 → atom のオブジェクトでなければなりません"
                                        .into(),
                                    "`args` must be an object (argument name -> atom)".into(),
                                )),
                            },
                            "state" => match v {
                                Value::Object(_) => state = Some(v.clone()),
                                Value::Null => {}
                                _ => errs.push(err(
                                    E_LOG_SYNTAX,
                                    &format!("{path}.state"),
                                    "state は観測した状態（オブジェクト）でなければなりません"
                                        .into(),
                                    "`state` must be a state object".into(),
                                )),
                            },
                            "after" => match v {
                                Value::Array(xs) => {
                                    for (j, x) in xs.iter().enumerate() {
                                        let p = format!("{path}.after[{j}]");
                                        match x.as_str() {
                                            Some(s) => raw_after.push((ei, p, s.to_string())),
                                            None => errs.push(err(
                                                E_LOG_SYNTAX,
                                                &p,
                                                "after の要素は出来事の id（\"ノード#番号\"）でなければなりません".into(),
                                                "`after` items must be event ids (\"node#k\")".into(),
                                            )),
                                        }
                                    }
                                }
                                Value::Null => {}
                                _ => errs.push(err(
                                    E_LOG_SYNTAX,
                                    &format!("{path}.after"),
                                    "after は出来事の id の配列でなければなりません".into(),
                                    "`after` must be an array of event ids".into(),
                                )),
                            },
                            "comment" | "description" => {}
                            _ => errs.push(err(
                                E_LOG_SYNTAX,
                                &format!("{path}.{key}"),
                                format!(
                                    "出来事の知らないキー「{key}」です（name・args・state・after）"
                                ),
                                format!("unknown event key `{key}` (name, args, state, after)"),
                            )),
                        }
                    }
                    if let Some(n) = act_name {
                        let mut a = Map::new();
                        a.insert("name".into(), n.clone());
                        if let Some(args) = act_args {
                            a.insert("args".into(), args.clone());
                        }
                        action = Value::Object(a);
                    } else if act_args.is_some() {
                        errs.push(err(
                            E_LOG_ACTIONS,
                            &format!("{path}.args"),
                            "args は name（action の名前）といっしょに書いてください".into(),
                            "`args` needs `name`".into(),
                        ));
                    }
                    events.push(Event {
                        id,
                        node: ni,
                        index: k,
                        action,
                        state,
                        after: Vec::new(),
                    });
                }
            }
        }
        Some(_) => errs.push(err(
            E_LOG_SYNTAX,
            "nodes",
            "nodes はノード名 → 出来事の配列のオブジェクトでなければなりません".into(),
            "`nodes` must be an object (node name -> array of events)".into(),
        )),
        None => {}
    }
    if events.len() > opts.max_events {
        errs.push(err(
            E_LOG_LIMIT,
            "nodes",
            format!(
                "出来事が多すぎます（{} 個。上限 {}）",
                events.len(),
                opts.max_events
            ),
            format!(
                "too many events ({}; limit {})",
                events.len(),
                opts.max_events
            ),
        ));
        return Err(errs);
    }
    // 前後関係
    let mut after_edges = 0;
    for (ei, path, id) in raw_after {
        match ids.get(&id) {
            None => errs.push(err(
                E_LOG_ORDER,
                &path,
                format!("after の「{id}」という出来事はありません（id は \"ノード#番号\"。番号は 1 から）"),
                format!("`after` refers to unknown event `{id}` (ids are \"node#k\", k from 1)"),
            )),
            Some(&(n, k)) => {
                if events[ei].node == n && events[ei].index == k {
                    errs.push(err(
                        E_LOG_ORDER,
                        &path,
                        format!("出来事 {} が自分自身の after に書かれています", events[ei].id),
                        format!("event {} lists itself in `after`", events[ei].id),
                    ));
                } else {
                    events[ei].after.push((n, k));
                    after_edges += 1;
                }
            }
        }
    }
    let node_order_edges = node_events.iter().map(|v| v.len().saturating_sub(1)).sum();
    let c = Concurrent {
        base,
        init,
        node_names,
        node_events,
        events,
        node_order_edges,
        after_edges,
    };
    if errs.is_empty()
        && let Some(cycle) = c.cycle()
    {
        let list = cycle.join("・");
        errs.push(err(
            E_LOG_ORDER,
            "nodes",
            format!("前後関係に循環があります（{list} は、どの順にも並べられません）"),
            format!("the happens-before relation has a cycle ({list} cannot be ordered)"),
        ));
    }
    if errs.is_empty() { Ok(c) } else { Err(errs) }
}

impl Concurrent {
    fn event_at(&self, node: usize, k: usize) -> usize {
        self.node_events[node][k]
    }

    /// 前後関係の循環（ノードの順序と `after`）。あれば、並べられない出来事の id。
    fn cycle(&self) -> Option<Vec<String>> {
        let n = self.events.len();
        let mut indeg = vec![0usize; n];
        let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (ei, e) in self.events.iter().enumerate() {
            if e.index > 0 {
                let p = self.event_at(e.node, e.index - 1);
                succ[p].push(ei);
                indeg[ei] += 1;
            }
            for &(m, k) in &e.after {
                let p = self.event_at(m, k);
                succ[p].push(ei);
                indeg[ei] += 1;
            }
        }
        let mut stack: Vec<usize> = (0..n).filter(|&i| indeg[i] == 0).collect();
        let mut done = 0;
        while let Some(i) = stack.pop() {
            done += 1;
            for &s in &succ[i] {
                indeg[s] -= 1;
                if indeg[s] == 0 {
                    stack.push(s);
                }
            }
        }
        if done == n {
            None
        } else {
            Some(
                (0..n)
                    .filter(|&i| indeg[i] > 0)
                    .map(|i| self.events[i].id.clone())
                    .collect(),
            )
        }
    }

    /// いま置ける出来事（各ノードの次の出来事で、`after` がすべて置かれているもの）。
    fn enabled(&self, consumed: &[usize]) -> Vec<usize> {
        let mut out = Vec::new();
        for (ni, evs) in self.node_events.iter().enumerate() {
            if consumed[ni] >= evs.len() {
                continue;
            }
            let e = evs[consumed[ni]];
            if self.events[e].after.iter().all(|&(m, k)| consumed[m] > k) {
                out.push(e);
            }
        }
        out
    }

    /// まだ置かれていない先行の出来事（`after` のもの。ノード内の前の出来事は、次の出来事しか見ないので入らない）。
    fn waiting_for(&self, e: usize, consumed: &[usize]) -> Vec<String> {
        let ev = &self.events[e];
        let mut out = Vec::new();
        if ev.index > consumed[ev.node] {
            for k in consumed[ev.node]..ev.index {
                out.push(self.events[self.event_at(ev.node, k)].id.clone());
            }
        }
        for &(m, k) in &ev.after {
            if consumed[m] <= k {
                out.push(self.events[self.event_at(m, k)].id.clone());
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// 観測がすべて揃っているか（`null`・`unobserved`・観測なしの出来事がない）。
    fn fully_observed(&self) -> bool {
        let nulls = |v: &Value| {
            v.as_object()
                .is_some_and(|m| m.values().any(Value::is_null))
        };
        if self
            .base
            .get("unobserved")
            .is_some_and(|u| u.as_array().is_none_or(|a| !a.is_empty()))
        {
            return false;
        }
        if self.base.get("static").is_some_and(nulls) {
            return false;
        }
        match &self.init {
            Some(i) if !nulls(i) => {}
            _ => return false,
        }
        self.events
            .iter()
            .all(|e| e.state.as_ref().is_some_and(|s| !nulls(s)))
    }
}

/// 全部が未知の状態（`unobserved` に書かれたものを除く）。
fn unknown_state(model: &Model, hidden: &HashSet<(bool, usize)>) -> Value {
    let mut m = Map::new();
    for (i, _) in model.sigs.iter().enumerate() {
        let s = crate::model::SigId(i as u32);
        if sig_varying(model, s) && !hidden.contains(&(true, i)) {
            m.insert(sig_key(model, s), Value::Null);
        }
    }
    for (i, fd) in model.fields.iter().enumerate() {
        if field_varying(model, fd) && !hidden.contains(&(false, i)) {
            m.insert(
                field_key(model, crate::model::FieldId(i as u32)),
                Value::Null,
            );
        }
    }
    Value::Object(m)
}

// ---- 並べたログ ----

struct Builder<'a> {
    model: &'a Model,
    c: &'a Concurrent,
    unknown: Value,
}

impl<'a> Builder<'a> {
    fn new(model: &'a Model, c: &'a Concurrent) -> Builder<'a> {
        let mut hidden: HashSet<(bool, usize)> = HashSet::new();
        if let Some(Value::Array(xs)) = c.base.get("unobserved") {
            for x in xs.iter().filter_map(Value::as_str) {
                match lookup_key(model, x, "unobserved", true) {
                    Ok(StateKey::Sig(s)) => {
                        hidden.insert((true, s.index()));
                    }
                    Ok(StateKey::Field(f)) => {
                        hidden.insert((false, f.index()));
                    }
                    Err(_) => {}
                }
            }
        }
        Builder {
            model,
            c,
            unknown: unknown_state(model, &hidden),
        }
    }

    /// 出来事の順（`events` の添字）から、ふつうのログを作る。
    fn log(&self, order: &[usize]) -> Value {
        let mut m = self.c.base.clone();
        let mut states = vec![self.c.init.clone().unwrap_or_else(|| self.unknown.clone())];
        let mut actions = Vec::new();
        for &e in order {
            let ev = &self.c.events[e];
            states.push(ev.state.clone().unwrap_or_else(|| self.unknown.clone()));
            actions.push(ev.action.clone());
        }
        m.insert("states".into(), Value::Array(states));
        // 仕様に action がなければ、遷移の説明はいらない
        if !self.model.actions.is_empty() || actions.iter().any(|a| !a.is_null()) {
            m.insert("actions".into(), Value::Array(actions));
        }
        Value::Object(m)
    }

    fn ids(&self, order: &[usize]) -> Vec<String> {
        order.iter().map(|&e| self.c.events[e].id.clone()).collect()
    }
}

// ---- 探索 ----

enum Stop {
    /// 前半の検査の回数が上限に達した。
    Limit,
    /// 前半の検査が `conforms`・`diverges` 以外になった（ログの誤り・未対応・内部エラー）。
    Abort(Box<TraceCheckJson>),
}

struct Searcher<'a, 'b, B> {
    model: &'a Model,
    src: &'a SourceInfo<'b>,
    warnings: &'a [Diagnostic],
    log_file: &'a str,
    opts: &'a MergeOptions,
    c: &'a Concurrent,
    b: Builder<'a>,
    prune: bool,
    memo: bool,
    searched: usize,
    memo_hits: usize,
    used_sat: bool,
    failed: HashSet<(Vec<usize>, usize)>,
    best: Option<(Vec<usize>, TraceCheckJson)>,
    example: Option<(Vec<usize>, TraceCheckJson)>,
    _b: std::marker::PhantomData<B>,
}

impl<B: SatBackend + Default> Searcher<'_, '_, B> {
    fn mk(&self, limit_hit: bool, message: String, message_en: String) -> MergeJson {
        let c = self.c;
        MergeJson {
            nodes: OrderedMap(
                c.node_names
                    .iter()
                    .zip(&c.node_events)
                    .map(|(n, v)| (n.clone(), v.len()))
                    .collect(),
            ),
            events: c.events.len(),
            node_order_edges: c.node_order_edges,
            after_edges: c.after_edges,
            pruning: self.prune,
            memo: self.memo,
            searched: self.searched,
            memo_hits: self.memo_hits,
            limits: MergeLimitsJson {
                max_events: self.opts.max_events,
                max_search: self.opts.max_search,
            },
            limit_hit,
            order: None,
            merged_log: None,
            best_prefix: None,
            blocked: Vec::new(),
            example_order: None,
            message,
            message_en,
        }
    }

    fn finish(&self, mut r: TraceCheckJson, merge: MergeJson) -> TraceCheckJson {
        if self.used_sat && r.tool.solver == "none" {
            r.tool.solver = "batsat".to_string();
        }
        if let Some(res) = r.result.as_mut() {
            res.merge = Some(merge);
            res.not_checked.push(NotCheckedJson {
                code: "interleaving",
                message: "並べ方は、各ノードの順序と after を守るものだけを探しました（ログに書かれていない前後関係は想定しません）。探索は上限（出来事の数・前半の検査の回数）のスコープです".to_string(),
                message_en: "only orderings that respect each node's order and `after` were searched; the search is bounded by the event and search limits".to_string(),
            });
        }
        r
    }

    fn run(&mut self, order: &[usize]) -> TraceCheckJson {
        self.searched += 1;
        let r = check_log_opts::<B>(
            self.model,
            self.src,
            self.warnings,
            self.log_file,
            &self.b.log(order),
            &prefix_options(self.opts),
        );
        if r.tool.solver != "none" {
            self.used_sat = true;
        }
        r
    }

    fn dfs(
        &mut self,
        order: &mut Vec<usize>,
        consumed: &mut Vec<usize>,
    ) -> Result<Option<TraceCheckJson>, Stop> {
        let total = self.c.events.len();
        for e in self.c.enabled(consumed) {
            let node = self.c.events[e].node;
            order.push(e);
            consumed[node] += 1;
            let key = (consumed.clone(), e);
            if self.memo && self.failed.contains(&key) {
                self.memo_hits += 1;
                order.pop();
                consumed[node] -= 1;
                continue;
            }
            let leaf = order.len() == total;
            let mut passed = true;
            let mut res = None;
            if self.prune || leaf {
                if self.searched >= self.opts.max_search {
                    return Err(Stop::Limit);
                }
                let r = self.run(order);
                match r.status {
                    ConformStatus::Conforms => {
                        if self.prune
                            && self
                                .best
                                .as_ref()
                                .is_none_or(|(o, _)| order.len() > o.len())
                        {
                            self.best = Some((order.clone(), r.clone()));
                        }
                        res = Some(r);
                    }
                    ConformStatus::Diverges => {
                        passed = false;
                        if !self.prune && self.example.is_none() {
                            self.example = Some((order.clone(), r));
                        }
                    }
                    _ => return Err(Stop::Abort(Box::new(r))),
                }
            }
            if passed {
                if leaf {
                    return Ok(res);
                }
                if let Some(found) = self.dfs(order, consumed)? {
                    return Ok(Some(found));
                }
            }
            order.pop();
            consumed[node] -= 1;
            if self.memo {
                self.failed.insert(key);
            }
        }
        Ok(None)
    }
}

/// 前半の検査に渡す設定（引数の組の上限だけ引き継ぐ。Round 117）。
fn prefix_options(opts: &MergeOptions) -> MergeOptions {
    MergeOptions {
        max_assignments: opts.max_assignments,
        ..MergeOptions::default()
    }
}

/// 時相の `init`・`invariant`（`'`・`always` などを含む）がなく、前半の判定が単調か。
fn prefix_monotone(model: &Model) -> bool {
    model.facts.iter().all(|f| {
        matches!(f.kind, FactKind::Init | FactKind::Invariant(_))
            && model.is_current_state_only(&f.body)
    })
}

/// 並行・分散のログ（`nodes`）を検査する。
pub fn check_concurrent_with<B: SatBackend + Default>(
    model: &Model,
    src: &SourceInfo<'_>,
    warnings: &[Diagnostic],
    log_file: &str,
    log: &Value,
    opts: &MergeOptions,
) -> TraceCheckJson {
    let invalid = |es: Vec<LogError>| {
        let mut d = warnings_json(src, warnings);
        d.extend(es.iter().map(|e| e.to_diag(log_file)));
        outer_result(
            src,
            "none",
            ConformStatus::InvalidLog,
            empty_bounds(None),
            d,
            None,
        )
    };
    let c = match parse(log, opts) {
        Ok(c) => c,
        Err(es) => return invalid(es),
    };
    let total = c.events.len();
    let b = Builder::new(model, &c);
    let prune = prefix_monotone(model);
    let memo = prune && c.fully_observed();
    let mut s = Searcher::<B> {
        model,
        src,
        warnings,
        log_file,
        opts,
        c: &c,
        b,
        prune,
        memo,
        searched: 0,
        memo_hits: 0,
        used_sat: false,
        failed: HashSet::new(),
        best: None,
        example: None,
        _b: std::marker::PhantomData,
    };
    // 出来事のない（または最初の状態だけの）ログ
    let first = s.run(&[]);
    s.searched = 0; // 最初の状態の検査は数えない（出来事の並べ方の検査だけ数える）
    match first.status {
        ConformStatus::Conforms => {}
        ConformStatus::Diverges => {
            let mut m = s.mk(
                false,
                "最初の状態（init のスナップショット）が仕様に合いません。出来事は 1 つも並べられません".to_string(),
                "the initial state (the `init` snapshot) does not satisfy the spec; no event can be placed".to_string(),
            );
            m.best_prefix = None;
            return s.finish(first, m);
        }
        _ => return first,
    }
    if total == 0 {
        let mut m = s.mk(
            false,
            "出来事がないので、最初の状態だけを調べました".to_string(),
            "there are no events; only the initial state was checked".to_string(),
        );
        m.order = Some(Vec::new());
        m.merged_log = Some(s.b.log(&[]));
        return s.finish(first, m);
    }
    let mut order: Vec<usize> = Vec::new();
    let mut consumed = vec![0usize; c.node_names.len()];
    if s.prune {
        s.best = Some((Vec::new(), first.clone()));
    }
    match s.dfs(&mut order, &mut consumed) {
        Ok(Some(found)) => {
            let ids = s.b.ids(&order);
            let mut m = s.mk(
                false,
                format!(
                    "各ノードの順序と前後関係を守る並べ方で、仕様で許されるものが見つかりました（出来事 {total} 個・前半の検査 {} 回）",
                    s.searched
                ),
                format!(
                    "found an ordering that respects each node's order and `after` and is allowed by the spec ({total} events, {} prefix checks)",
                    s.searched
                ),
            );
            m.order = Some(ids);
            m.merged_log = Some(s.b.log(&order));
            s.finish(found, m)
        }
        Ok(None) => diverged(&s, &c),
        Err(Stop::Abort(r)) => *r,
        Err(Stop::Limit) => {
            let (bo, br) = s.best.clone().unwrap_or((Vec::new(), first.clone()));
            let mut m = s.mk(
                true,
                format!(
                    "探索の上限（前半の検査 {} 回）に達しました。仕様で許される並べ方があるか、ないかは、決着がついていません（いちばん長く並べられたのは {} 個）",
                    opts.max_search,
                    bo.len()
                ),
                format!(
                    "the search limit ({} prefix checks) was reached; whether an allowed ordering exists is undecided (the longest placed prefix has {} events)",
                    opts.max_search,
                    bo.len()
                ),
            );
            if s.prune {
                m.best_prefix = Some(PrefixJson {
                    length: bo.len(),
                    order: s.b.ids(&bo),
                });
            }
            let mut r = br;
            r.status = ConformStatus::ResourceLimit;
            let mut d = plain_diag(
                src,
                "E0901",
                format!(
                    "並べ方の探索が上限（前半の検査 {} 回）に達しました。--max-search を増やすか、ログを短くしてください",
                    opts.max_search
                ),
            );
            d.message_en = format!(
                "the ordering search reached its limit ({} prefix checks); raise `max_search` or shorten the log",
                opts.max_search
            );
            d.severity = Severity::Error;
            r.diagnostics.push(d);
            s.finish(r, m)
        }
    }
}

fn empty_bounds(steps: Option<i64>) -> BoundsJson {
    BoundsJson {
        scopes: OrderedMap(Vec::new()),
        exact: Vec::new(),
        steps,
        bits: crate::bounds::DEFAULT_BITS as i64,
        seq: None,
        complete: false,
        steps_unbounded: false,
        fairness: Vec::new(),
        inst: None,
    }
}

/// 探索がすべての並べ方を調べ終えて、合うものがなかったとき。
fn diverged<B: SatBackend + Default>(s: &Searcher<'_, '_, B>, c: &Concurrent) -> TraceCheckJson {
    let total = c.events.len();
    if !s.prune {
        // 枝刈りをしない仕様: 最初に並べ終えた並べ方のずれを例として出す
        let (eo, er) = s.example.clone().expect("並べ終えたものが 1 つはある");
        let mut m = s.mk(
            false,
            format!(
                "並べ方をすべて調べましたが（{} 通りの検査）、仕様で許されるものはありません。init か invariant が時相を含むので、前半だけでは判定できません（並べ終えたものを調べました）。例として最初に調べた並べ方のずれを示します",
                s.searched
            ),
            format!(
                "every ordering was checked ({} full checks) and none is allowed; because `init`/`invariant` use temporal operators, prefixes cannot be judged, so only complete orderings were checked; the first one checked is shown as an example",
                s.searched
            ),
        );
        m.example_order = Some(s.b.ids(&eo));
        return s.finish(er, m);
    }
    let (bo, br) = s.best.clone().expect("最初の状態は通っている");
    let mut consumed = vec![0usize; c.node_names.len()];
    for &e in &bo {
        consumed[c.events[e].node] += 1;
    }
    let placed: BTreeSet<usize> = bo.iter().copied().collect();
    let enabled: BTreeSet<usize> = c.enabled(&consumed).into_iter().collect();
    let mut blocked: Vec<BlockedJson> = Vec::new();
    let mut base: Option<TraceCheckJson> = None;
    for e in 0..total {
        if placed.contains(&e) {
            continue;
        }
        let ev = &c.events[e];
        let node = c.node_names[ev.node].clone();
        if enabled.contains(&e) {
            let mut o = bo.clone();
            o.push(e);
            let r = check_log_opts::<B>(
                s.model,
                s.src,
                s.warnings,
                s.log_file,
                &s.b.log(&o),
                &prefix_options(s.opts),
            );
            let d = r.result.as_ref().and_then(|x| x.divergence.clone());
            let (ja, en) = match &d {
                Some(d) => (
                    format!(
                        "{} を {} 個目の出来事として置くと仕様に合いません: {}",
                        ev.id,
                        bo.len() + 1,
                        d.message
                    ),
                    format!(
                        "placing {} as event {} does not satisfy the spec: {}",
                        ev.id,
                        bo.len() + 1,
                        d.message_en
                    ),
                ),
                None => (
                    format!("{} を置いたときの検査が決着しませんでした", ev.id),
                    format!("the check with {} placed was inconclusive", ev.id),
                ),
            };
            blocked.push(BlockedJson {
                event: ev.id.clone(),
                node,
                status: "cannot_place",
                waiting_for: Vec::new(),
                divergence: d,
                message: ja,
                message_en: en,
            });
            if base.is_none() && r.status == ConformStatus::Diverges {
                base = Some(r);
            }
        } else {
            let w = c.waiting_for(e, &consumed);
            blocked.push(BlockedJson {
                event: ev.id.clone(),
                node,
                status: "waiting",
                message: format!("{} は、先に {} を置く必要があります", ev.id, w.join("・")),
                message_en: format!("{} must come after {}", ev.id, w.join(", ")),
                waiting_for: w,
                divergence: None,
            });
        }
    }
    let placed_ids = s.b.ids(&bo);
    let enabled_ids: Vec<String> = enabled.iter().map(|&e| c.events[e].id.clone()).collect();
    let mut m = s.mk(
        false,
        format!(
            "どう並べても仕様で許されません（出来事 {total} 個・前半の検査 {} 回）。いちばん長く並べられたのは {} 個（{}）で、そこから先は {} をどこに置いても合いません",
            s.searched,
            bo.len(),
            if placed_ids.is_empty() {
                "なし".to_string()
            } else {
                placed_ids.join(" → ")
            },
            enabled_ids.join("・")
        ),
        format!(
            "no ordering is allowed by the spec ({total} events, {} prefix checks); the longest placed prefix has {} events ({}), after which none of {} can be placed",
            s.searched,
            bo.len(),
            if placed_ids.is_empty() {
                "none".to_string()
            } else {
                placed_ids.join(" -> ")
            },
            enabled_ids.join(", ")
        ),
    );
    m.best_prefix = Some(PrefixJson {
        length: bo.len(),
        order: placed_ids,
    });
    m.blocked = blocked;
    // 結果の本体は、いちばん長い前半に最初の置けない出来事を足したときの検査（ずれの説明つき）
    let r = base.unwrap_or(br);
    s.finish(r, m)
}
