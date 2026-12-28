# Web URL / Repo / Clone Ledger Summary (WP29)

- generated: 2026-12-28T01:08:45Z
- unique canonical URLs: **3534** (target >= 1,323)
- unique GitHub/GitLab/Codeberg repo slugs: **941** (target >= 599)
- cloned `.git` folders: **286** (target >= 286)
- strict problems: **0**

## Status counts

- `CHECKED_NO_DATA`: 2974
- `DOWNLOADED_INGESTED`: 387
- `DOWNLOADED_TOOL_OR_REF`: 173

## Source types

- `git_clone`: 286
- `repo_url`: 1194
- `url`: 2054

## Top domains

- `github.com`: 1520
- `raw.githubusercontent.com`: 470
- `img.shields.io`: 164
- `senseiissei.github.io`: 128
- `youtu.be`: 48
- `docs.openvehicles.com`: 44
- `superetka.com`: 30
- `app.whyengineer.com`: 26
- `docs.google.com`: 25
- `en.wikipedia.org`: 25
- `csselectronics.com`: 18
- `youtube.com`: 18
- `docs.meatpi.com`: 17
- `localhost`: 17
- `user-images.githubusercontent.com`: 16
- `volkspage.net`: 16
- `docs.espressif.com`: 14
- `gitlab.com`: 14
- `drive2.ru`: 12
- `i.imgur.com`: 10
- `pypi.org`: 10
- `web.archive.org`: 10
- `127.0.0.1`: 9
- `components.espressif.com`: 8
- `amazon.com`: 7
- `amzn.to`: 7
- `badgen.net`: 7
- `comma.ai`: 7
- `creativecommons.org`: 7
- `scantool.net`: 7
- `travis-ci.org`: 7
- `buymeacoffee.com`: 6
- `dalathegreat.github.io`: 6
- `ko-fi.com`: 6
- `paypal.me`: 6
- `seeedstudio.com`: 6
- `t.me`: 6
- `archive.org`: 5
- `docs.python.org`: 5
- `dotnet.microsoft.com`: 5

## Policy

Every web URL/repo is checked with `python3 tools/url_ledger.py check <url>` before any web fetch.
Downloaded clones with 0 SQLite rows are only accepted as `DOWNLOADED_TOOL_OR_REF` when explicitly verified
in `tools/url_ledger_tool_refs.json`; anything else fails `python3 tools/url_ledger.py sync --strict`.
