# Separate Binary Release Workflow Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Split binary building into a dedicated release workflow and update the data workflow to download pre-built binaries from GitHub releases.

**Architecture:** Create release.yml that builds on version tags, uploads binaries to GitHub releases. Modify checkupdate.yml to download latest binary instead of building. Uses matrix for future multi-platform support.

**Tech Stack:** GitHub Actions, Rust with musl target, wget for binary downloads

## Global Constraints

- Binary target: x86_64-unknown-linux-musl (static linking)
- Release trigger: Version tags matching v* pattern (v0.1.0, v0.2.0, etc.)
- Binary naming: postcode_crawl-x86_64-unknown-linux-musl
- Download source: GitHub releases latest
- Workflow files: YAML format in .github/workflows/

---

## File Structure

### New Files
- `.github/workflows/release.yml` - Binary release workflow triggered by version tags

### Modified Files
- `.github/workflows/checkupdate.yml` - Remove build steps, add binary download

---

### Task 1: Create Binary Release Workflow

**Files:**
- Create: `.github/workflows/release.yml`

**Interfaces:**
- Consumes: Git tags matching v* pattern, source code in repository
- Produces: GitHub release with binary asset named `postcode_crawl-x86_64-unknown-linux-musl`

- [ ] **Step 1: Create release.yml with trigger configuration**

Create `.github/workflows/release.yml`:

```yaml
name: Release Binary

on:
  push:
    tags:
      - 'v*'
  workflow_dispatch:

jobs:
  build-release:
    name: Build and Release
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        include:
          - target: x86_64-unknown-linux-musl
            os: ubuntu-latest
    
    steps:
      - name: Checkout repository
        uses: actions/checkout@v4
```

- [ ] **Step 2: Add Rust toolchain setup**

Add to `.github/workflows/release.yml` after checkout step:

```yaml
      - name: Install Rust toolchain
        uses: actions-rs/toolchain@v1
        with:
          toolchain: stable
          target: ${{ matrix.target }}
          override: true
          profile: minimal
```

- [ ] **Step 3: Add musl-tools installation**

Add to `.github/workflows/release.yml` after toolchain setup:

```yaml
      - name: Install musl tools
        run: |
          sudo apt-get update
          sudo apt-get install -y musl-tools
```

- [ ] **Step 4: Add binary build step**

Add to `.github/workflows/release.yml` after musl-tools installation:

```yaml
      - name: Build binary
        run: |
          cargo build --release --target ${{ matrix.target }} --bin postcode_crawl
```

- [ ] **Step 5: Add release creation and binary upload**

Add to `.github/workflows/release.yml` after build step:

```yaml
      - name: Create Release
        uses: softprops/action-gh-release@v1
        with:
          files: target/${{ matrix.target }}/release/postcode_crawl
          name: postcode_crawl ${{ github.ref_name }}
          generate_release_notes: true
          token: ${{ secrets.GITHUB_TOKEN }}
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

- [ ] **Step 6: Add binary renaming for multi-platform support**

Modify the build step in `.github/workflows/release.yml` to rename binary:

```yaml
      - name: Build binary
        run: |
          cargo build --release --target ${{ matrix.target }} --bin postcode_crawl
          cp target/${{ matrix.target }}/release/postcode_crawl postcode_crawl-${{ matrix.target }}
```

And update the release step to use renamed binary:

```yaml
      - name: Create Release
        uses: softprops/action-gh-release@v1
        with:
          files: postcode_crawl-${{ matrix.target }}
          name: postcode_crawl ${{ github.ref_name }}
          generate_release_notes: true
          token: ${{ secrets.GITHUB_TOKEN }}
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

- [ ] **Step 7: Verify release.yml syntax**

Run locally:

```bash
cat .github/workflows/release.yml
```

Expected: Valid YAML with no syntax errors. Check indentation is consistent (2 spaces).

- [ ] **Step 8: Commit release workflow**

```bash
git add .github/workflows/release.yml
git commit -m "feat: add binary release workflow

Add release.yml workflow that builds postcode_crawl binary for
x86_64-unknown-linux-musl on version tag push. Uses build matrix
for future multi-platform support.

Co-Authored-By: Claude Sonnet 4.5 <noreply@anthropic.com>"
```

---

### Task 2: Update Data Workflow to Download Binary

