# Separate Binary Release Workflow Design

**Date:** 2026-07-28  
**Status:** Approved

## Overview

Separate the `postcode_crawl` binary build process into its own release workflow, removing build steps from the data update workflow. This reduces CI time for weekly data updates and allows independent binary versioning.

## Goals

1. Create a dedicated workflow for building and releasing the `postcode_crawl` binary
2. Remove Rust build steps from the weekly data update workflow
3. Make the data update workflow download pre-built binaries from GitHub releases
4. Design the release workflow to easily support multiple platforms in the future

## Architecture

### Two-Workflow System

**1. release.yml - Binary Release Workflow**
- Triggers on version tags matching `v*` pattern (e.g., v0.1.0, v0.2.0)
- Builds `postcode_crawl` binary for configured platforms using a build matrix
- Creates GitHub release with compiled binaries as assets
- Currently builds for x86_64-unknown-linux-musl, extensible to other platforms

**2. checkupdate.yml - Data Update Workflow (Modified)**
- Removes all Rust build steps
- Downloads latest `postcode_crawl` binary from GitHub releases
- Runs binary to generate data exports
- Continues creating data releases as before

### Flow Diagram

```
Developer pushes version tag (e.g., v0.1.0)
  ↓
release.yml triggered
  ↓
Builds binary for all platforms in matrix
  ↓
Creates GitHub release with binary assets
  ↓
[Later] checkupdate.yml runs (weekly schedule)
  ↓
Downloads latest binary from releases
  ↓
Runs binary to generate data
  ↓
Creates data release
```

## Detailed Design

### Release Workflow (release.yml)

**Trigger Events:**
- Push of tags matching `v*` pattern
- Manual workflow_dispatch for testing

**Build Matrix:**
```yaml
strategy:
  matrix:
    include:
      - target: x86_64-unknown-linux-musl
        os: ubuntu-latest
      # Future: Add macOS, Windows targets here
```

**Build Steps:**

1. **Checkout Repository**
   - Uses `actions/checkout@v4`

2. **Setup Rust Toolchain**
   - Install stable Rust
   - Add target: `x86_64-unknown-linux-musl`

3. **Install Cross-Compilation Tools**
   - Install musl-tools for static linking
   - Required for musl target compilation

4. **Build Binary**
   ```bash
   cargo build --release --target x86_64-unknown-linux-musl --bin postcode_crawl
   ```
   - Output: `target/x86_64-unknown-linux-musl/release/postcode_crawl`

5. **Create Release**
   - Use tag name for release version
   - Auto-generate release notes from commits
   - Release title: "postcode_crawl {version}"

6. **Upload Binary Asset**
   - Asset name: `postcode_crawl-x86_64-unknown-linux-musl`
   - Includes platform in filename for multi-platform support

**Release Versioning:**
- Use semantic versioning (v0.1.0, v0.2.0, v1.0.0)
- Tag names become release versions
- Latest release tag automatically updated by GitHub

### Updated Check Workflow (checkupdate.yml)

**Steps to Remove:**
- "Install unar package" (no longer needed)
- "Setup Rust" (no longer building)
- "Build postcode crawler" (downloading instead)

**Steps to Add:**

**New: Download Binary**
```yaml
- name: Download postcode_crawl binary
  run: |
    wget -O ./work/postcode_crawl \
      https://github.com/${{ github.repository }}/releases/latest/download/postcode_crawl-x86_64-unknown-linux-musl
    chmod +x ./work/postcode_crawl
```

**Steps to Modify:**

**"Check for updates" step:**
- Old path: `./target/release/postcode_crawl`
- New path: `./work/postcode_crawl`
- No other changes to logic

**"Run postcode crawler" step:**
- Old: `RUST_LOG=info ./target/release/postcode_crawl --output-dir ./exports`
- New: `RUST_LOG=info ./work/postcode_crawl --output-dir ./exports`

**Steps Unchanged:**
- All data export steps (PostgreSQL, MySQL, SQLite compression)
- Data release creation
- Asset uploads
- Cleanup

### Binary Target Choice

**Selected: x86_64-unknown-linux-musl**

Reasons:
- Static linking - binary runs on any Linux system
- No glibc version dependencies
- Consistent with html-table-csv-converter already in use
- Slightly larger binary, but better compatibility

Alternative (not chosen): x86_64-unknown-linux-gnu
- Smaller binary size
- Requires compatible glibc on target system
- Potential compatibility issues across distributions

## Error Handling

### Release Workflow Failures

**Build Failure:**
- Workflow fails, no release created
- Tag remains in repository
- Developer fixes code, pushes new patch version tag
- Clear error messages in GitHub Actions logs

**Release Creation Failure:**
- Binary built but release fails
- Can manually create release and upload binary
- Or delete tag, fix issue, push tag again

### Check Workflow Failures

**Binary Download Failure:**
- wget returns non-zero exit code
- Workflow stops immediately
- Common causes:
  - No releases exist yet (404)
  - Network issues
  - GitHub API rate limits

**Binary Execution Failure:**
- Binary downloads but fails to run
- Could indicate:
  - Corrupt download
  - Wrong architecture
  - Binary bugs

**Recovery Strategy:**
- Check workflow logs for specific error
- Verify release exists and binary is accessible
- If binary is bad: delete release, push new patch tag
- If workflow config is wrong: fix and re-run

### Edge Cases

**First Run (No Releases Exist):**
- checkupdate.yml will fail on binary download (404)
- Solution: Create initial release first
  1. Push v0.1.0 tag
  2. Wait for release.yml to complete
  3. Verify binary in releases
  4. Then checkupdate.yml will work

**Latest Release Deleted:**
- If latest release is deleted, "latest" tag points to previous release
- checkupdate.yml automatically uses the previous working version
- No manual intervention needed

