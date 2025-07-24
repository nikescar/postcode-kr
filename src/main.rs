use clap::Parser;
use anyhow::Result;
use log::info;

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
    
    info!("Parsing postcode data...");
    let postcode_data = crawler.parse_postcode_files().await?;
    
    info!("Creating database exports...");
    crawler.create_postgresql_dump(&postcode_data).await?;
    crawler.create_mysql_dump(&postcode_data).await?;
    crawler.create_sqlite_database(&postcode_data).await?;
    
    if !cli.keep_files {
        info!("Cleaning up temporary files...");
        crawler.cleanup().await?;
    }
    
    info!("Postcode crawler completed successfully!");
    
    Ok(())
}
