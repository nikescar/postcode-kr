use anyhow::{Result, Context};
use log::info;
use std::path::PathBuf;
use std::process::Command;
use std::collections::HashSet;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use futures_util::StreamExt;
use chrono;

use crate::parser::{StreamingParser, PostcodeData, merge_parsed_chunks};
use crate::database::{DatabaseExporter, PostgreSQLExporter, MySQLExporter, SQLiteExporter};

pub struct PostcodeCrawler {
    output_dir: String,
    work_dir: PathBuf,
    // Deduplication tracking for incremental exports
    exported_states: HashSet<u8>,
    exported_cities: HashSet<(u8, u16)>,
    exported_districts: HashSet<(u8, u16, u8)>,
    exported_streets: HashSet<String>,
    exported_addresses: HashSet<String>,
    exported_buildings: HashSet<String>,
}

impl PostcodeCrawler {
    pub fn new(output_dir: String) -> Self {
        Self {
            output_dir,
            work_dir: PathBuf::from("./work"),
            exported_states: HashSet::new(),
            exported_cities: HashSet::new(),
            exported_districts: HashSet::new(),
            exported_streets: HashSet::new(),
            exported_addresses: HashSet::new(),
            exported_buildings: HashSet::new(),
        }
    }

    /// For testing purposes - set custom work directory
    pub fn with_work_dir(output_dir: String, work_dir: PathBuf) -> Self {
        Self {
            output_dir,
            work_dir,
            exported_states: HashSet::new(),
            exported_cities: HashSet::new(),
            exported_districts: HashSet::new(),
            exported_streets: HashSet::new(),
            exported_addresses: HashSet::new(),
            exported_buildings: HashSet::new(),
        }
    }

    /// Reset deduplication tracking (call before starting a new export type)
    fn reset_deduplication_tracking(&mut self) {
        self.exported_states.clear();
        self.exported_cities.clear();
        self.exported_districts.clear();
        self.exported_streets.clear();
        self.exported_addresses.clear();
        self.exported_buildings.clear();
    }

