---
name: review-local
description: Quick review of local changes before commit.
---

# Instructions:
You are reviewing an in-progress local diff (not a full PR).

Given the diff:
- Identify any "red flag" issues that should be fixed before commit:
  - Obvious bugs
  - Unused code or dead branches
  - Inconsistent naming that will cause confusion
  - Missing or incorrect tests for new logic
  - Todo/FIXME that block shipping

For each red flag:
- Quote the relevant snippet briefly.
- Explain the issue in 1–2 sentences.
- Propose the smallest viable fix.

Then:
- Suggest at most 3 concrete follow-up improvements (optional cleanups).
- Suggest 1–3 test cases or checks to run before committing.

Keep the entire response under 200 lines.
Do NOT comment on formatting that an auto-formatter would fix.
Do NOT propose large-scale refactors in this mode.