**Bad Binary Release:**
1. Delete the bad release
2. Fix code
3. Push new patch version tag (e.g., v0.1.1)
4. Latest release automatically updates
5. Next checkupdate.yml run uses fixed binary

## Testing Strategy

### Testing Release Workflow

**Initial Test:**
1. Push test tag: `git tag v0.1.0 && git push origin v0.1.0`
2. Monitor workflow in GitHub Actions
3. Verify workflow completes successfully
4. Check GitHub releases page for new release
5. Verify binary asset is present and named correctly

**Binary Verification:**
```bash
# Download and test manually
wget https://github.com/nikescar/postcode-kr/releases/latest/download/postcode_crawl-x86_64-unknown-linux-musl
chmod +x postcode_crawl-x86_64-unknown-linux-musl
./postcode_crawl-x86_64-unknown-linux-musl --help
```

**Expected Output:**
- Help text showing CLI options
- No errors about missing dependencies
- Confirms binary is executable and statically linked

### Testing Updated Check Workflow

**Manual Trigger Test:**
1. After successful binary release, go to Actions tab
2. Select checkupdate.yml workflow
3. Click "Run workflow" (workflow_dispatch)
4. Monitor execution

**Verification Points:**
- [ ] Binary downloads without errors
- [ ] chmod +x succeeds
- [ ] Binary runs and downloads postcode data
- [ ] Data is extracted successfully
- [ ] PostgreSQL dump is created
- [ ] MySQL dump is created
- [ ] SQLite database is created
- [ ] Data release is created
- [ ] All assets upload successfully

**Weekly Schedule Test:**
- Wait for next scheduled run (Monday 2 AM UTC)
- Verify it runs automatically with downloaded binary
- Check data release is created as expected

### Rollback Plan

If issues are discovered:

1. **Immediate Rollback:**
   - Revert checkupdate.yml to build locally
   - Push revert commit
   - Workflow continues working with local builds

2. **Fix Issues:**
   - Debug the problem
   - Fix release workflow or checkupdate workflow
   - Create new binary release if needed

3. **Re-deploy:**
   - Switch checkupdate.yml back to download mode
   - Verify fixed version works

## Implementation Checklist

- [ ] Create `.github/workflows/release.yml`
  - [ ] Configure tag trigger
  - [ ] Set up build matrix
  - [ ] Add Rust setup with musl target
  - [ ] Add musl-tools installation
  - [ ] Add cargo build command
  - [ ] Configure release creation
  - [ ] Add binary upload step

- [ ] Update `.github/workflows/checkupdate.yml`
  - [ ] Remove "Install unar package" step
  - [ ] Remove "Setup Rust" step
  - [ ] Remove "Build postcode crawler" step
  - [ ] Add "Download postcode_crawl binary" step
  - [ ] Update binary path in "Check for updates" step
  - [ ] Update binary path in "Run postcode crawler" step

- [ ] Create initial release
  - [ ] Push v0.1.0 tag
  - [ ] Verify release workflow succeeds
  - [ ] Verify binary is downloadable

- [ ] Test updated workflow
  - [ ] Manually trigger checkupdate.yml
  - [ ] Verify end-to-end flow works
  - [ ] Verify data release is created

- [ ] Document
  - [ ] Update README with new release process
  - [ ] Document how to create new binary releases
  - [ ] Document how to add new platforms to matrix

## Future Enhancements

### Multi-Platform Support

When ready to add more platforms, update the matrix in release.yml:

```yaml
strategy:
  matrix:
    include:
      - target: x86_64-unknown-linux-musl
        os: ubuntu-latest
      - target: x86_64-apple-darwin
        os: macos-latest
      - target: x86_64-pc-windows-msvc
        os: windows-latest
```

Each platform will:
- Build automatically
- Upload its binary with platform-specific name
- Be available in the same release

### Smart Binary Selection

Currently checkupdate.yml hardcodes the Linux musl binary. If multi-platform releases are added, could detect platform:

```yaml
- name: Download postcode_crawl binary
  run: |
    PLATFORM="x86_64-unknown-linux-musl"  # Could detect dynamically
    wget -O ./work/postcode_crawl \
      https://github.com/${{ github.repository }}/releases/latest/download/postcode_crawl-${PLATFORM}
    chmod +x ./work/postcode_crawl
```

### Binary Checksums

Add checksum verification for additional security:

1. release.yml generates checksums
2. Uploads checksums.txt alongside binaries
3. checkupdate.yml downloads and verifies checksum before use

### Automated Testing

Add automated testing to release workflow:
- Run binary with --help
- Run binary on test data
- Verify output format
- Only create release if tests pass

## Dependencies

**External Actions:**
- `actions/checkout@v4` - Repository checkout
- `actions-rs/toolchain@v1` - Rust toolchain setup
- `softprops/action-gh-release@v1` or similar - Release creation

**System Requirements:**
- Ubuntu runners for Linux builds
- musl-tools package
- wget for binary downloads

**Repository Permissions:**
- Workflows need write permissions to create releases
- GITHUB_TOKEN automatically provided by Actions

## Non-Goals

- Building binaries for architectures other than x86_64 initially
- Supporting non-Linux platforms in first version
- Maintaining multiple binary versions simultaneously
- Binary signing or notarization (could be future enhancement)

## Success Criteria

1. release.yml successfully builds and releases binary on tag push
2. checkupdate.yml successfully downloads and uses released binary
3. Weekly data updates complete without building Rust code
4. CI time for data updates reduced by ~2-3 minutes (Rust build time)
5. Binary releases are independently versioned from data releases
6. Architecture supports adding new platforms without major refactoring
