#!/bin/sh
cat > lib.requirements.md <<'EOF'
# 図書館の貸出の要件

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-LIB-01 | 貸出は、誰にも貸していない本にだけできる | 操作 | lend | test lendOnlyFree | 本の借り手 |
| REQ-LIB-02 | 返却は、借りている本に対して、速やかに処理される | 操作 | giveBack | test giveBackOnlyLent | |
| REQ-LIB-03 | 会員は、必要に応じて、複数の本を借りられる | 構造 | Member | run Many | |
| REQ-LIB-04 | 貸出の履歴など、適切な記録が残る | 構造 | Book | | 内部の時刻 |
EOF
cat > lib.uso <<'EOF'
// 図書館の貸出
sig Member {}

sig Book {
  var holder: lone Member,
}

action lend[b: Book, m: Member] {
  no b.holder
  b.holder' = m
}

action giveBack[b: Book] {
  some b.holder
  no b.holder'
}

run Many { some m: Member | #{b: Book | b.holder = m} > 1 } for 2, 3 steps

test expect {
  lendOnlyFree: { some b: Book, m: Member | no b.holder and lend[b, m] } is sat
  giveBackOnlyLent: { some b: Book | no b.holder and giveBack[b] } is unsat
}
EOF
