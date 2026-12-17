# VOAD driver changes

This directory contains oracle-rs 0.1.7 under its original MIT and Apache-2.0 licenses. VOAD adds configurable prefetch, forward fetch with the previous row for Oracle's duplicate-column compression, network packet assembly for streamed queries, cursor cleanup, and an interrupt scope. The legacy query API retains its original fetch semantics. Oracle Net interrupts use the existing wire connection and the OS TCP stack. No Oracle Client library is loaded.

VOAD v1.4.26 enforces the configured transport and handshake timeout, reports static connection phases, and accepts Oracle Net 314. XE 11.2 negotiates TTC 6. Its execute message omits the array DML row count fields. Its error records use the short code and row count. Long values and SQL text use one-byte chunk lengths. Keep these choices per connection so simultaneous sessions can negotiate different layouts. See the opt-in 11g and 21c login tests in src/db/release_tests.rs.

VOAD v1.4.27 consumes the two variable-length integers following LONG and LONG RAW in query rows. Keep this separate from length-prefixed VARCHAR2 values. The 11g and 21c cursor test reads LONG text with a label and number after it. Use the streamed cursor for 11g ALL_CONSTRAINTS because the initial execution can return just the column descriptions.

VOAD v1.4.34 separates the account verifier from the AUTH_SESSKEY exchange length. A 32-byte server challenge uses the negotiated PBKDF2 parameters even with an 11G verifier. A 48-byte challenge uses the legacy exchange. Test both 11G-only and 11G/12C disposable accounts with oracle_login_check_save_reopen_and_connect. Run the driver suite separately with cargo test --manifest-path vendor/oracle-rs/Cargo.toml --lib.
