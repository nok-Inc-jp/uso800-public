//! あいまいな語（E1009）の見本 `examples/requirements/ambiguous-words.json` が、実装と同じ答えかを確かめる。
//! 見本は、ほかの道具（工房 nok-kobo など）が見分けを写すときの物差し。実装を変えたら、見本も同じ PR で直す。

use std::collections::BTreeSet;
use uso800_core::requirements::{
    AMBIGUOUS_WORDS, TOU_PART_AFTER, TOU_PART_BEFORE, ambiguous_words,
};

fn sample() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/requirements/ambiguous-words.json"
    );
    let text = std::fs::read_to_string(path).expect("見本が読めません");
    serde_json::from_str(&text).expect("見本が JSON ではありません")
}

fn strs(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .expect("配列のはず")
        .iter()
        .map(|s| s.as_str().expect("文字列のはず").to_string())
        .collect()
}

#[test]
fn words_and_exceptions_match_the_implementation() {
    let s = sample();
    assert_eq!(s["schema_version"], 1);
    assert_eq!(strs(&s["words"]), AMBIGUOUS_WORDS.to_vec());
    assert_eq!(s["tou_part_before"], TOU_PART_BEFORE);
    assert_eq!(s["tou_part_after"], TOU_PART_AFTER);
}

#[test]
fn every_case_gives_the_same_answer() {
    let s = sample();
    for c in s["cases"].as_array().expect("cases は配列") {
        let text = c["text"].as_str().expect("text は文字列");
        let want = strs(&c["found"]);
        let got: Vec<String> = ambiguous_words(text)
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(got, want, "「{text}」");
    }
}

/// 見本が、語のすべてと「等」の例外の字のすべてを 1 回は使っていること（写した側の抜けを見つけるため）
#[test]
fn cases_cover_every_word_and_every_exception() {
    let s = sample();
    let cases = s["cases"].as_array().expect("cases は配列");
    let found: BTreeSet<String> = cases.iter().flat_map(|c| strs(&c["found"])).collect();
    for w in AMBIGUOUS_WORDS {
        assert!(found.contains(w), "「{w}」を数える例がありません");
    }
    let texts: Vec<Vec<char>> = cases
        .iter()
        .map(|c| c["text"].as_str().unwrap().chars().collect())
        .collect();
    let has = |pair: &dyn Fn(&[char]) -> bool| texts.iter().any(|t| t.windows(2).any(pair));
    for b in TOU_PART_BEFORE.chars() {
        assert!(
            has(&|w| w[0] == b && w[1] == '等'),
            "「{b}等」の例がありません"
        );
    }
    for a in TOU_PART_AFTER.chars() {
        assert!(
            has(&|w| w[0] == '等' && w[1] == a),
            "「等{a}」の例がありません"
        );
    }
}
