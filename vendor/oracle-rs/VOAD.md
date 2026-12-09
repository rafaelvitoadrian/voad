# VOAD driver changes

This directory contains oracle-rs 0.1.7 under its original MIT and Apache-2.0 licenses. VOAD adds configurable prefetch, forward fetch with the previous row for Oracle's duplicate-column compression, network packet assembly for streamed queries, cursor cleanup, and an interrupt scope. The legacy query API retains its original fetch semantics. Oracle Net interrupts use the existing wire connection and the OS TCP stack. No Oracle Client library is loaded.
