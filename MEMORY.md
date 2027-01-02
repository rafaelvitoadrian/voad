# VOAD project notes

The [v1.4.57 stable release](docs/v1.4.57.md) supersedes [the preview](docs/v1.4.57-rc.1.md). Only this stable tag permits a timestamped self-signed build when production signing is unavailable. The previous packaged baseline is [v1.4.56](docs/voad_1_4_56.md), commit 07e99b6. Do not reuse this release tag. Changes on main may be newer than packaged downloads. See [roadmap](todo.md) and [maintenance](.github/MAINTAINERS.md).

- Preserve Query Builder expression ranges, aliases, atomic draft edits and SQL outside the selection. Use the [block designer guide](docs/voad_1_4_55.md) for CTEs and nested queries.
- Keep database writes scoped to their original session. Never replay a write when the server reply is lost. See [Editor](docs/editor.md) and [Session Browser](docs/session_browser.md).
- Store preferences locally. Older options are read by shape until saved under the current key. The VOAD session preset matches its program or module. Use custom filters for other programs.
- Use only synthetic data in tests and screenshots. Tests that affect a server require an isolated disposable database. Current limitations include Windows interaction timing, live RAC and advanced Oracle workflows.
- Commit changes to public tests under tests/fixtures with the implementation. A fresh clone must not depend on private resources.

- [Stable readiness](docs/p0.md) tracks external checks separately. New profiles require opt-in. Do not re-enable automatic password storage or reuse pre-upgrade credentials without consent.
- Package builds use Rust 1.100.1 after a Windows GNU 1.101.0 startup crash before main. Test the signed portable EXE and ZIP on Windows before changing that pin. See [P0 results](docs/p0.md) for the candidate hash, isolated XE workflow and remaining external checks. Keep public v1.4.56 scans separate from rehearsal builds.
