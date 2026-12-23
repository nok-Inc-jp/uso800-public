# cargo-fuzz の標的

nightly の `cargo-fuzz` で回す。手元では `sh scripts/fuzz-local.sh [秒] [標的 ...]`（種のコーパス・辞書・上限は CI の `fuzz` ワークフロー `.github/workflows/fuzz.yml` と同じ。CI は手動でだけ起動する）。
詳しくは `docs/spec/selfcheck.md` の 2 章。

```sh
cargo install cargo-fuzz
cargo +nightly fuzz run spec -- -max_total_time=300 -dict=fuzz/uso.dict
```

標的は `uso800_fuzz::targets` の関数を呼ぶだけ（本体は stable でテストされている: `crates/uso800-fuzz/tests/fuzz_targets.rs`）。
