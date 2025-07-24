# Example usage of the Korean Postcode Crawler

## Quick Start

1. Install dependencies:
```bash
# Ubuntu/Debian
sudo apt-get update && sudo apt-get install -y unar

# macOS
brew install unar
```

2. Build the project:
```bash
cargo build --release
```

3. Run the crawler:
```bash
./target/release/postcode_crawl
```

**Development tip**: The crawler automatically reuses existing files in the work directory:
- If `./work/zipcode_DB.zip` exists, it won't download again
- If `./work/zipcode_DB/` directory exists with content, it won't extract again
- Use `--force-download` to override this behavior

```bash
# Force fresh download and extraction
./target/release/postcode_crawl --force-download

# Keep files for inspection (files remain in ./work/ directory)
./target/release/postcode_crawl --keep-files
```

This will:
- Create a `./work/` directory for temporary files
- Download the latest postcode data from Korea Post to `./work/zipcode_DB.zip`
- Extract and parse the Korean text files from `./work/zipcode_DB/`
- Generate database exports in `./exports/` directory:
  - `postcode_pg.sql` - PostgreSQL dump
  - `postcode_mysql.sql` - MySQL dump
  - `postcode.db` - SQLite database

## Database Structure Example

After running the crawler, you'll get tables like:

```sql
-- State/Province table
CREATE TABLE pcode (
    state_no INTEGER PRIMARY KEY,
    state VARCHAR(255) NOT NULL,      -- 서울특별시, 부산광역시, etc.
    state_en VARCHAR(255) NOT NULL    -- Seoul, Busan, etc.
);

-- City table for state 11 (Seoul)
CREATE TABLE pcode_11 (
    city_no INTEGER PRIMARY KEY,
    city VARCHAR(255) NOT NULL,       -- 종로구, 중구, etc.
    city_en VARCHAR(255) NOT NULL     -- Jongno-gu, Jung-gu, etc.
);

-- District table for state 11, city 110 (Seoul Jongno-gu)
CREATE TABLE pcode_11110 (
    district_no INTEGER PRIMARY KEY,
    district VARCHAR(255) NOT NULL,   -- 사직동, 삼청동, etc.
    district_en VARCHAR(255) NOT NULL -- Sajik-dong, Samcheong-dong, etc.
);

-- Streets table for Seoul Jongno-gu
CREATE TABLE pcode_11110S (
    street_code VARCHAR(255) PRIMARY KEY,
    street VARCHAR(255) NOT NULL,     -- 세종대로, 종로, etc.
    street_en VARCHAR(255) NOT NULL,  -- Sejong-daero, Jongno, etc.
    postcode VARCHAR(10) NOT NULL,    -- 03141, 03142, etc.
    district_code VARCHAR(255) NOT NULL
);
```

## Testing with SQLite

You can immediately test the generated SQLite database:

```bash
# Install sqlite3 if not already installed
sudo apt-get install sqlite3

# Open the database
sqlite3 ./exports/postcode.db

# Run some queries
.tables
SELECT * FROM pcode LIMIT 5;
SELECT COUNT(*) FROM pcode_11;
```

## Environment Variables

Set log level for more detailed output:

```bash
RUST_LOG=debug ./target/release/postcode_crawl
```

## Troubleshooting

If you encounter encoding issues, ensure your system supports EUC-KR encoding:

```bash
# Check available locales
locale -a | grep ko

# If Korean locale is missing, install it
sudo apt-get install language-pack-ko
```
