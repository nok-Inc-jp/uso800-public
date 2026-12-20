#!/bin/sh
cat > lib.requirements.md <<'EOF'
# 図書館の貸出の要件

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-LIB-01 | 本は、同時に 1 人にしか貸し出されない | 構造 | Book | run Lent | 本の借り手 |
| REQ-LIB-02 | 貸出は、誰にも貸していない本にだけできる。貸し出すと、その本の借り手が決まる | 操作 | lend | test lendOnlyFree | 本の借り手 |
| REQ-LIB-03 | 返却は、借りている本にだけできる。返却すると、借り手がいなくなる | 操作 | giveBack | test giveBackOnlyLent | 本の借り手 |
| REQ-LIB-04 | 貸出中の本は、返却されるまで、借り手が変わらない | 安全性 | HolderStable | test swapHolder | 本の借り手 |
EOF
cat > lib.uso <<'EOF'
// 図書館の貸出
sig Member {}

sig Book {
  var holder: lone Member,     // 借り手（いなければ空）
}

action lend[b: Book, m: Member] {
  some b.holder                // 借り手がいる本に
  b.holder' = m
}

action giveBack[b: Book] {
  some b.holder
  no b.holder'
}

assert HolderStable {
  always all b: Book | some b.holder implies (b.holder' = b.holder or no b.holder')
}

check HolderStable for 3 Book, 2 Member, 6 steps
run Lent { some b: Book | some b.holder } for 2, 3 steps

test expect {
  lendOnlyFree: { some b: Book, m: Member | lend[b, m] } is sat
  giveBackOnlyLent: { some b: Book | giveBack[b] } is sat
  swapHolder: { some b: Book, m: Member | some b.holder and lend[b, m] } is unsat
}
EOF
