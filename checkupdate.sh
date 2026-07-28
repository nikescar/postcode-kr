#!/usr/bin/env bash
set -euo pipefail

# Korean Postcode Data Update Script
# Run this locally when the website is accessible

WORK_DIR="./work"
EXPORT_DIR="./exports"
REPO="nikescar/postcode-kr"

echo "=== Korean Postcode Data Update Script ==="

# Create directories
mkdir -p "$WORK_DIR" "$EXPORT_DIR"

# Check for updates (using curl instead of binary)
echo "Checking for updates..."
curl -s https://www.epost.go.kr/search/zipcode/areacdAddressDown.jsp > .lastcheck_new

# Compare with previous check
CHANGED=false
if [ -f .lastcheck ]; then
    if cmp -s .lastcheck .lastcheck_new; then
        echo "No changes detected"
        CHANGED=false
    else
        echo "Changes detected!"
        CHANGED=true
        mv .lastcheck_new .lastcheck
    fi
else
    echo "First run, creating baseline"
    CHANGED=true
    mv .lastcheck_new .lastcheck
fi

# If no changes, exit
if [ "$CHANGED" = false ]; then
    echo "No updates needed"
    exit 0
fi

# Build and run postcode crawler locally (for OpenBSD compatibility)
echo "Building postcode crawler..."
cargo build --release --bin postcode_crawl

echo "Running postcode crawler..."
RUST_LOG=info ./target/release/postcode_crawl --output-dir "$EXPORT_DIR"

# Compress exports
echo "Compressing exports..."
# Full schema exports
if [ -f "$EXPORT_DIR/postcode_pgsql_full.sql" ]; then
    gzip -c "$EXPORT_DIR/postcode_pgsql_full.sql" > "$EXPORT_DIR/postcode_pgsql_full.sql.gz"
    echo "Created: postcode_pgsql_full.sql.gz"
fi

if [ -f "$EXPORT_DIR/postcode_mysql_full.sql" ]; then
    gzip -c "$EXPORT_DIR/postcode_mysql_full.sql" > "$EXPORT_DIR/postcode_mysql_full.sql.gz"
    echo "Created: postcode_mysql_full.sql.gz"
fi

if [ -f "$EXPORT_DIR/postcode_sqlite_full.db" ]; then
    gzip -c "$EXPORT_DIR/postcode_sqlite_full.db" > "$EXPORT_DIR/postcode_sqlite_full.db.gz"
    echo "Created: postcode_sqlite_full.db.gz"
fi

# Minimal schema exports
if [ -f "$EXPORT_DIR/postcode_pgsql_minimal.sql" ]; then
    gzip -c "$EXPORT_DIR/postcode_pgsql_minimal.sql" > "$EXPORT_DIR/postcode_pgsql_minimal.sql.gz"
    echo "Created: postcode_pgsql_minimal.sql.gz"
fi

if [ -f "$EXPORT_DIR/postcode_mysql_minimal.sql" ]; then
    gzip -c "$EXPORT_DIR/postcode_mysql_minimal.sql" > "$EXPORT_DIR/postcode_mysql_minimal.sql.gz"
    echo "Created: postcode_mysql_minimal.sql.gz"
fi

if [ -f "$EXPORT_DIR/postcode_sqlite_minimal.db" ]; then
    gzip -c "$EXPORT_DIR/postcode_sqlite_minimal.db" > "$EXPORT_DIR/postcode_sqlite_minimal.db.gz"
    echo "Created: postcode_sqlite_minimal.db.gz"
fi

# Remove previous release (we only keep the latest)
echo "Checking for previous releases..."
PREV_RELEASE=$(gh release list --repo "$REPO" --limit 1 --json tagName --jq '.[0].tagName' 2>/dev/null || echo "")
if [ -n "$PREV_RELEASE" ]; then
    echo "Deleting previous release: $PREV_RELEASE"
    gh release delete "$PREV_RELEASE" --repo "$REPO" --yes 2>/dev/null || echo "Could not delete previous release"
else
    echo "No previous release found"
fi

# Create release
echo "Creating GitHub release..."
RELEASE_TAG="data-$(date +%Y%m%d-%H%M%S)"
RELEASE_NAME="Korean Postcode Data - $(date '+%Y-%m-%d %H:%M:%S')"

gh release create "$RELEASE_TAG" \
    --repo "$REPO" \
    --title "$RELEASE_NAME" \
    --notes "Updated Korean postcode data as of $(date '+%Y-%m-%d')

**Full Schema (with English columns):**
- postcode_pgsql_full.sql.gz - PostgreSQL dump (~43 MB)
- postcode_mysql_full.sql.gz - MySQL dump (~43 MB)
- postcode_sqlite_full.db.gz - SQLite database (~55 MB)

**Minimal Schema (Korean-only, 25-30% smaller):**
- postcode_pgsql_minimal.sql.gz - PostgreSQL dump (~30 MB)
- postcode_mysql_minimal.sql.gz - MySQL dump (~30 MB)
- postcode_sqlite_minimal.db.gz - SQLite database (~42 MB)

The minimal schema removes English columns (*_en), district_order, and generated columns while preserving all Korean data needed for address search.

Note: Only the latest release is kept. Historical data is not retained." \
    "$EXPORT_DIR/postcode_pgsql_full.sql.gz" \
    "$EXPORT_DIR/postcode_mysql_full.sql.gz" \
    "$EXPORT_DIR/postcode_sqlite_full.db.gz" \
    "$EXPORT_DIR/postcode_pgsql_minimal.sql.gz" \
    "$EXPORT_DIR/postcode_mysql_minimal.sql.gz" \
    "$EXPORT_DIR/postcode_sqlite_minimal.db.gz"

echo "Release created: $RELEASE_TAG"

# Commit .lastcheck file
echo "Committing lastcheck file..."
git add .lastcheck
git commit -m "Update lastcheck file - $(date '+%Y-%m-%d')" || echo "No changes to commit"
git push

# Cleanup
echo "Cleaning up..."
rm -rf "$WORK_DIR" "$EXPORT_DIR"

echo "=== Update complete! ==="