    pub async fn download_postcode_data(&self, force_download: bool) -> Result<()> {
        let url = "https://www.epost.go.kr/search/areacd/zipcode_DB.zip";
        
        // Create work directory if it doesn't exist
        fs::create_dir_all(&self.work_dir).await
            .context("Failed to create work directory")?;
            
        let file_path = self.work_dir.join("zipcode_DB.zip");

        // Check if file already exists and force download is not requested
        if file_path.exists() && !force_download {
            info!("Using existing ZIP file: {}", file_path.display());
            return Ok(());
        }

        if force_download && file_path.exists() {
            info!("Force download requested, removing existing file");
            fs::remove_file(&file_path).await.ok(); // Ignore error if file doesn't exist
        }

        info!("Downloading from: {}", url);

        let response = reqwest::get(url)
            .await
            .context("Failed to download postcode data")?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!("Failed to download: HTTP {}", response.status()));
        }

        let mut file = fs::File::create(&file_path)
            .await
            .context("Failed to create zip file")?;

        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("Failed to read chunk")?;
            file.write_all(&chunk)
                .await
                .context("Failed to write chunk")?;
        }

        info!("Downloaded: {}", file_path.display());
        Ok(())
    }

    pub async fn extract_postcode_data(&self) -> Result<()> {
        let zip_path = self.work_dir.join("zipcode_DB.zip");
        let extract_dir = self.work_dir.join("zipcode_DB");
        
        if !zip_path.exists() {
            return Err(anyhow::anyhow!("zipcode_DB.zip not found in work directory"));
        }

        // Check if extraction directory already exists and has content
        if extract_dir.exists() {
            let mut entries = fs::read_dir(&extract_dir).await?;
            if entries.next_entry().await?.is_some() {
                info!("Using existing extracted directory: {}", extract_dir.display());
                return Ok(());
            }
        }

        // Try unar first (Linux), fall back to unzip (universal)
        let extraction_result = Command::new("unar")
            .args(&["-o", self.work_dir.to_str().unwrap(), zip_path.to_str().unwrap()])
            .output();

        let output = match extraction_result {
            Ok(output) if output.status.success() => {
                info!("Extraction completed with unar");
                return Ok(());
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                info!("unar failed ({}), trying unzip...", stderr);

                // Try unzip as fallback (standard on most Unix systems)
                Command::new("unzip")
                    .args(&["-o", "-d", extract_dir.to_str().unwrap(), zip_path.to_str().unwrap()])
                    .output()
                    .context("Failed to run unzip command")?
            }
            Err(_) => {
                info!("unar not found, trying unzip...");

                // Try unzip as fallback - extract to zipcode_DB subdirectory
                Command::new("unzip")
                    .args(&["-o", "-d", extract_dir.to_str().unwrap(), zip_path.to_str().unwrap()])
                    .output()
                    .context("Failed to run unzip command")?
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(anyhow::anyhow!("Extraction failed:\nSTDERR: {}\nSTDOUT: {}", stderr, stdout));
        }

        info!("Extraction completed");
        Ok(())
    }

    fn merge_postcode_data(shared: &mut PostcodeData, local: PostcodeData) -> Result<()> {
        // Merge states
        for (key, value) in local.states {
            shared.states.insert(key, value);
        }

        // Merge cities
        for (key, value) in local.cities {
            shared.cities.insert(key, value);
        }

        // Merge districts
        for (key, value) in local.districts {
            shared.districts.insert(key, value);
        }

        // Merge streets
        for (key, value) in local.streets {
            shared.streets.insert(key, value);
        }

        // Merge addresses
        for (key, value) in local.addresses {
            shared.addresses.insert(key, value);
        }

        // Merge buildings (each key can have multiple values)
        for (key, values) in local.buildings {
            shared.buildings.entry(key).or_insert_with(Vec::new).extend(values);
        }

        Ok(())
    }

    pub async fn create_postgresql_dump(&self, data: &PostcodeData) -> Result<()> {
        let output_path = PathBuf::from(&self.output_dir).join("postcode_pg.sql");
        let exporter = PostgreSQLExporter::new();
        exporter.export(data, &output_path, false).await?;
        info!("PostgreSQL dump created: {}", output_path.display());
        Ok(())
    }

    pub async fn create_mysql_dump(&self, data: &PostcodeData) -> Result<()> {
        let output_path = PathBuf::from(&self.output_dir).join("postcode_mysql.sql");
        let exporter = MySQLExporter::new();
        exporter.export(data, &output_path, false).await?;
        info!("MySQL dump created: {}", output_path.display());
        Ok(())
    }

    pub async fn create_sqlite_database(&self, data: &PostcodeData) -> Result<()> {
        let output_path = PathBuf::from(&self.output_dir).join("postcode.db");
        let exporter = SQLiteExporter::new();
        exporter.export(data, &output_path, false).await?;
        info!("SQLite database created: {}", output_path.display());
        Ok(())
    }

    pub async fn cleanup(&self) -> Result<()> {
        let items_to_remove = vec![
            self.work_dir.clone(),
        ];

        for item in items_to_remove {
            if item.exists() {
                if item.is_dir() {
                    fs::remove_dir_all(&item).await.with_context(|| {
                        format!("Failed to remove directory: {}", item.display())
                    })?;
                } else {
                    fs::remove_file(&item).await.with_context(|| {
                        format!("Failed to remove file: {}", item.display())
                    })?;
                }
                info!("Removed: {}", item.display());
            }
        }

        Ok(())
    }

    /// Process files one at a time and append to SQL export after each file
    pub async fn parse_and_export_postgresql_incremental(&mut self, sql_path: &PathBuf, minimal: bool) -> Result<()> {
        // Reset deduplication tracking for this export
        self.reset_deduplication_tracking();

        let zipcode_dir = self.work_dir.join("zipcode_DB");

        if !zipcode_dir.exists() {
            return Err(anyhow::anyhow!("zipcode_DB directory not found in work directory"));
        }

        // Collect all txt files first
        let mut txt_files = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;
        
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                txt_files.push(path);
            }
        }

        if txt_files.is_empty() {
            return Ok(());
        }

        info!("Found {} txt files to process incrementally", txt_files.len());

        // Create/truncate the output file and write header
        let exporter = PostgreSQLExporter::new();
        self.write_postgresql_header(&exporter, sql_path).await?;

        // Process each file and append to SQL
        for (index, file_path) in txt_files.iter().enumerate() {
            info!("Processing file {}/{}: {}", index + 1, txt_files.len(), file_path.display());
            
            // Parse single file
            let streaming_parser = StreamingParser::new(Some(1000), None);
            let file_chunks = streaming_parser.parse_file_chunked(file_path).await
                .with_context(|| format!("Failed to parse file: {}", file_path.display()))?;
            
            // Merge chunks from this file
            let file_data = merge_parsed_chunks(file_chunks);
            
            // Debug: Log what data we got from this file
            info!("File {} data summary: {} states, {} cities, {} districts, {} streets, {} addresses, {} buildings", 
                file_path.file_name().unwrap_or_default().to_string_lossy(),
                file_data.states.len(),
                file_data.cities.len(), 
                file_data.districts.len(),
                file_data.streets.len(),
                file_data.addresses.len(),
                file_data.buildings.len());
            
            // Append SQL for this file's data (only if there's data)
            if !file_data.states.is_empty() || !file_data.cities.is_empty() || !file_data.districts.is_empty() 
                || !file_data.streets.is_empty() || !file_data.addresses.is_empty() || !file_data.buildings.is_empty() {
                
                info!("Generating and appending SQL for file: {}", file_path.display());
                self.append_postgresql_data(&exporter, sql_path, &file_data, minimal).await?;
                info!("Successfully appended SQL data for file: {}", file_path.display());
            } else {
                info!("No data found in file: {}", file_path.display());
            }
            
            info!("Completed processing file {}/{}: {}", index + 1, txt_files.len(), file_path.display());
        }

        // Write footer
        self.write_sql_footer(sql_path).await?;

        info!("Incremental PostgreSQL export completed successfully");
        Ok(())
    }

    /// Process files one at a time and append to MySQL export after each file
    pub async fn parse_and_export_mysql_incremental(&mut self, sql_path: &PathBuf, minimal: bool) -> Result<()> {
        // Reset deduplication tracking for this export
        self.reset_deduplication_tracking();

        let zipcode_dir = self.work_dir.join("zipcode_DB");

        if !zipcode_dir.exists() {
            return Err(anyhow::anyhow!("zipcode_DB directory not found in work directory"));
        }

        // Collect all txt files first
        let mut txt_files = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;
        
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                txt_files.push(path);
            }
        }

        if txt_files.is_empty() {
            return Ok(());
        }

        info!("Found {} txt files to process incrementally", txt_files.len());

        // Create/truncate the output file and write header
        let exporter = MySQLExporter::new();
        self.write_mysql_header(&exporter, sql_path).await?;

        // Process each file and append to SQL
        for (index, file_path) in txt_files.iter().enumerate() {
            info!("Processing file {}/{}: {}", index + 1, txt_files.len(), file_path.display());
            
            // Parse single file
            let streaming_parser = StreamingParser::new(Some(1000), None);
            let file_chunks = streaming_parser.parse_file_chunked(file_path).await
                .with_context(|| format!("Failed to parse file: {}", file_path.display()))?;
            
            // Merge chunks from this file
            let file_data = merge_parsed_chunks(file_chunks);
            
            // Debug: Log what data we got from this file
            info!("File {} data summary: {} states, {} cities, {} districts, {} streets, {} addresses, {} buildings", 
                file_path.file_name().unwrap_or_default().to_string_lossy(),
                file_data.states.len(),
                file_data.cities.len(), 
                file_data.districts.len(),
                file_data.streets.len(),
                file_data.addresses.len(),
                file_data.buildings.len());
            
            // Append SQL for this file's data (only if there's data)
            if !file_data.states.is_empty() || !file_data.cities.is_empty() || !file_data.districts.is_empty() 
                || !file_data.streets.is_empty() || !file_data.addresses.is_empty() || !file_data.buildings.is_empty() {
                
                info!("Generating and appending SQL for file: {}", file_path.display());
                self.append_mysql_data(&exporter, sql_path, &file_data, minimal).await?;
                info!("Successfully appended SQL data for file: {}", file_path.display());
            } else {
                info!("No data found in file: {}", file_path.display());
            }
            
            info!("Completed processing file {}/{}: {}", index + 1, txt_files.len(), file_path.display());
        }

        // Write footer
        self.write_sql_footer(sql_path).await?;

        info!("Incremental MySQL export completed successfully");
        Ok(())
    }

    /// Process files one at a time and update SQLite database after each file
    pub async fn parse_and_export_sqlite_incremental(&mut self, db_path: &PathBuf, minimal: bool) -> Result<()> {
        // Reset deduplication tracking for this export (though SQLite uses INSERT OR REPLACE)
        self.reset_deduplication_tracking();

        let zipcode_dir = self.work_dir.join("zipcode_DB");

        if !zipcode_dir.exists() {
            return Err(anyhow::anyhow!("zipcode_DB directory not found in work directory"));
        }

        // Collect all txt files first
        let mut txt_files = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;
        
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                txt_files.push(path);
            }
        }

        if txt_files.is_empty() {
            return Ok(());
        }

        info!("Found {} txt files to process incrementally", txt_files.len());

        let exporter = SQLiteExporter::new();
        
        // Initialize database with empty data (creates tables)
        let empty_data = PostcodeData::default();
        exporter.export(&empty_data, db_path, minimal).await?;

        // Process each file and append to database
        for (index, file_path) in txt_files.iter().enumerate() {
            info!("Processing file {}/{}: {}", index + 1, txt_files.len(), file_path.display());
            
            // Parse single file
            let streaming_parser = StreamingParser::new(Some(1000), None);
            let file_chunks = streaming_parser.parse_file_chunked(file_path).await
                .with_context(|| format!("Failed to parse file: {}", file_path.display()))?;
            
            // Merge chunks from this file
            let file_data = merge_parsed_chunks(file_chunks);
            
            // Insert data into existing database
            self.insert_sqlite_data_incremental(&exporter, db_path, &file_data, minimal).await?;
            
            info!("Completed and exported file {}/{}: {}", index + 1, txt_files.len(), file_path.display());
        }

        info!("Incremental SQLite export completed successfully");
        Ok(())
    }

    // Helper methods for incremental export
    async fn write_postgresql_header(&self, _exporter: &PostgreSQLExporter, sql_path: &PathBuf) -> Result<()> {
        // Generate header with table structure
        let header_sql = self.generate_postgresql_header();
        
        fs::write(sql_path, header_sql).await
            .with_context(|| format!("Failed to write SQL header to {}", sql_path.display()))?;
        Ok(())
    }

    async fn write_mysql_header(&self, _exporter: &MySQLExporter, sql_path: &PathBuf) -> Result<()> {
        // Generate header with table structure
        let header_sql = self.generate_mysql_header();
        
        fs::write(sql_path, header_sql).await
            .with_context(|| format!("Failed to write SQL header to {}", sql_path.display()))?;
        Ok(())
    }

    fn generate_postgresql_header(&self) -> String {
        let mut sql = String::new();
        
        sql.push_str("-- PostgreSQL dump for Korean postcode data\n");
        sql.push_str("-- Generated with incremental processing\n\n");
        
        // Create tables
        sql.push_str("DROP TABLE IF EXISTS pcode CASCADE;\n");
        sql.push_str("CREATE TABLE pcode (\n");
        sql.push_str("    state_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state VARCHAR(255) NOT NULL,\n");
        sql.push_str("    state_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        sql.push_str("DROP TABLE IF EXISTS pcode_city CASCADE;\n");
        sql.push_str("CREATE TABLE pcode_city (\n");
        sql.push_str("    city_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state_no INTEGER REFERENCES pcode(state_no),\n");
        sql.push_str("    city VARCHAR(255) NOT NULL,\n");
        sql.push_str("    city_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        sql.push_str("DROP TABLE IF EXISTS pcode_district CASCADE;\n");
        sql.push_str("CREATE TABLE pcode_district (\n");
        sql.push_str("    district_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    city_no INTEGER REFERENCES pcode_city(city_no),\n");
        sql.push_str("    district VARCHAR(255) NOT NULL,\n");
        sql.push_str("    district_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        sql.push_str("DROP TABLE IF EXISTS pcode_street CASCADE;\n");
        sql.push_str("CREATE TABLE pcode_street (\n");
        sql.push_str("    street_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    district_no INTEGER REFERENCES pcode_district(district_no),\n");
        sql.push_str("    street VARCHAR(255) NOT NULL,\n");
        sql.push_str("    street_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        sql.push_str("DROP TABLE IF EXISTS pcode_address CASCADE;\n");
        sql.push_str("CREATE TABLE pcode_address (\n");
        sql.push_str("    postcode VARCHAR(10) PRIMARY KEY,\n");
        sql.push_str("    street_no INTEGER REFERENCES pcode_street(street_no),\n");
        sql.push_str("    street_address VARCHAR(255) NOT NULL,\n");
        sql.push_str("    street_address_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        sql.push_str("DROP TABLE IF EXISTS pcode_building CASCADE;\n");
        sql.push_str("CREATE TABLE pcode_building (\n");
        sql.push_str("    building_id SERIAL PRIMARY KEY,\n");
        sql.push_str("    postcode VARCHAR(10) REFERENCES pcode_address(postcode),\n");
        sql.push_str("    street_code VARCHAR(255),\n");
        sql.push_str("    building_main VARCHAR(255),\n");
        sql.push_str("    building_sub VARCHAR(255),\n");
        sql.push_str("    building_code VARCHAR(255) NOT NULL,\n");
        sql.push_str("    building_name VARCHAR(255) NOT NULL,\n");
        sql.push_str("    building_name_en VARCHAR(255) NOT NULL,\n");
        sql.push_str("    mountain VARCHAR(255),\n");
        sql.push_str("    ground_main VARCHAR(255),\n");
        sql.push_str("    district_order VARCHAR(255),\n");
        sql.push_str("    ground_sub VARCHAR(255)\n");
        sql.push_str(");\n\n");

        // Create comprehensive view joining all tables
        sql.push_str("-- Create view for complete address information\n");
        sql.push_str("DROP VIEW IF EXISTS v_address_full CASCADE;\n");
        sql.push_str("CREATE VIEW v_address_full AS\n");
        sql.push_str("SELECT \n");
        sql.push_str("    s.state_no,\n");
        sql.push_str("    s.state,\n");
        sql.push_str("    s.state_en,\n");
        sql.push_str("    c.city_no,\n");
        sql.push_str("    c.city,\n");
        sql.push_str("    c.city_en,\n");
        sql.push_str("    d.district_no,\n");
        sql.push_str("    d.district,\n");
        sql.push_str("    d.district_en,\n");
        sql.push_str("    st.street_no,\n");
        sql.push_str("    st.street,\n");
        sql.push_str("    st.street_en,\n");
        sql.push_str("    a.postcode,\n");
        sql.push_str("    a.street_address,\n");
        sql.push_str("    a.street_address_en,\n");
        sql.push_str("    b.building_id,\n");
        sql.push_str("    b.street_code AS building_street_code,\n");
        sql.push_str("    b.building_main,\n");
        sql.push_str("    b.building_sub,\n");
        sql.push_str("    b.building_code,\n");
        sql.push_str("    b.building_name,\n");
        sql.push_str("    b.building_name_en,\n");
        sql.push_str("    b.mountain,\n");
        sql.push_str("    b.ground_main,\n");
        sql.push_str("    b.district_order,\n");
        sql.push_str("    b.ground_sub\n");
        sql.push_str("FROM pcode s\n");
        sql.push_str("LEFT JOIN pcode_city c ON s.state_no = c.state_no\n");
        sql.push_str("LEFT JOIN pcode_district d ON c.city_no = d.city_no\n");
        sql.push_str("LEFT JOIN pcode_street st ON d.district_no = st.district_no\n");
        sql.push_str("LEFT JOIN pcode_address a ON st.street_no = a.street_no\n");
        sql.push_str("LEFT JOIN pcode_building b ON a.postcode = b.postcode;\n\n");

        sql.push_str("-- Create index on postcode for faster lookups\n");
        sql.push_str("CREATE INDEX IF NOT EXISTS idx_address_postcode ON pcode_address(postcode);\n");
        sql.push_str("CREATE INDEX IF NOT EXISTS idx_building_postcode ON pcode_building(postcode);\n\n");

        sql
    }

    fn generate_mysql_header(&self) -> String {
        let mut sql = String::new();
        
        sql.push_str("-- MySQL dump for Korean postcode data\n");
        sql.push_str("-- Generated with incremental processing\n\n");
        
        sql.push_str("SET FOREIGN_KEY_CHECKS = 0;\n\n");
        
        // Create tables (similar structure but MySQL syntax)
        sql.push_str("DROP TABLE IF EXISTS pcode_building;\n");
        sql.push_str("DROP TABLE IF EXISTS pcode_address;\n");
        sql.push_str("DROP TABLE IF EXISTS pcode_street;\n");
        sql.push_str("DROP TABLE IF EXISTS pcode_district;\n");
        sql.push_str("DROP TABLE IF EXISTS pcode_city;\n");
        sql.push_str("DROP TABLE IF EXISTS pcode;\n\n");
        
        sql.push_str("CREATE TABLE pcode (\n");
        sql.push_str("    state_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state VARCHAR(255) NOT NULL,\n");
        sql.push_str("    state_en VARCHAR(255) NOT NULL\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        sql.push_str("CREATE TABLE pcode_city (\n");
        sql.push_str("    city_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state_no INTEGER,\n");
        sql.push_str("    city VARCHAR(255) NOT NULL,\n");
        sql.push_str("    city_en VARCHAR(255) NOT NULL,\n");
        sql.push_str("    FOREIGN KEY (state_no) REFERENCES pcode(state_no)\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        sql.push_str("CREATE TABLE pcode_district (\n");
        sql.push_str("    district_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    city_no INTEGER,\n");
        sql.push_str("    district VARCHAR(255) NOT NULL,\n");
        sql.push_str("    district_en VARCHAR(255) NOT NULL,\n");
        sql.push_str("    FOREIGN KEY (city_no) REFERENCES pcode_city(city_no)\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        sql.push_str("CREATE TABLE pcode_street (\n");
        sql.push_str("    street_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    district_no INTEGER,\n");
        sql.push_str("    street VARCHAR(255) NOT NULL,\n");
        sql.push_str("    street_en VARCHAR(255) NOT NULL,\n");
        sql.push_str("    FOREIGN KEY (district_no) REFERENCES pcode_district(district_no)\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        sql.push_str("CREATE TABLE pcode_address (\n");
        sql.push_str("    postcode VARCHAR(10) PRIMARY KEY,\n");
        sql.push_str("    street_no INTEGER,\n");
        sql.push_str("    street_address VARCHAR(255) NOT NULL,\n");
        sql.push_str("    street_address_en VARCHAR(255) NOT NULL,\n");
        sql.push_str("    FOREIGN KEY (street_no) REFERENCES pcode_street(street_no)\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        sql.push_str("CREATE TABLE pcode_building (\n");
        sql.push_str("    building_id INTEGER AUTO_INCREMENT PRIMARY KEY,\n");
        sql.push_str("    postcode VARCHAR(10),\n");
        sql.push_str("    street_code VARCHAR(255),\n");
        sql.push_str("    building_main VARCHAR(255),\n");
        sql.push_str("    building_sub VARCHAR(255),\n");
        sql.push_str("    building_code VARCHAR(255) NOT NULL,\n");
        sql.push_str("    building_name VARCHAR(255) NOT NULL,\n");
        sql.push_str("    building_name_en VARCHAR(255) NOT NULL,\n");
        sql.push_str("    mountain VARCHAR(255),\n");
        sql.push_str("    ground_main VARCHAR(255),\n");
        sql.push_str("    district_order VARCHAR(255),\n");
        sql.push_str("    ground_sub VARCHAR(255),\n");
        sql.push_str("    FOREIGN KEY (postcode) REFERENCES pcode_address(postcode)\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");

        // Create comprehensive view joining all tables
        sql.push_str("-- Create view for complete address information\n");
        sql.push_str("DROP VIEW IF EXISTS v_address_full;\n");
        sql.push_str("CREATE VIEW v_address_full AS\n");
        sql.push_str("SELECT \n");
        sql.push_str("    s.state_no,\n");
        sql.push_str("    s.state,\n");
        sql.push_str("    s.state_en,\n");
        sql.push_str("    c.city_no,\n");
        sql.push_str("    c.city,\n");
        sql.push_str("    c.city_en,\n");
        sql.push_str("    d.district_no,\n");
        sql.push_str("    d.district,\n");
        sql.push_str("    d.district_en,\n");
        sql.push_str("    st.street_no,\n");
        sql.push_str("    st.street,\n");
        sql.push_str("    st.street_en,\n");
        sql.push_str("    a.postcode,\n");
        sql.push_str("    a.street_address,\n");
        sql.push_str("    a.street_address_en,\n");
        sql.push_str("    b.building_id,\n");
        sql.push_str("    b.street_code AS building_street_code,\n");
        sql.push_str("    b.building_main,\n");
        sql.push_str("    b.building_sub,\n");
        sql.push_str("    b.building_code,\n");
        sql.push_str("    b.building_name,\n");
        sql.push_str("    b.building_name_en,\n");
        sql.push_str("    b.mountain,\n");
        sql.push_str("    b.ground_main,\n");
        sql.push_str("    b.district_order,\n");
        sql.push_str("    b.ground_sub\n");
        sql.push_str("FROM pcode s\n");
        sql.push_str("LEFT JOIN pcode_city c ON s.state_no = c.state_no\n");
        sql.push_str("LEFT JOIN pcode_district d ON c.city_no = d.city_no\n");
        sql.push_str("LEFT JOIN pcode_street st ON d.district_no = st.district_no\n");
        sql.push_str("LEFT JOIN pcode_address a ON st.street_no = a.street_no\n");
        sql.push_str("LEFT JOIN pcode_building b ON a.postcode = b.postcode;\n\n");

        sql.push_str("-- Create indexes for faster lookups\n");
        sql.push_str("CREATE INDEX idx_address_postcode ON pcode_address(postcode);\n");
        sql.push_str("CREATE INDEX idx_building_postcode ON pcode_building(postcode);\n\n");

        sql.push_str("SET FOREIGN_KEY_CHECKS = 1;\n\n");

        sql
    }

    async fn append_postgresql_data(&mut self, _exporter: &PostgreSQLExporter, sql_path: &PathBuf, data: &PostcodeData, minimal: bool) -> Result<()> {
        let data_sql = self.generate_postgresql_insert_statements(data, minimal);
        
        // Debug: Log the length of generated SQL
        info!("Generated {} characters of PostgreSQL SQL for appending", data_sql.len());
        if data_sql.len() > 0 {
            let preview: String = data_sql.chars().take(200).collect();
            info!("SQL preview (first 200 chars): {}", preview);
        }
        
        if !data_sql.trim().is_empty() {
            use tokio::io::AsyncWriteExt;
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(sql_path)
                .await
                .with_context(|| format!("Failed to open SQL file for appending: {}", sql_path.display()))?;
                
            file.write_all(data_sql.as_bytes()).await
                .with_context(|| format!("Failed to append SQL data to {}", sql_path.display()))?;
            
            // Flush to ensure data is written immediately
            file.flush().await
                .with_context(|| format!("Failed to flush SQL data to {}", sql_path.display()))?;
                
            info!("Successfully wrote {} bytes to {}", data_sql.len(), sql_path.display());
        } else {
            info!("No SQL generated for appending");
        }
        Ok(())
    }

    async fn append_mysql_data(&mut self, _exporter: &MySQLExporter, sql_path: &PathBuf, data: &PostcodeData, minimal: bool) -> Result<()> {
        let data_sql = self.generate_mysql_insert_statements(data, minimal);
        
        // Debug: Log the length of generated SQL
        info!("Generated {} characters of MySQL SQL for appending", data_sql.len());
        if data_sql.len() > 0 {
            let preview: String = data_sql.chars().take(200).collect();
            info!("SQL preview (first 200 chars): {}", preview);
        }
        
        if !data_sql.trim().is_empty() {
            use tokio::io::AsyncWriteExt;
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(sql_path)
                .await
                .with_context(|| format!("Failed to open SQL file for appending: {}", sql_path.display()))?;
                
            file.write_all(data_sql.as_bytes()).await
                .with_context(|| format!("Failed to append SQL data to {}", sql_path.display()))?;
            
            // Flush to ensure data is written immediately
            file.flush().await
                .with_context(|| format!("Failed to flush SQL data to {}", sql_path.display()))?;
                
            info!("Successfully wrote {} bytes to {}", data_sql.len(), sql_path.display());
        } else {
            info!("No SQL generated for appending");
        }
        Ok(())
    }

    fn generate_postgresql_insert_statements(&mut self, data: &PostcodeData, minimal: bool) -> String {
        let mut sql = String::new();

        info!("Generating PostgreSQL SQL for: {} states, {} cities, {} districts, {} streets, {} addresses, {} buildings",
            data.states.len(), data.cities.len(), data.districts.len(),
            data.streets.len(), data.addresses.len(), data.buildings.len());

        // Insert states (with deduplication)
        let new_states: Vec<_> = data.states.values()
            .filter(|state| !self.exported_states.contains(&state.state_no))
            .collect();

        if !new_states.is_empty() {
            info!("Generating SQL for {} new states (skipping {} duplicates)",
                new_states.len(), data.states.len() - new_states.len());
            if minimal {
                sql.push_str("INSERT INTO pcode (state_no, state) VALUES\n");
                let state_values: Vec<String> = new_states.iter()
                    .map(|state| {
                        self.exported_states.insert(state.state_no);
                        format!("({}, '{}')", state.state_no, state.state.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&state_values.join(",\n"));
                sql.push_str(" ON CONFLICT (state_no) DO NOTHING;\n\n");
            } else {
                sql.push_str("INSERT INTO pcode (state_no, state, state_en) VALUES\n");
                let state_values: Vec<String> = new_states.iter()
                    .map(|state| {
                        self.exported_states.insert(state.state_no);
                        format!("({}, '{}', '{}')", state.state_no, state.state.replace("'", "''"), state.state_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&state_values.join(",\n"));
                sql.push_str(" ON CONFLICT (state_no) DO NOTHING;\n\n");
            }
        } else if !data.states.is_empty() {
            info!("Skipping {} duplicate states", data.states.len());
        }
        
        // Insert cities (with deduplication using complex key structure)
        let new_cities: Vec<_> = data.cities.iter()
            .filter(|((state_no, city_no), _)| !self.exported_cities.contains(&(*state_no, *city_no)))
            .collect();

        if !new_cities.is_empty() {
            info!("Generating SQL for {} new cities (skipping {} duplicates)",
                new_cities.len(), data.cities.len() - new_cities.len());
            if minimal {
                sql.push_str("INSERT INTO pcode_city (city_no, state_no, city) VALUES\n");
                let city_values: Vec<String> = new_cities.iter()
                    .map(|((state_no, city_no), city)| {
                        self.exported_cities.insert((*state_no, *city_no));
                        format!("({}, {}, '{}')", city_no, state_no, city.city.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&city_values.join(",\n"));
                sql.push_str(" ON CONFLICT (city_no) DO NOTHING;\n\n");
            } else {
                sql.push_str("INSERT INTO pcode_city (city_no, state_no, city, city_en) VALUES\n");
                let city_values: Vec<String> = new_cities.iter()
                    .map(|((state_no, city_no), city)| {
                        self.exported_cities.insert((*state_no, *city_no));
                        format!("({}, {}, '{}', '{}')", city_no, state_no, city.city.replace("'", "''"), city.city_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&city_values.join(",\n"));
                sql.push_str(" ON CONFLICT (city_no) DO NOTHING;\n\n");
            }
        } else if !data.cities.is_empty() {
            info!("Skipping {} duplicate cities", data.cities.len());
        }
        
        // Insert districts (with deduplication using complex key structure)
        let new_districts: Vec<_> = data.districts.iter()
            .filter(|((state_no, city_no, district_no), _)| !self.exported_districts.contains(&(*state_no, *city_no, *district_no)))
            .collect();

        if !new_districts.is_empty() {
            info!("Generating SQL for {} new districts (skipping {} duplicates)",
                new_districts.len(), data.districts.len() - new_districts.len());
            if minimal {
                sql.push_str("INSERT INTO pcode_district (district_no, city_no, district) VALUES\n");
                let district_values: Vec<String> = new_districts.iter()
                    .map(|((state_no, city_no, district_no), district)| {
                        self.exported_districts.insert((*state_no, *city_no, *district_no));
                        format!("({}, {}, '{}')", district_no, city_no, district.district.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&district_values.join(",\n"));
                sql.push_str(" ON CONFLICT (district_no) DO NOTHING;\n\n");
            } else {
                sql.push_str("INSERT INTO pcode_district (district_no, city_no, district, district_en) VALUES\n");
                let district_values: Vec<String> = new_districts.iter()
                    .map(|((state_no, city_no, district_no), district)| {
                        self.exported_districts.insert((*state_no, *city_no, *district_no));
                        format!("({}, {}, '{}', '{}')", district_no, city_no, district.district.replace("'", "''"), district.district_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&district_values.join(",\n"));
                sql.push_str(" ON CONFLICT (district_no) DO NOTHING;\n\n");
            }
        } else if !data.districts.is_empty() {
            info!("Skipping {} duplicate districts", data.districts.len());
        }
        
        // Insert streets (with deduplication using street_code)
        let new_streets: Vec<_> = data.streets.values()
            .filter(|street| !self.exported_streets.contains(&street.street_code))
            .collect();

        if !new_streets.is_empty() {
            info!("Generating SQL for {} new streets (skipping {} duplicates)",
                new_streets.len(), data.streets.len() - new_streets.len());
            if minimal {
                sql.push_str("INSERT INTO pcode_street (street_no, district_no, street) VALUES\n");
                let street_values: Vec<String> = new_streets.iter()
                    .map(|street| {
                        self.exported_streets.insert(street.street_code.clone());
                        format!("('{}', '{}', '{}')", street.street_code, street.district_code, street.street.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&street_values.join(",\n"));
                sql.push_str(" ON CONFLICT (street_no) DO NOTHING;\n\n");
            } else {
                sql.push_str("INSERT INTO pcode_street (street_no, district_no, street, street_en) VALUES\n");
                let street_values: Vec<String> = new_streets.iter()
                    .map(|street| {
                        self.exported_streets.insert(street.street_code.clone());
                        format!("('{}', '{}', '{}', '{}')", street.street_code, street.district_code, street.street.replace("'", "''"), street.street_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&street_values.join(",\n"));
                sql.push_str(" ON CONFLICT (street_no) DO NOTHING;\n\n");
            }
        } else if !data.streets.is_empty() {
            info!("Skipping {} duplicate streets", data.streets.len());
        }
        
        // Insert addresses (with deduplication using key/postcode)
        let new_addresses: Vec<_> = data.addresses.iter()
            .filter(|(key, _)| !self.exported_addresses.contains(*key))
            .collect();

        if !new_addresses.is_empty() {
            info!("Generating SQL for {} new addresses (skipping {} duplicates)",
                new_addresses.len(), data.addresses.len() - new_addresses.len());
            sql.push_str("INSERT INTO pcode_address (postcode, street_no, street_address, street_address_en) VALUES\n");
            let address_values: Vec<String> = new_addresses.iter()
                .map(|(key, address)| {
                    self.exported_addresses.insert((*key).clone());
                    format!("('{}', '{}', '{}', '{}')", key, address.district_code, address.district_name.replace("'", "''"), address.admin_name.replace("'", "''"))
                })
                .collect();
            sql.push_str(&address_values.join(",\n"));
            sql.push_str(" ON CONFLICT (postcode) DO NOTHING;\n\n");
        } else if !data.addresses.is_empty() {
            info!("Skipping {} duplicate addresses", data.addresses.len());
        }
        
        // Insert buildings (with deduplication using postcode+building_name composite key)
        if !data.buildings.is_empty() {
            let total_buildings: usize = data.buildings.values().map(|v| v.len()).sum();
            let mut building_values = Vec::new();
            let mut new_count = 0;
            let mut dup_count = 0;

            for (postcode, buildings) in &data.buildings {
                for building in buildings {
                    // Use composite key: postcode + building_code for uniqueness
                    let building_key = format!("{}|{}", postcode, building.building_code);
                    if !self.exported_buildings.contains(&building_key) {
                        self.exported_buildings.insert(building_key);
                        if minimal {
                            // Minimal: exclude building_name_en and district_order
                            building_values.push(format!("('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}')",
                                building.postcode.replace("'", "''"),
                                building.street_code.replace("'", "''"),
                                building.building_main.replace("'", "''"),
                                building.building_sub.replace("'", "''"),
                                building.building_code.replace("'", "''"),
                                building.building_name.replace("'", "''"),
                                building.mountain.replace("'", "''"),
                                building.ground_main.replace("'", "''"),
                                building.ground_sub.replace("'", "''")));
                        } else {
                            // Full: include all fields
                            building_values.push(format!("('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}')",
                                building.postcode.replace("'", "''"),
                                building.street_code.replace("'", "''"),
                                building.building_main.replace("'", "''"),
                                building.building_sub.replace("'", "''"),
                                building.building_code.replace("'", "''"),
                                building.building_name.replace("'", "''"),
                                building.building_name.replace("'", "''"),
                                building.mountain.replace("'", "''"),
                                building.ground_main.replace("'", "''"),
                                building.district_order.replace("'", "''"),
                                building.ground_sub.replace("'", "''")));
                        }
                        new_count += 1;
                    } else {
                        dup_count += 1;
                    }
                }
            }

            if !building_values.is_empty() {
                info!("Generating SQL for {} new buildings (skipping {} duplicates)", new_count, dup_count);
                if minimal {
                    sql.push_str("INSERT INTO pcode_building (postcode, street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, ground_sub) VALUES\n");
                } else {
                    sql.push_str("INSERT INTO pcode_building (postcode, street_code, building_main, building_sub, building_code, building_name, building_name_en, mountain, ground_main, district_order, ground_sub) VALUES\n");
                }
                sql.push_str(&building_values.join(",\n"));
                sql.push_str(" ON CONFLICT DO NOTHING;\n\n");
            } else if total_buildings > 0 {
                info!("Skipping {} duplicate buildings", total_buildings);
            }
        }
        
        info!("Generated {} characters of PostgreSQL SQL", sql.len());
        sql
    }

    fn generate_mysql_insert_statements(&mut self, data: &PostcodeData, minimal: bool) -> String {
        let mut sql = String::new();

        // Insert states (with deduplication) - same logic as PostgreSQL
        let new_states: Vec<_> = data.states.values()
            .filter(|state| !self.exported_states.contains(&state.state_no))
            .collect();

        if !new_states.is_empty() {
            if minimal {
                sql.push_str("INSERT IGNORE INTO pcode (state_no, state) VALUES\n");
                let state_values: Vec<String> = new_states.iter()
                    .map(|state| {
                        self.exported_states.insert(state.state_no);
                        format!("({}, '{}')", state.state_no, state.state.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&state_values.join(",\n"));
                sql.push_str(";\n\n");
            } else {
                sql.push_str("INSERT IGNORE INTO pcode (state_no, state, state_en) VALUES\n");
                let state_values: Vec<String> = new_states.iter()
                    .map(|state| {
                        self.exported_states.insert(state.state_no);
                        format!("({}, '{}', '{}')", state.state_no, state.state.replace("'", "''"), state.state_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&state_values.join(",\n"));
                sql.push_str(";\n\n");
            }
        }

        // Insert cities (with deduplication)
        let new_cities: Vec<_> = data.cities.iter()
            .filter(|((state_no, city_no), _)| !self.exported_cities.contains(&(*state_no, *city_no)))
            .collect();

        if !new_cities.is_empty() {
            if minimal {
                sql.push_str("INSERT IGNORE INTO pcode_city (city_no, state_no, city) VALUES\n");
                let city_values: Vec<String> = new_cities.iter()
                    .map(|((state_no, city_no), city)| {
                        self.exported_cities.insert((*state_no, *city_no));
                        format!("({}, {}, '{}')", city_no, state_no, city.city.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&city_values.join(",\n"));
                sql.push_str(";\n\n");
            } else {
                sql.push_str("INSERT IGNORE INTO pcode_city (city_no, state_no, city, city_en) VALUES\n");
                let city_values: Vec<String> = new_cities.iter()
                    .map(|((state_no, city_no), city)| {
                        self.exported_cities.insert((*state_no, *city_no));
                        format!("({}, {}, '{}', '{}')", city_no, state_no, city.city.replace("'", "''"), city.city_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&city_values.join(",\n"));
                sql.push_str(";\n\n");
            }
        }

        // Insert districts (with deduplication)
        let new_districts: Vec<_> = data.districts.iter()
            .filter(|((state_no, city_no, district_no), _)| !self.exported_districts.contains(&(*state_no, *city_no, *district_no)))
            .collect();

        if !new_districts.is_empty() {
            if minimal {
                sql.push_str("INSERT IGNORE INTO pcode_district (district_no, city_no, district) VALUES\n");
                let district_values: Vec<String> = new_districts.iter()
                    .map(|((state_no, city_no, district_no), district)| {
                        self.exported_districts.insert((*state_no, *city_no, *district_no));
                        format!("({}, {}, '{}')", district_no, city_no, district.district.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&district_values.join(",\n"));
                sql.push_str(";\n\n");
            } else {
                sql.push_str("INSERT IGNORE INTO pcode_district (district_no, city_no, district, district_en) VALUES\n");
                let district_values: Vec<String> = new_districts.iter()
                    .map(|((state_no, city_no, district_no), district)| {
                        self.exported_districts.insert((*state_no, *city_no, *district_no));
                        format!("({}, {}, '{}', '{}')", district_no, city_no, district.district.replace("'", "''"), district.district_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&district_values.join(",\n"));
                sql.push_str(";\n\n");
            }
        }

        // Insert streets (with deduplication)
        let new_streets: Vec<_> = data.streets.values()
            .filter(|street| !self.exported_streets.contains(&street.street_code))
            .collect();

        if !new_streets.is_empty() {
            if minimal {
                sql.push_str("INSERT IGNORE INTO pcode_street (street_no, district_no, street) VALUES\n");
                let street_values: Vec<String> = new_streets.iter()
                    .map(|street| {
                        self.exported_streets.insert(street.street_code.clone());
                        format!("('{}', '{}', '{}')", street.street_code, street.district_code, street.street.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&street_values.join(",\n"));
                sql.push_str(";\n\n");
            } else {
                sql.push_str("INSERT IGNORE INTO pcode_street (street_no, district_no, street, street_en) VALUES\n");
                let street_values: Vec<String> = new_streets.iter()
                    .map(|street| {
                        self.exported_streets.insert(street.street_code.clone());
                        format!("('{}', '{}', '{}', '{}')", street.street_code, street.district_code, street.street.replace("'", "''"), street.street_en.replace("'", "''"))
                    })
                    .collect();
                sql.push_str(&street_values.join(",\n"));
                sql.push_str(";\n\n");
            }
        }

        // Insert addresses (with deduplication)
        let new_addresses: Vec<_> = data.addresses.iter()
            .filter(|(key, _)| !self.exported_addresses.contains(*key))
            .collect();

        if !new_addresses.is_empty() {
            sql.push_str("INSERT IGNORE INTO pcode_address (postcode, street_no, street_address, street_address_en) VALUES\n");
            let address_values: Vec<String> = new_addresses.iter()
                .map(|(key, address)| {
                    self.exported_addresses.insert((*key).clone());
                    format!("('{}', '{}', '{}', '{}')", key, address.district_code, address.district_name.replace("'", "''"), address.admin_name.replace("'", "''"))
                })
                .collect();
            sql.push_str(&address_values.join(",\n"));
            sql.push_str(";\n\n");
        }

        // Insert buildings (with deduplication using postcode+building_code composite key)
        if !data.buildings.is_empty() {
            let mut building_values = Vec::new();
            for (postcode, buildings) in &data.buildings {
                for building in buildings {
                    // Use composite key: postcode + building_code for uniqueness
                    let building_key = format!("{}|{}", postcode, building.building_code);
                    if !self.exported_buildings.contains(&building_key) {
                        self.exported_buildings.insert(building_key);
                        if minimal {
                            // Minimal: exclude building_name_en and district_order
                            building_values.push(format!("('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}')",
                                building.postcode.replace("'", "''"),
                                building.street_code.replace("'", "''"),
                                building.building_main.replace("'", "''"),
                                building.building_sub.replace("'", "''"),
                                building.building_code.replace("'", "''"),
                                building.building_name.replace("'", "''"),
                                building.mountain.replace("'", "''"),
                                building.ground_main.replace("'", "''"),
                                building.ground_sub.replace("'", "''")));
                        } else {
                            // Full: include all fields
                            building_values.push(format!("('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}')",
                                building.postcode.replace("'", "''"),
                                building.street_code.replace("'", "''"),
                                building.building_main.replace("'", "''"),
                                building.building_sub.replace("'", "''"),
                                building.building_code.replace("'", "''"),
                                building.building_name.replace("'", "''"),
                                building.building_name.replace("'", "''"),
                                building.mountain.replace("'", "''"),
                                building.ground_main.replace("'", "''"),
                                building.district_order.replace("'", "''"),
                                building.ground_sub.replace("'", "''")));
                        }
                    }
                }
            }
            if !building_values.is_empty() {
                if minimal {
                    sql.push_str("INSERT IGNORE INTO pcode_building (postcode, street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, ground_sub) VALUES\n");
                } else {
                    sql.push_str("INSERT IGNORE INTO pcode_building (postcode, street_code, building_main, building_sub, building_code, building_name, building_name_en, mountain, ground_main, district_order, ground_sub) VALUES\n");
                }
                sql.push_str(&building_values.join(",\n"));
                sql.push_str(";\n\n");
            }
        }

        sql
    }

    async fn write_sql_footer(&self, sql_path: &PathBuf) -> Result<()> {
        let footer = "\n-- Incremental export completed\n";
        
        use tokio::io::AsyncWriteExt;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(sql_path)
            .await
            .with_context(|| format!("Failed to open SQL file for footer: {}", sql_path.display()))?;
            
        file.write_all(footer.as_bytes()).await
            .with_context(|| format!("Failed to write SQL footer to {}", sql_path.display()))?;
        Ok(())
    }

    async fn insert_sqlite_data_incremental(&self, exporter: &SQLiteExporter, db_path: &PathBuf, data: &PostcodeData, minimal: bool) -> Result<()> {
        // For SQLite, we can use the existing export functionality with append mode
        // The SQLite exporter should handle inserting into existing database
        exporter.export(data, db_path, minimal).await
    }

    /// Export minimal PostgreSQL dump (removes English columns and district_order)
    pub async fn export_postgresql_minimal(&self, output_path: &PathBuf) -> Result<()> {
        let zipcode_dir = self.work_dir.join("zipcode_DB");
        let mut txt_files = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                txt_files.push(path);
            }
        }

        if let Some(first_file) = txt_files.first() {
            let exporter = PostgreSQLExporter::new();
            exporter.export_streaming(first_file, output_path, true).await?;
        }
        Ok(())
    }

    /// Export minimal MySQL dump (removes English columns and district_order)
    pub async fn export_mysql_minimal(&self, output_path: &PathBuf) -> Result<()> {
        let zipcode_dir = self.work_dir.join("zipcode_DB");
        let mut txt_files = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                txt_files.push(path);
            }
        }

        if let Some(first_file) = txt_files.first() {
            let exporter = MySQLExporter::new();
            exporter.export_streaming(first_file, output_path, true).await?;
        }
        Ok(())
    }

    /// Export minimal SQLite database (removes district_order)
    pub async fn export_sqlite_minimal(&self, output_path: &PathBuf) -> Result<()> {
        let zipcode_dir = self.work_dir.join("zipcode_DB");
        let mut txt_files = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                txt_files.push(path);
            }
        }

        if let Some(first_file) = txt_files.first() {
            let exporter = SQLiteExporter::new();
            exporter.export_streaming(first_file, output_path, true).await?;
        }
        Ok(())
    }

}