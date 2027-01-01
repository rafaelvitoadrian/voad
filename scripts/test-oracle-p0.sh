#!/usr/bin/env bash
# Only for an isolated disposable XE fixture. These tests interrupt sessions and write data.
set -euo pipefail
if [[ ${VOAD_DISPOSABLE_XE:-} != yes || ${VOAD_TEST_ORACLE_HOST:-} != 127.0.0.1 ]]; then
  echo 'Requires an explicitly disposable local XE fixture' >&2
  exit 2
fi
: "${VOAD_TEST_ORACLE_USER:?}" "${VOAD_TEST_ORACLE_PASSWORD:?}" "${VOAD_TEST_ORACLE_SERVICE:?}" "${VOAD_TEST_ORACLE_PORT:?}"
: "${VOAD_TEST_LIMITED_USER:?}" "${VOAD_TEST_LIMITED_PASSWORD:?}"
tests=(
  db::release_tests::oracle_editor_lost_write_reply_never_replays_or_resolves_on_another_session
  db::release_tests::oracle_editor_silent_reply_ends_wait_and_closes_transport
  db::release_tests::oracle_editor_fetch_cancel_and_session_reuse
  db::release_tests::oracle_editor_script_stop_fetch_and_readonly_worker
  native_ui::query_jobs::tests::oracle_editor_escape_tracks_server_outcome_during_row_lock
  native_ui::query_jobs::tests::oracle_editor_stop_tracks_server_outcome_during_row_lock
  native_ui::query_jobs::tests::oracle_editor_owner_errors_empty_rows_and_recovery
  db::release_tests::oracle_login_check_save_reopen_and_connect
)
failed=0
for test in "${tests[@]}"; do
  echo "Testing $test"
  if timeout 180 cargo test --locked --bin voad "$test" -- --ignored --exact --nocapture 2>&1 |
    tee /dev/stderr | grep -F 'test result: ok. 1 passed'; then
    echo "PASS $test" >> "${GITHUB_STEP_SUMMARY:-/dev/stdout}"
  else
    echo "FAIL $test" >> "${GITHUB_STEP_SUMMARY:-/dev/stdout}"
    failed=1
  fi
done
exit "$failed"
