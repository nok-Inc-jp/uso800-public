//! 仕様ファイル（`.uso`）を読んで解くテストの共通部品。
//! 各テスト crate が一部しか使わないので、未使用の警告は止めておく。
#![allow(dead_code)]

use serde_json::Value;
use uso800_core::model::Model;
use uso800_core::result::{ResultJson, SourceInfo, Timing, build_result};
use uso800_core::run::prepare_command;
use uso800_core::sat::BatSatBackend;

/// 先頭近くの `// expect: a, b, c` を、コマンドの並べた順のステータスにして返す。
pub fn expectations(src: &str) -> Vec<String> {
    let line = src
        .lines()
        .find_map(|l| l.strip_prefix("// expect:"))
        .expect("`// expect:` の行がありません");
    line.split(',').map(|s| s.trim().to_string()).collect()
}

/// `index` 番目のコマンドを BatSat で解いて結果 JSON にする。
pub fn result_of(model: &Model, name: &str, src: &str, i: usize) -> ResultJson {
    let p = prepare_command(model, i).unwrap();
    let mut b = BatSatBackend::new();
    let o = p.solve(&mut b);
    build_result(
        &p,
        &o,
        &SourceInfo {
            file: name,
            text: src,
        },
        "batsat",
        Timing::default(),
    )
}

pub fn json_of(model: &Model, name: &str, src: &str, i: usize) -> Value {
    serde_json::to_value(result_of(model, name, src, i)).unwrap()
}
