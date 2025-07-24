# Korean Postcode Data Crawler

A Rust-based tool for downloading, parsing, and exporting Korean postcode data from the Korea Post website.

## Features

- Downloads the latest Korean postcode data from Korea Post (우정사업본부)
- Parses Korean text files encoded in EUC-KR
- Generates structured database exports in multiple formats:
  - PostgreSQL SQL dump
  - MySQL SQL dump  
  - SQLite database
- Automated daily updates via GitHub Actions
- Hierarchical table structure following Korean administrative divisions

## Usage

### Building

```bash
cargo build --release
```

### Running the Crawler

```bash
# Basic usage with default output directory
cargo run --bin postcode_crawl

# Specify custom output directory
cargo run --bin postcode_crawl -- --output-dir /path/to/output

# Keep downloaded files for debugging
cargo run --bin postcode_crawl -- --keep-files

# Force re-download even if ZIP file exists
cargo run --bin postcode_crawl -- --force-download

# Combine options
cargo run --bin postcode_crawl -- --output-dir ./data --keep-files --force-download

# Show help
cargo run --bin postcode_crawl -- --help
```

**Note**: The crawler automatically reuses existing files in the `./work/` directory:
- `./work/zipcode_DB.zip` - Downloaded ZIP file
- `./work/zipcode_DB/` - Extracted directory

This makes development and testing faster. Use `--force-download` to override this behavior.

### Prerequisites

The crawler requires the `unar` utility to extract Korean-encoded ZIP files:

```bash
# Ubuntu/Debian
sudo apt-get install unar

# macOS
brew install unar

# Arch Linux
sudo pacman -S unarchiver
```

## Database Schema

The generated databases follow a hierarchical structure reflecting Korean administrative divisions:

### Main Tables

- `pcode` - States/provinces (시도)
- `pcode_{state_no}` - Cities within each state (시군구)  
- `pcode_{state_no}{city_no}` - Districts within each city (읍면동)
- `pcode_{state_no}{city_no}S` - Streets within each district (도로명)
- `pcode_{state_no}{city_no}A` - Address information (주소)
- `pcode_{state_no}{city_no}{district_no}` - Building information (건물)

### Code Parsing

The crawler parses the following embedded codes according to Korean address standards:

- **Street Code (도로명코드)**: State (2) + City (3) + Hierarchy (1) + Street Order (6)
- **District Code (법정동코드)**: State (2) + City (3) + District (2) + Ri (3)  
- **Building Code (건물관리번호)**: State (2) + City (3) + District (2) + Sub (1) + Ri (2) + Mountain (1) + Lot Main (4) + Lot Sub (4) + Building Serial (6)

## Automation

The project includes GitHub Actions workflow (`.github/workflows/checkupdate.yml`) that:

1. Runs daily to check for updates on the Korea Post website
2. Downloads and processes new data if changes are detected
3. Creates GitHub releases with compressed database files
4. Commits the update timestamp back to the repository

## Data Source

Data is sourced from the official Korea Post website:
- Update check: https://www.epost.go.kr/search/zipcode/areacdAddressDown.jsp
- Download URL: https://www.epost.go.kr/search/areacd/zipcode_DB.zip

## Examples

Examples for using postcode data in web applications:
- [React Daum Postcode](https://github.com/kmsbernard/react-daum-postcode)
- [React Daum Postcode (Actbase)](https://github.com/actbase/react-daum-postcode#readme)
- [Vue Daum Postcode](https://github.com/wan2land/vue-daum-postcode#readme)

## Future Enhancements

- Convert data to WebAssembly compatible formats:
  - PGlite WASM
  - SQLite3 WASM  
  - Turso WASM
- Framework integration examples for:
  - SolidJS
  - React
  - Alpine.js
  - Svelte
  - Vue

## License

This project is available under the MIT License. See the LICENSE-MIT file for details.

The postcode data itself is provided by Korea Post and subject to their terms of use.
