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
if [ -f "$EXPORT_DIR/postcode_pg.sql" ]; then
    gzip -c "$EXPORT_DIR/postcode_pg.sql" > "$EXPORT_DIR/postcode_pg.sql.gz"
    echo "Created: postcode_pg.sql.gz"
fi

if [ -f "$EXPORT_DIR/postcode_mysql.sql" ]; then
    gzip -c "$EXPORT_DIR/postcode_mysql.sql" > "$EXPORT_DIR/postcode_mysql.sql.gz"
    echo "Created: postcode_mysql.sql.gz"
fi

if [ -f "$EXPORT_DIR/postcode_sqlite.db" ]; then
    gzip -c "$EXPORT_DIR/postcode_sqlite.db" > "$EXPORT_DIR/postcode_sqlite.db.gz"
    echo "Created: postcode_sqlite.db.gz"
fi

# Create release
echo "Creating GitHub release..."
RELEASE_TAG="data-$(date +%Y%m%d-%H%M%S)"
RELEASE_NAME="Korean Postcode Data - $(date '+%Y-%m-%d %H:%M:%S')"

gh release create "$RELEASE_TAG" \
    --repo "$REPO" \
    --title "$RELEASE_NAME" \
    --notes "Updated Korean postcode data as of $(date '+%Y-%m-%d')

Files included:
- postcode_pg.sql.gz - PostgreSQL dump
- postcode_mysql.sql.gz - MySQL dump
- postcode_sqlite.db.gz - SQLite database" \
    "$EXPORT_DIR/postcode_pg.sql.gz" \
    "$EXPORT_DIR/postcode_mysql.sql.gz" \
    "$EXPORT_DIR/postcode_sqlite.db.gz"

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
