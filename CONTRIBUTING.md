# Contributing to VOAD

English and Bahasa Indonesia are welcome. You can improve the guides, reproduce an issue, add an original SQL example, test accessibility, or change Rust code. The built-in HR sandbox is enough for many contributions.

## Choose a task

1. Search [open issues](https://github.com/rafaelvitoadrian/voad/issues) and the [roadmap](todo.md). Look for **good first issue** or **help wanted**.
2. Comment on an existing issue to coordinate. For a new bug or larger design change, [open a report or proposal](https://github.com/rafaelvitoadrian/voad/issues/new/choose). Small documentation fixes can go directly to a pull request.
3. For sensitive reports, follow [SECURITY.md](SECURITY.md). Follow our [code of conduct](CODE_OF_CONDUCT.md) in all discussions.

## Set up a fork

Install current stable Rust with the 2024 edition and the [platform dependencies](README.md#build-from-source). Fork the repository on GitHub. Replace YOUR-ACCOUNT below with your username.

```sh
git clone https://github.com/YOUR-ACCOUNT/voad.git
cd voad
git remote add upstream https://github.com/rafaelvitoadrian/voad.git
git switch -c fix/short-description
cargo run -- --portable
```

Select the HR sandbox in the login window. Portable mode writes local state beside the executable. Never commit the data folder. A simple first test is `SELECT first_name FROM employees ORDER BY first_name`.

## Make and verify a change

| Change | Where to start | Evidence for reviewers |
|---|---|---|
| Documentation | README.md and docs/ | Preview Markdown, check links and try the steps |
| SQL and formatter | src/sql_engine/, tests/fixtures/formatter.sql | Add a synthetic example and run `cargo test corpus_tests` |
| Desktop | src/native_ui/, src/native_ui.rs | Test light and dark themes, keyboard focus and 680 × 480. Attach redacted screenshots |
| Database | src/db/, vendor/oracle-rs/ | Test success, failure, cancellation and a delayed response. State Oracle edition and privileges if used |
| Icons | scripts/icons/ | Use original models and follow [the Blender guide](docs/voad_1_4_53.md) |

For Rust changes run the applicable checks from the repository root. Keep unrelated formatting changes out of your patch.

```sh
cargo check
cargo test --all
cargo clippy --all-targets
cargo test --manifest-path vendor/oracle-rs/Cargo.toml --lib
git diff --check
```

The [CI workflow](.github/workflows/ci.yml) also checks the Windows target. If a check cannot run locally, describe the reason in your PR. Tests marked ignored may create, modify or drop database objects, change privileges or interrupt sessions. Review individual tests before use. Use a disposable database you control. Never run the entire ignored suite against a shared or production service. Describe sandbox results separately from Oracle results.

## Isolated database tests

Use `cargo test -- --ignored --list` to see test names without executing them. Review [the integration tests](src/db/release_tests.rs) and the individual test's setup. The common connection helper reads `VOAD_TEST_ORACLE_HOST`, `VOAD_TEST_ORACLE_PORT`, `VOAD_TEST_ORACLE_SERVICE`, `VOAD_TEST_ORACLE_USER` and `VOAD_TEST_ORACLE_PASSWORD`. Some scenarios also require a separate restricted account, fixture tables or specific ports. Set credentials through a local secret manager. Never commit them or paste their values into a report.

Use `cargo test TEST_NAME -- --ignored --exact --test-threads=1` with the full test path from the list. Verify that one test actually ran. Drop the disposable fixture when finished. If the required environment is unavailable, run the sandbox checks and document the missing coverage.

## Submit a pull request

1. Include only files related to the change. Use original work or material with compatible terms and documented permission. Preserve third-party notices. Do not submit proprietary assets, extracted resources, private samples or real credentials.
2. Commit and push your branch to your fork.

```sh
git add -p
git status --short
git commit -m "Describe what changed and why"
git push -u origin HEAD
```

Use `git add path/to/file` for new files. Review the staged diff before committing.

3. Open a pull request against `rafaelvitoadrian/voad:main`. Link the issue, explain the outcome and include tests and limitations. Use a draft for unfinished work.
4. Respond to review comments and push follow-up commits to the same branch. Maintainers handle merging, versioning, signing and publishing. No release credentials are needed to contribute.

By submitting your own contribution, you agree to distribute it under the project's [MIT license](LICENSE). Existing third-party licenses continue to apply to their respective files.