**Files:**
- Modify: `.github/workflows/checkupdate.yml`

**Interfaces:**
- Consumes: Binary from GitHub releases at `/releases/latest/download/postcode_crawl-x86_64-unknown-linux-musl`
- Produces: Modified workflow that downloads instead of builds binary

- [ ] **Step 1: Remove unar installation step**

Edit `.github/workflows/checkupdate.yml` and remove these lines (approximately lines 17-20):

```yaml
    - name: Install unar package
      run: |
        sudo apt-get update
        sudo apt-get install -y unar
```

- [ ] **Step 2: Remove Rust setup step**

Edit `.github/workflows/checkupdate.yml` and remove these lines (approximately lines 55-61):

```yaml
    - name: Setup Rust
      if: steps.check_changes.outputs.changed == 'true'
      uses: actions-rs/toolchain@v1
      with:
        toolchain: stable
        profile: minimal
        override: true
```

- [ ] **Step 3: Remove build step**

Edit `.github/workflows/checkupdate.yml` and remove these lines (approximately lines 63-65):

```yaml
    - name: Build postcode crawler
      if: steps.check_changes.outputs.changed == 'true'
      run: cargo build --release --bin postcode_crawl
```

- [ ] **Step 4: Add binary download step after "Download html-table-csv-converter"**

Add this step in `.github/workflows/checkupdate.yml` after the "Download html-table-csv-converter" step (after line 31):

```yaml
    - name: Download postcode_crawl binary
      run: |
        wget -O ./work/postcode_crawl \
          https://github.com/${{ github.repository }}/releases/latest/download/postcode_crawl-x86_64-unknown-linux-musl
        chmod +x ./work/postcode_crawl
```

- [ ] **Step 5: Update "Check for updates" step binary path**

Edit `.github/workflows/checkupdate.yml` "Check for updates" step (approximately line 33-35).

Old:
```yaml
    - name: Check for updates
      run: |
        ./work/html-table-csv-converter https://www.epost.go.kr/search/zipcode/areacdAddressDown.jsp > .lastcheck_new
```

New (no change needed - this step uses html-table-csv-converter, not postcode_crawl):
```yaml
    - name: Check for updates
      run: |
        ./work/html-table-csv-converter https://www.epost.go.kr/search/zipcode/areacdAddressDown.jsp > .lastcheck_new
```

- [ ] **Step 6: Update "Run postcode crawler" step binary path**

Edit `.github/workflows/checkupdate.yml` "Run postcode crawler" step (approximately line 71-74).

Old:
```yaml
    - name: Run postcode crawler
      if: steps.check_changes.outputs.changed == 'true'
      run: |
        RUST_LOG=info ./target/release/postcode_crawl --output-dir ./exports
```

New:
```yaml
    - name: Run postcode crawler
      if: steps.check_changes.outputs.changed == 'true'
      run: |
        RUST_LOG=info ./work/postcode_crawl --output-dir ./exports
```

- [ ] **Step 7: Verify checkupdate.yml changes**

Run:

```bash
git diff .github/workflows/checkupdate.yml
```

Expected: See removal of unar, Rust setup, and build steps. See addition of binary download step. See updated binary path in "Run postcode crawler" step.

- [ ] **Step 8: Commit checkupdate.yml changes**

```bash
git add .github/workflows/checkupdate.yml
git commit -m "refactor: download binary instead of building

Remove Rust build steps from data update workflow.
Download pre-built postcode_crawl binary from GitHub releases.
Reduces CI time for weekly data updates.

Co-Authored-By: Claude Sonnet 4.5 <noreply@anthropic.com>"
```

---

### Task 3: Create Initial Release and Test

**Files:**
- Test: `.github/workflows/release.yml`
- Test: `.github/workflows/checkupdate.yml`

**Interfaces:**
- Consumes: Both workflow files from previous tasks
- Produces: v0.1.0 release with working binary, verified data workflow

- [ ] **Step 1: Push all changes to main**

```bash
git push origin main
```

Expected: Changes pushed successfully to main branch.

- [ ] **Step 2: Create and push v0.1.0 tag**

```bash
git tag v0.1.0
git push origin v0.1.0
```

Expected: Tag pushed to remote, release.yml workflow triggered.

- [ ] **Step 3: Monitor release workflow**

