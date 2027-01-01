#!/usr/bin/env bash
# Only for an isolated disposable XE fixture. These tests interrupt sessions and write data.
set -euo pipefail
if [[ ${VOAD_DISPOSABLE_XE:-} != yes || ${VOAD_TEST_ORACLE_HOST:-} != 127.0.0.1 ]]; then
  echo 'Requires an explicitly disposable local XE fixture' >&2
  exit 2
fi
: "${VOAD_TEST_ORACLE_USER:?}" "${VOAD_TEST_ORACLE_PASSWORD:?}" "${VOAD_TEST_ORACLE_SERVICE:?}" "${VOAD_TEST_ORACLE_PORT:?}"
for test in oracle_editor_lost_write_reply_never_replays_or_resolves_on_another_session \
            oracle_editor_silent_reply_ends_wait_and_closes_transport \
            oracle_editor_fetch_cancel_and_session_reuse \
            oracle_editor_script_stop_fetch_and_readonly_worker; do
  cargo test --locked --bin voad "db::release_tests::$test" -- --ignored --exact |
    tee /dev/stderr | grep -F 'test result: ok. 1 passed'
done
