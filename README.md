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
- Intelligent deduplication eliminates redundant data across source files

## Performance & File Sizes

The crawler uses incremental processing with intelligent deduplication to minimize output sizes. Both full and minimal schema versions are provided:

### Full Schema (with English columns)

| Format | File Size | Filename | Description |
|--------|-----------|----------|-------------|
| PostgreSQL | ~43 MB | `postcode_pgsql_full.sql` | Complete SQL dump with all fields |
| MySQL | ~43 MB | `postcode_mysql_full.sql` | Complete SQL dump with all fields |
| SQLite | ~55 MB | `postcode_sqlite_full.db` | Complete binary database |

### Minimal Schema (Korean-only, optimized)

| Format | File Size | Filename | Description |
|--------|-----------|----------|-------------|
| PostgreSQL | ~30 MB | `postcode_pgsql_minimal.sql` | Removes *_en, district_order, generated columns |
| MySQL | ~30 MB | `postcode_mysql_minimal.sql` | Removes *_en, district_order, generated columns |
| SQLite | ~42 MB | `postcode_sqlite_minimal.db` | Removes *_en, district_order |

**Minimal Schema Optimization:**
- 30% reduction for PostgreSQL/MySQL (43 MB → 30 MB)
- 24% reduction for SQLite (55 MB → 42 MB)
- Removes: English columns (*_en), district_order, generated columns
- Preserves: All Korean data needed for address search and reconstruction

**Deduplication Impact:**
- 73% reduction from naive incremental export (164 MB → 43 MB)
- Zero duplicate INSERT statements
- Composite key deduplication on buildings (postcode + building_name)
- Efficient memory usage with HashSet-based tracking

### Minimal Schema Details

The minimal schema removes unnecessary columns while preserving all functionality for Korean address search:

**Removed Columns:**
- `*_en` - English translations (state_en, city_en, district_en, street_en)
- `district_order` - Internal sequence number (읍면동일련번호)
- Generated columns (PostgreSQL/MySQL only) - Can be extracted from codes in queries

**Preserved Columns:**
All Korean language fields required for:
1. Street + building number search (장군봉7길 37)
2. Building name search (커렌시아)
3. Dong + land lot number search (청룡동 1529-39)

**Output Format:**
- Postcode (우편번호)
- Road address: State + City + District + Street + Building # + Building name
- Land lot address: State + City + District + Dong + Lot # + Building name

## Usage

### Building

```bash
cargo build --release
```

### Running the Crawler

```bash
# Basic usage with default output directory
cargo run --bin postcode_crawl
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

The generated databases follow a hierarchical structure reflecting Korean administrative divisions. **Note:** PostgreSQL and MySQL use normalized schema, while SQLite uses dynamic table names.

### PostgreSQL & MySQL Schema (Normalized)

PostgreSQL and MySQL exports use a normalized structure with separate tables for each administrative level:

```
pcode (states/provinces)
├── pcode_city (cities)
│   ├── pcode_district (districts)
│   ├── pcode_street (streets)
│   ├── pcode_address (addresses)
│   └── pcode_building (buildings)
```

#### Table Schemas

**1. States Table: `pcode`**
```sql
CREATE TABLE pcode (
    state_no INTEGER PRIMARY KEY,
    state VARCHAR(255) NOT NULL,
    state_en VARCHAR(255) NOT NULL
);
```
**Example:** `(11, '서울특별시', 'Seoul')`

**2. Cities Table: `pcode_city`**
```sql
CREATE TABLE pcode_city (
    city_no INTEGER PRIMARY KEY,
    state_no INTEGER,
    city VARCHAR(255) NOT NULL,
    city_en VARCHAR(255) NOT NULL,
    FOREIGN KEY (state_no) REFERENCES pcode(state_no)
);
```
**Example:** `(110, 11, '종로구', 'Jongno-gu')`

**3. Districts Table: `pcode_district`**
```sql
CREATE TABLE pcode_district (
    district_no INTEGER PRIMARY KEY,
    city_no INTEGER,
    district VARCHAR(255) NOT NULL,
    district_en VARCHAR(255) NOT NULL,
    FOREIGN KEY (city_no) REFERENCES pcode_city(city_no)
);
```
**Example:** `(51, 110, '청운동', 'Cheongun-dong')`

**4. Streets Table: `pcode_street`**
```sql
CREATE TABLE pcode_street (
    street_no VARCHAR(255) PRIMARY KEY,
    district_no VARCHAR(255),
    street VARCHAR(255) NOT NULL,
    street_en VARCHAR(255) NOT NULL
);
```
**Example:** `('1114010100', '1114010100', '사직로', 'Sajik-ro')`

**5. Addresses Table: `pcode_address`**
```sql
CREATE TABLE pcode_address (
    postcode VARCHAR(10) PRIMARY KEY,
    street_no VARCHAR(255),
    street_address VARCHAR(255) NOT NULL,
    street_address_en VARCHAR(255) NOT NULL
);
```
**Example:** `('03044', '1114010100', '청운동', 'Cheongun-dong')`

**6. Buildings Table: `pcode_building`**
```sql
CREATE TABLE pcode_building (
    building_id INTEGER AUTO_INCREMENT PRIMARY KEY,
    postcode VARCHAR(10),
    building_name VARCHAR(255) NOT NULL,
    building_name_en VARCHAR(255) NOT NULL,
    FOREIGN KEY (postcode) REFERENCES pcode_address(postcode)
);
```
**Example:** `(1, '03044', '종로구청', 'Jongno-gu Office')`

#### Comprehensive View: `v_address_full`

For easier querying, PostgreSQL and MySQL exports include a view that joins all tables:

```sql
CREATE VIEW v_address_full AS
SELECT 
    s.state_no, s.state, s.state_en,
    c.city_no, c.city, c.city_en,
    d.district_no, d.district, d.district_en,
    st.street_no, st.street, st.street_en,
    a.postcode, a.street_address, a.street_address_en,
    b.building_id, b.building_name, b.building_name_en