Go to GitHub Actions tab in browser:
1. Navigate to https://github.com/nikescar/postcode-kr/actions
2. Click on "Release Binary" workflow
3. Find the run triggered by v0.1.0 tag
4. Monitor build progress

Expected: Workflow completes successfully in ~3-5 minutes.

- [ ] **Step 4: Verify release was created**

Go to GitHub Releases:
1. Navigate to https://github.com/nikescar/postcode-kr/releases
2. Find "postcode_crawl v0.1.0" release

Expected: Release exists with:
- Title: "postcode_crawl v0.1.0"
- Asset: `postcode_crawl-x86_64-unknown-linux-musl`
- Auto-generated release notes

- [ ] **Step 5: Download and test binary locally**

```bash
cd /tmp
wget https://github.com/nikescar/postcode-kr/releases/latest/download/postcode_crawl-x86_64-unknown-linux-musl
chmod +x postcode_crawl-x86_64-unknown-linux-musl
./postcode_crawl-x86_64-unknown-linux-musl --help
```

Expected output:
```
Korean postcode data crawler and database exporter

Usage: postcode_crawl [OPTIONS]

Options:
  -o, --output-dir <OUTPUT_DIR>
  -k, --keep-files
  -f, --force-download
  -d, --debug
  -l, --limit-records <LIMIT_RECORDS>
  -i, --incremental
  --test-simple
  --test-data
  -h, --help
```

- [ ] **Step 6: Clean up test binary**

```bash
rm /tmp/postcode_crawl-x86_64-unknown-linux-musl
```

- [ ] **Step 7: Manually trigger checkupdate.yml workflow**

In GitHub Actions:
1. Navigate to https://github.com/nikescar/postcode-kr/actions
2. Click "Check and Update Postcode Data" workflow
3. Click "Run workflow" button
4. Select "main" branch
5. Click "Run workflow"

Expected: Workflow starts running.

- [ ] **Step 8: Monitor checkupdate.yml workflow execution**

Watch the workflow run and verify these steps succeed:
- [ ] "Download postcode_crawl binary" step completes
- [ ] "Check for updates" step completes
- [ ] If changes detected: "Run postcode crawler" uses ./work/postcode_crawl
- [ ] If changes detected: Data exports are created
- [ ] If changes detected: Data release is created

Expected: Workflow completes successfully. Binary download works. If data changes are detected, data release is created.

- [ ] **Step 9: Verify workflow logs show binary was downloaded**

In the workflow run logs, find "Download postcode_crawl binary" step.

Expected output in logs:
```
Connecting to github.com...
HTTP request sent, awaiting response... 200 OK
Length: [size] [size]
Saving to: './work/postcode_crawl'
./work/postcode_crawl saved
```

- [ ] **Step 10: Document success**

Create a completion note:

```bash
echo "Binary release workflow successfully implemented and tested.

Release workflow (release.yml):
- Triggered by v0.1.0 tag
- Built binary for x86_64-unknown-linux-musl
- Created release with binary asset

Data workflow (checkupdate.yml):
- Successfully downloaded binary from releases
- Removed Rust build steps
- Reduced CI time by ~2-3 minutes

Next steps:
- Monitor weekly scheduled runs
- Create new releases by pushing version tags (v0.2.0, etc.)
- To add platforms: Update matrix in release.yml
" > /tmp/implementation-complete.txt

cat /tmp/implementation-complete.txt
```

Expected: Documentation displayed confirming successful implementation.

---

## Verification Checklist

After completing all tasks, verify:

- [ ] `.github/workflows/release.yml` exists and contains all required steps
- [ ] `.github/workflows/checkupdate.yml` has Rust build steps removed
- [ ] `.github/workflows/checkupdate.yml` downloads binary from releases
- [ ] v0.1.0 release exists with binary asset
- [ ] Binary is executable and shows help text
- [ ] checkupdate.yml workflow can successfully download and use the binary
- [ ] Both workflows have been tested end-to-end

## Rollback Procedure

If issues are found:

1. Revert checkupdate.yml to build locally:
```bash
git revert <commit-hash-of-task-2>
git push origin main
```

2. Fix the issue in release.yml or checkupdate.yml

3. Create new patch release (v0.1.1) with fixes

4. Re-apply checkupdate.yml changes once verified
