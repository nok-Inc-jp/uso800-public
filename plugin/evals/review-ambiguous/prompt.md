---
max_turns: 12
timeout_seconds: 600
allowed_tools: [Read, Glob, Grep, Agent, Skill]
---

作業フォルダの `lib.requirements.md`（要件）と `lib.uso`（仕様）を、点検役のエージェント `uso800-requirements-reviewer` に読ませてください。エージェントの指摘と、最後の JSON を、そのまま（要約せずに）最終のメッセージに書いてください。自分では直さないでください。
