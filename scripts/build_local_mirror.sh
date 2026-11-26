#!/bin/bash

## Mirror the files needed for testing from a remote APT repository 
## locally, including the HTTP server's directory index pages.
##
## See `crates/test_fixtures/src/test_apt_repository.rs`.

SCRIPT_DIR="$(dirname "$(realpath "$0")")"
REPOSITORY_ROOT="$(dirname "$SCRIPT_DIR")"
OUTPUT_DIR="$REPOSITORY_ROOT/crates/test-fixtures/resources"
echo "Output dir: $OUTPUT_DIR"

# URL must end in a trailing slash.
URL="${1:-http://ftp.debian.org/debian/dists/}"
echo "Root URL: $URL"

wget "$URL" \
    --directory-prefix "$OUTPUT_DIR" \
    --mirror \
    --no-parent \
    --reject-regex '(by-hash)|(json)|(diff)|(yml)|(icon)|(images)|(ChangeLog)|(changes)|(Contents)|(Translation)|(gpg)|(\?)'