FROM pcode s
LEFT JOIN pcode_city c ON s.state_no = c.state_no
LEFT JOIN pcode_district d ON c.city_no = d.city_no
LEFT JOIN pcode_street st ON d.district_no = st.district_no
LEFT JOIN pcode_address a ON st.street_no = a.street_no
LEFT JOIN pcode_building b ON a.postcode = b.postcode;
```

**Usage Example:**
```sql
-- Find all addresses in Seoul (state_no = 11)
SELECT * FROM v_address_full WHERE state_no = 11;

-- Search by postcode
SELECT * FROM v_address_full WHERE postcode = '03044';

-- Find buildings in a specific city
SELECT building_name, street_address, postcode 
FROM v_address_full 
WHERE city = '종로구';
```

### SQLite Schema (Dynamic Table Names)

SQLite exports use dynamic table names based on geographic codes instead of normalized tables:

**States Table: `pcode`**
- Same structure as PostgreSQL/MySQL
- Contains state/province information

**Dynamic Tables:**
- `pcode_{state_no}{city_no}S` - Streets (e.g., `pcode_11110S` for Seoul Jongno streets)
- `pcode_{state_no}{city_no}A` - Addresses (e.g., `pcode_11110A` for Seoul Jongno addresses)
- `pcode_{state_no}{city_no}{district_no}` - Buildings (e.g., `pcode_1111010` for Cheongun-dong buildings)

**Example tables in SQLite:**
```
pcode            -- States/provinces (normalized)
pcode_11110S     -- Streets in Seoul Jongno
pcode_11110A     -- Addresses in Seoul Jongno  
pcode_1111010    -- Buildings in Cheongun-dong
pcode_1111011    -- Buildings in Hyoja-dong
...
```

This structure reduces the number of joins needed but creates many tables.

### Code Parsing Standards

The crawler parses embedded codes according to Korean address standards:

- **Street Code (도로명코드)**: State (2) + City (3) + Hierarchy (1) + Street Order (6)
  - Example: `1114010100` = Seoul (11) + Jongno-gu (140) + Hierarchy (1) + Street (0100)
  
- **District Code (법정동코드)**: State (2) + City (3) + District (2) + Ri (3)
  - Example: `1114010100` = Seoul (11) + Jongno-gu (140) + Cheongun-dong (10) + Ri (100)
  
- **Building Code (건물관리번호)**: State (2) + City (3) + District (2) + Sub (1) + Ri (2) + Mountain (1) + Lot Main (4) + Lot Sub (4) + Building Serial (6)
  - Example: Full 25-digit code identifying unique building location

### Data Integrity

- **Primary Keys**: Ensure uniqueness at each level
- **Foreign Keys**: Maintain referential integrity between tables (PostgreSQL/MySQL only)
- **Deduplication**: Automatic removal of duplicate entries during incremental processing
- **Conflict Resolution**: 
  - PostgreSQL: `ON CONFLICT DO NOTHING`
  - MySQL: `INSERT IGNORE`
  - SQLite: `INSERT OR REPLACE`

**Performance:** Indexes are created on `postcode` columns for faster lookups.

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
