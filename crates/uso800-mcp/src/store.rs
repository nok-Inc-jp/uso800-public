//! `check` の結果をサーバーのメモリに保存する（`explain` と `eval` が `result_id` で引く）。
//!
//! 数に上限があり、古いものから消す。

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use serde_json::Value;
use uso800_core::model::Model;
use uso800_core::run::Solved;

use crate::spec::Spec;

/// 保存する結果の数の上限（これを超えたら古いものから消す）。
pub const MAX_STORED: usize = 64;

/// 保存した結果 1 つ。
pub struct Stored {
    pub id: String,
    pub spec: Arc<Spec>,
    /// スコープを上書きしたあとのモデル（インスタンスの評価に使う）。
    pub model: Arc<Model>,
    /// `model.commands` の番号。
    pub command: usize,
    /// 結果 JSON の `status`。
    pub status: String,
    /// インスタンス（反例・例）。ないときは `None`。
    pub solved: Option<Solved>,
    /// `inst` で名前をつけた原子（名前 → 原子の番号）。`eval` の値の `inst_name` になる（Round 42）。
    pub inst_atoms: Vec<(String, usize)>,
    /// 切り詰める前の結果 JSON。
    pub full: Value,
}

pub struct Store {
    next: u64,
    cap: usize,
    map: HashMap<String, Arc<Stored>>,
    order: VecDeque<String>,
}

impl Store {
    pub fn new(cap: usize) -> Store {
        Store {
            next: 1,
            cap: cap.max(1),
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    /// 新しい id を作る。
    pub fn fresh_id(&mut self) -> String {
        let id = format!("res_{:04}", self.next);
        self.next += 1;
        id
    }

    pub fn insert(&mut self, s: Stored) -> Arc<Stored> {
        let id = s.id.clone();
        let a = Arc::new(s);
        self.map.insert(id.clone(), a.clone());
        self.order.push_back(id);
        while self.order.len() > self.cap {
            if let Some(old) = self.order.pop_front() {
                self.map.remove(&old);
            }
        }
        a
    }

    pub fn get(&self, id: &str) -> Option<Arc<Stored>> {
        self.map.get(id).cloned()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}
