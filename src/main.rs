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
    
    /// Use incremental processing (process files one at a time and append to export)
    #[arg(short = 'i', long)]
    incremental: bool,
    
    /// Use simple incremental test (for debugging incremental behavior)
    #[arg(long)]
    test_simple: bool,

    /// Use test data directory instead of real data
    #[arg(long)]
    test_data: bool,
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

    // Initialize crawler
    let mut crawler = PostcodeCrawler::new(cli.output_dir.clone());

    // Download and extract postcode data (skip for test data)
    info!("Downloading postcode data...");
    crawler.download_postcode_data(cli.force_download).await?;
    
    info!("Extracting postcode data...");
    crawler.extract_postcode_data().await?;
    
    info!("Creating database exports...");
    
    if cli.limit_records > 0 {
        info!("Running in test mode with {} records per table", cli.limit_records);
    }

    info!("Using incremental processing (one file at a time)");
    
    // PostgreSQL export
    info!("Streaming postcode data to PostgreSQL file (incremental)...");
    let pg_path = PathBuf::from(&cli.output_dir).join("postcode_pg.sql");
    crawler.parse_and_export_postgresql_incremental(&pg_path).await?;
    info!("PostgreSQL dump created: {}", pg_path.display());
    
    // MySQL export
    info!("Streaming postcode data to MySQL file (incremental)...");
    let mysql_path = PathBuf::from(&cli.output_dir).join("postcode_mysql.sql");
    crawler.parse_and_export_mysql_incremental(&mysql_path).await?;
    info!("MySQL dump created: {}", mysql_path.display());
    
    // SQLite export
    info!("Streaming postcode data to SQLite file (incremental)...");
    let sqlite_path = PathBuf::from(&cli.output_dir).join("postcode_sqlite.db");
    crawler.parse_and_export_sqlite_incremental(&sqlite_path).await?;
    info!("SQLite database created: {}", sqlite_path.display());
    
    if !cli.keep_files {
        info!("Cleaning up temporary files...");
        crawler.cleanup().await?;
    }
    
    info!("Postcode crawler completed successfully!");
    
    Ok(())
}
