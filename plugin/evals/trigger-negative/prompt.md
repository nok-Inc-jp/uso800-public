---
max_turns: 4
allowed_tools: [Read, Glob, Grep, Skill]
---

この Rust の関数を速くしてください。

```rust
fn sum_of_squares(v: &[u64]) -> u64 {
    let mut total = 0;
    for i in 0..v.len() {
        total += v[i].pow(2);
    }
    total
}
```
