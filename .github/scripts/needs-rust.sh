#!/bin/sh
# Reads the names of changed files, and says whether the Rust jobs must run: "true" or "false".
# This is a list of what Rust does NOT need. A new folder, or no list at all, runs everything.
# specs/002-money is not in it, because a Rust test reads its examples.
files=$(cat)
if [ -z "$files" ]; then
    echo true
elif printf '%s\n' "$files" | grep -v '^specs/002-money/' |
    grep -cE '^(admin|clients|docs|specs|modules/[a-z0-9_]+/admin)/|^[^/]+\.md$|^(Dockerfile|\.dockerignore|compose\.yaml|tsconfig\.json)$' |
    grep -qx "$(printf '%s\n' "$files" | wc -l | tr -d ' ')"; then
    echo false
else
    echo true
fi
