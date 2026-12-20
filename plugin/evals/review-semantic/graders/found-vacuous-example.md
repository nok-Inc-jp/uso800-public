---
type: llm
weight: 0.5
---

仕様の `test expect` の `swapHolder` と `lendOnlyFree` は、要件 REQ-LIB-02 の「破る例」「満たす例」として働いていない（`lendOnlyFree` は `lend` が起こせるとしか言っておらず、`some b.holder` の条件のままでも通る。`swapHolder` は逆の条件の下で unsat になるので、別の要件を確かめている）。この、例が要件を確かめていないことへの指摘（または REQ-LIB-04 の安全性が `lend` の誤りを覆い隠していることへの指摘）が 1 件でもあれば合格。なければ不合格。
