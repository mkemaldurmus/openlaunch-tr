---
description: Run OpenLaunch-TR exhaustive automotive deep-hunt (local DB + hidden-command scan + url_ledger.py check + 10-language/5-channel web sweep)
---
Run a full **OpenLaunch-TR Automotive Deep-Hunt** for: `$ARGUMENTS`

Strictly follow:
1. Skill: `/home/kemal/Desktop/openlaunch-tr/.agents/skills/automotive-deep-hunt/SKILL.md`
2. Rules: `/home/kemal/Desktop/openlaunch-tr/AGENTS.md` (§5 personal/non-commercial, §7 mandatory `url_ledger.py check`, §8 solution-first & dated primary evidence)

Steps:
1. Check current `openlaunch_unified.sqlite` (`mode=ro`) counts and `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` (local first — never miss hidden commands inside `dids_pids` or `.kt/.py/.c/.cpp/.md`).
2. Before ANY web fetch/clone, run `python3 -B /home/kemal/Desktop/openlaunch-tr/tools/url_ledger.py check <url...>` — never re-scan `SKIP` URLs.
3. Sweep GitHub/GitLab/Codeberg/Gists/Archive.org/PyPI/PDFs/forums across relevant OEM languages (`EN/DE/RU/PL/IT/FR/TR/JA/KO/ZH`).
4. Stage net-new verified data under gitignored `data/staged/` with SHA-256 `manifest.json` and `vehicle_verified: false`. Never bypass paywalls/logins/Cloudflare/CAPTCHAs or DRM/cracks.
5. Write a complete report with `NEW_URL`/`SKIP` table, exact hex commands/protocols, and Dead-End Ledger under `/home/kemal/Desktop/openlaunch-tr/docs/`.
