use clap::Parser;
use anyhow::Result;
use log::info;
use std::path::PathBuf;

mod postcode_crawler;
mod database;
mod parser;

use postcode_crawler::PostcodeCrawler;

#[derive(Parser)]
#[command(name = "postcode_crawl")]
#[command(about = "Korean postcode data crawler and database exporter")]
struct Cli {
    /// Output directory for exports
    #[arg(short, long, default_value = "./exports")]
    output_dir: String,
    
    /// Keep downloaded files
    #[arg(short, long)]
    keep_files: bool,
    
    /// Force re-download even if ZIP file exists
    #[arg(short, long)]
    force_download: bool,
    
    /// Enable debug logging
    #[arg(short, long)]
    debug: bool,
    
    /// Limit records per table for testing (0 = no limit)
    #[arg(short = 'l', long, default_value = "0")]
    limit_records: usize,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    
    // Initialize logger with appropriate level
    if cli.debug {
        std::env::set_var("RUST_LOG", "debug");
    } else if std::env::var("RUST_LOG").is_err() {
        std::env::set_var("RUST_LOG", "info");
    }
    env_logger::init();
    
    info!("Starting Korean postcode crawler...");
    
    // Create exports directory
    std::fs::create_dir_all(&cli.output_dir)?;
    
    let crawler = PostcodeCrawler::new(cli.output_dir.clone());
    
    // Download and extract postcode data
    info!("Downloading postcode data...");
    crawler.download_postcode_data(cli.force_download).await?;
    
    info!("Extracting postcode data...");
    crawler.extract_postcode_data().await?;
    
    info!("Creating database exports...");
    
    if cli.limit_records > 0 {
        info!("Running in test mode with {} records per table", cli.limit_records);
    }
    
    // PostgreSQL export
    info!("Streaming postcode data to PostgreSQL file...");
    let pg_path = PathBuf::from(&cli.output_dir).join("postcode_pg.sql");
    crawler.stream_postcode_to_sql_with_limit(&pg_path, cli.limit_records).await?;
    info!("PostgreSQL dump created: {}", pg_path.display());
    
    // MySQL export
    info!("Streaming postcode data to MySQL file...");
    let mysql_path = PathBuf::from(&cli.output_dir).join("postcode_mysql.sql");
    crawler.stream_postcode_to_mysql_with_limit(&mysql_path, cli.limit_records).await?;
    info!("MySQL dump created: {}", mysql_path.display());
    
    // SQLite export
    info!("Streaming postcode data to SQLite file...");
    let sqlite_path = PathBuf::from(&cli.output_dir).join("postcode_sqlite.db");
    crawler.stream_postcode_to_sqlite_with_limit(&sqlite_path, cli.limit_records).await?;
    info!("SQLite database created: {}", sqlite_path.display());
    
    if !cli.keep_files {
        info!("Cleaning up temporary files...");
        crawler.cleanup().await?;
    }
    
    info!("Postcode crawler completed successfully!");
    
    Ok(())
}
