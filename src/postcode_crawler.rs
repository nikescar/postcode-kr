use anyhow::{Result, Context};
use log::info;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;
use futures_util::StreamExt;
use futures_util::future::join_all;

use crate::parser::{StreamingParser, PostcodeData, merge_parsed_chunks};
use crate::database::{DatabaseExporter, PostgreSQLExporter, MySQLExporter, SQLiteExporter};

pub struct PostcodeCrawler {
    output_dir: String,
    work_dir: PathBuf,
}

impl PostcodeCrawler {
    pub fn new(output_dir: String) -> Self {
        Self {
            output_dir,
            work_dir: PathBuf::from("./work"),
        }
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

        info!("Extracting with unar...");
        
        let output = Command::new("unar")
            .args(&["-o", self.work_dir.to_str().unwrap(), zip_path.to_str().unwrap()])
            .output()
            .context("Failed to run unar command")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!("unar failed: {}", stderr));
        }

        info!("Extraction completed");
        Ok(())
    }

    pub async fn parse_postcode_files(&self) -> Result<PostcodeData> {
        let zipcode_dir = self.work_dir.join("zipcode_DB");
        
        if !zipcode_dir.exists() {
            return Err(anyhow::anyhow!("zipcode_DB directory not found in work directory"));
        }

        let streaming_parser = StreamingParser::new(Some(1000), None);
        let mut all_chunks = Vec::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                info!("Parsing file: {}", path.display());
                let file_chunks = streaming_parser.parse_file_chunked(&path).await?;
                all_chunks.extend(file_chunks);
            }
        }

        Ok(merge_parsed_chunks(all_chunks))
    }

    pub async fn parse_postcode_files_multithreaded(&self) -> Result<PostcodeData> {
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
            return Ok(PostcodeData::default());
        }

        info!("Found {} txt files to process", txt_files.len());

        // Create shared data structure protected by mutex
        let shared_data = Arc::new(Mutex::new(PostcodeData::default()));
        
        // Determine optimal number of worker threads
        let num_workers = std::cmp::min(num_cpus::get(), txt_files.len());
        info!("Using {} worker threads for parsing", num_workers);

        // Split files among workers
        let chunk_size = (txt_files.len() + num_workers - 1) / num_workers;
        let mut tasks = Vec::new();

        for chunk in txt_files.chunks(chunk_size) {
            let files = chunk.to_vec();
            let shared_data = Arc::clone(&shared_data);
            
            let task = tokio::spawn(async move {
                Self::parse_files_worker(files, shared_data).await
            });
            
            tasks.push(task);
        }

        // Wait for all workers to complete
        let results = join_all(tasks).await;
        
        // Check for any errors
        for result in results {
            result.context("Worker thread panicked")??;
        }

        // Extract the final data
        let data = Arc::try_unwrap(shared_data)
            .map_err(|_| anyhow::anyhow!("Failed to unwrap shared data"))?
            .into_inner();

        info!("Multithreaded parsing completed successfully");
        Ok(data)
    }

    async fn parse_files_worker(files: Vec<PathBuf>, shared_data: Arc<Mutex<PostcodeData>>) -> Result<()> {
        // Use single worker per file to avoid thread explosion
        let streaming_parser = StreamingParser::new(Some(1000), Some(1)); // Force single worker
        let mut all_chunks = Vec::new();
        
        // Parse all assigned files and collect chunks
        for file_path in files {
            info!("Worker parsing file: {}", file_path.display());
            let file_chunks = streaming_parser.parse_file_chunked(&file_path).await
                .with_context(|| format!("Failed to parse file: {}", file_path.display()))?;
            all_chunks.extend(file_chunks);
        }

        // Merge local data into shared data
        {
            let mut shared = shared_data.lock().await;
            let local_data = merge_parsed_chunks(all_chunks);
            Self::merge_postcode_data(&mut shared, local_data)?;
        }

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
        exporter.export(data, &output_path).await?;
        info!("PostgreSQL dump created: {}", output_path.display());
        Ok(())
    }

    pub async fn create_mysql_dump(&self, data: &PostcodeData) -> Result<()> {
        let output_path = PathBuf::from(&self.output_dir).join("postcode_mysql.sql");
        let exporter = MySQLExporter::new();
        exporter.export(data, &output_path).await?;
        info!("MySQL dump created: {}", output_path.display());
        Ok(())
    }

    pub async fn create_sqlite_database(&self, data: &PostcodeData) -> Result<()> {
        let output_path = PathBuf::from(&self.output_dir).join("postcode.db");
        let exporter = SQLiteExporter::new();
        exporter.export(data, &output_path).await?;
        info!("SQLite database created: {}", output_path.display());
        Ok(())
    }

    // Convenience methods that use multithreaded parsing by default
    pub async fn create_all_exports(&self) -> Result<()> {
        info!("Creating all exports using multithreaded parsing...");
        let data = self.parse_postcode_files_multithreaded().await?;
        
        // Create all exports in parallel
        let postgresql_task = self.create_postgresql_dump(&data);
        let mysql_task = self.create_mysql_dump(&data);
        let sqlite_task = self.create_sqlite_database(&data);
        
        let (pg_result, mysql_result, sqlite_result) = tokio::join!(
            postgresql_task,
            mysql_task,
            sqlite_task
        );
        
        pg_result?;
        mysql_result?;
        sqlite_result?;
        
        info!("All exports completed successfully");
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

    // Use the proper parser and database exporter for complete hierarchical structure
    pub async fn stream_postcode_to_sql(&self, sql_path: &PathBuf) -> Result<()> {
        info!("Using multithreaded parser and database exporter for full hierarchical table structure");
        let data = self.parse_postcode_files_multithreaded().await?;
        let exporter = PostgreSQLExporter::new();
        exporter.export(&data, sql_path).await?;
        info!("PostgreSQL export completed with full hierarchical structure using multithreaded parsing");
        Ok(())
    }



    // Methods with limit support
    pub async fn stream_postcode_to_sql_with_limit(&self, sql_path: &PathBuf, limit_per_table: usize) -> Result<()> {
        if limit_per_table > 0 {
            info!("Limiting each table to {} records for testing - using single-threaded parsing", limit_per_table);
            let data = self.parse_postcode_files().await?;
            let exporter = PostgreSQLExporter::new();
            exporter.export_with_limit(&data, sql_path, limit_per_table).await
        } else {
            info!("No limit specified - using multithreaded streaming for full export");
            self.stream_postcode_to_sql(sql_path).await
        }
    }
    
    pub async fn stream_postcode_to_mysql_with_limit(&self, sql_path: &PathBuf, limit_per_table: usize) -> Result<()> {
        if limit_per_table > 0 {
            info!("Limiting each table to {} records for testing - using single-threaded parsing", limit_per_table);
            let data = self.parse_postcode_files().await?;
            let exporter = MySQLExporter::new();
            exporter.export_with_limit(&data, sql_path, limit_per_table).await
        } else {
            info!("No limit specified - using multithreaded streaming for full export");
            self.stream_postcode_to_mysql(sql_path).await
        }
    }
    
    pub async fn stream_postcode_to_sqlite_with_limit(&self, db_path: &PathBuf, limit_per_table: usize) -> Result<()> {
        if limit_per_table > 0 {
            info!("Limiting each table to {} records for testing - using single-threaded parsing", limit_per_table);
            let data = self.parse_postcode_files().await?;
            let exporter = SQLiteExporter::new();
            exporter.export_with_limit(&data, db_path, limit_per_table).await
        } else {
            info!("No limit specified - using multithreaded streaming for full export");
            self.stream_postcode_to_sqlite(db_path).await
        }
    }

    // Use the proper parser and database exporter for complete hierarchical structure
    pub async fn stream_postcode_to_mysql(&self, sql_path: &PathBuf) -> Result<()> {
        info!("Using multithreaded parser and database exporter for full hierarchical table structure (MySQL)");
        let data = self.parse_postcode_files_multithreaded().await?;
        let exporter = MySQLExporter::new();
        exporter.export(&data, sql_path).await?;
        info!("MySQL export completed with full hierarchical structure using multithreaded parsing");
        Ok(())
    }



    // Use the proper parser and database exporter for complete hierarchical structure
    pub async fn stream_postcode_to_sqlite(&self, db_path: &PathBuf) -> Result<()> {
        info!("Using multithreaded parser and database exporter for full hierarchical table structure (SQLite)");
        let data = self.parse_postcode_files_multithreaded().await?;
        let exporter = SQLiteExporter::new();
        exporter.export(&data, db_path).await?;
        info!("SQLite export completed with full hierarchical structure using multithreaded parsing");
        Ok(())
    }


}
