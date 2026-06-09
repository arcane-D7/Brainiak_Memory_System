#!/bin/sh
# Wrapper for lint-staged: runs cargo fmt and clippy on the whole workspace.
# lint-staged passes staged file paths as arguments, but cargo fmt/clippy
# don't accept individual file paths — they operate on the whole workspace.
# This script ignores the extra arguments.
cargo fmt --all
if [ $? -ne 0 ]; then exit 1; fi
cargo clippy -- -D warnings
