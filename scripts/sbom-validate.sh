#!/bin/sh
# SBOM を、それぞれの形式の公式の道具で確かめる（docs/decisions.md の Round 122）。
#   sh scripts/sbom-validate.sh
# - CycloneDX 1.6: cyclonedx-python-lib の JSON の厳しい検査（公式の JSON スキーマ）
# - SPDX 2.3: spdx-tools（pyspdxtools）の検査（必須の項目・識別子・関係・ライセンスの式が SPDX の一覧にあるか）
# 道具は target/sbom-venv に、版を固定して PyPI から入れる（初回だけ。2 回目からは入れ直さない）。
set -eu
cd "$(dirname "$0")/.."
V=target/sbom-venv
if [ ! -x "$V/bin/pyspdxtools" ]; then
  python3 -m venv "$V"
  "$V/bin/pip" install -q --disable-pip-version-check 'cyclonedx-python-lib[json-validation]==11.14.0' 'spdx-tools==0.8.5'
fi
"$V/bin/python" -I - sbom/uso800.cdx.json <<'PY'
import sys
from cyclonedx.schema import SchemaVersion
from cyclonedx.validation.json import JsonStrictValidator
err = JsonStrictValidator(SchemaVersion.V1_6).validate_str(open(sys.argv[1], encoding="utf-8").read())
if err:
    print("CycloneDX の検査で誤り:", err)
    sys.exit(1)
PY
"$V/bin/pyspdxtools" -i sbom/uso800.spdx.json
echo "SBOM の公式の検査: CycloneDX 1.6・SPDX 2.3 とも問題なし"
