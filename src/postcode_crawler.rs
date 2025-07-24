use anyhow::{Result, Context};
use log::info;
use std::path::PathBuf;
use std::process::Command;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use futures_util::StreamExt;

use crate::parser::{PostcodeParser, PostcodeData};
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
            .args(&["-e", "euc-kr", "-o", self.work_dir.to_str().unwrap(), zip_path.to_str().unwrap()])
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

        let mut parser = PostcodeParser::new();
        let mut entries = fs::read_dir(&zipcode_dir).await?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            
            if path.extension().and_then(|s| s.to_str()) == Some("txt") {
                info!("Parsing file: {}", path.display());
                parser.parse_file(&path).await?;
            }
        }

        Ok(parser.into_data())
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
}
