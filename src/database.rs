use anyhow::{Result, Context};
use log::info;
use r2d2_sqlite::SqliteConnectionManager;
use r2d2::Pool;
use rusqlite::params;
use std::path::Path;
use tokio::fs;

use crate::parser::PostcodeData;

pub trait DatabaseExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path) -> Result<()>;
    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize) -> Result<()>;
}

pub struct PostgreSQLExporter;

impl PostgreSQLExporter {
    pub fn new() -> Self {
        Self
    }
    
    fn generate_sql(&self, data: &PostcodeData) -> String {
        self.generate_sql_with_limit(data, 0)
    }
    
    fn generate_sql_with_limit(&self, data: &PostcodeData, limit_per_table: usize) -> String {
        let mut sql = String::new();
        
        // PostgreSQL dump header
        sql.push_str("-- PostgreSQL dump for Korean postcode data\n");
        sql.push_str("-- Generated according to detailed specification\n\n");
        
        // Step 2: Create main pcode table (state table)
        sql.push_str("DROP TABLE IF EXISTS pcode CASCADE;\n");
        sql.push_str("CREATE TABLE pcode (\n");
        sql.push_str("    state_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state VARCHAR(255) NOT NULL,\n");
        sql.push_str("    state_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        // Insert state data
        let limited_states: Vec<_> = if limit_per_table > 0 {
            data.states.values().take(limit_per_table).collect()
        } else {
            data.states.values().collect()
        };
        
        for state in limited_states {
            sql.push_str(&format!(
                "INSERT INTO pcode (state_no, state, state_en) VALUES ({}, '{}', '{}');\n",
                state.state_no, 
                state.state.replace("'", "''"), 
                state.state_en.replace("'", "''")
            ));
        }
        sql.push_str("\n");
        
        // Step 6-8: Create city-level tables pcode_{state_no}
        for state in data.states.values() {
            let table_name = format!("pcode_{:02}", state.state_no);
            sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
            sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
            sql.push_str("    city_no INTEGER PRIMARY KEY,\n");
            sql.push_str("    city VARCHAR(255) NOT NULL,\n");
            sql.push_str("    city_en VARCHAR(255) NOT NULL\n");
            sql.push_str(");\n\n");
            
            // Insert city data for this state
            let cities_for_state: Vec<_> = data.cities.iter()
                .filter(|((state_no, _), _)| *state_no == state.state_no)
                .collect();
            
            let limited_cities = if limit_per_table > 0 {
                cities_for_state.into_iter().take(limit_per_table).collect::<Vec<_>>()
            } else {
                cities_for_state
            };
            
            for ((_, _city_no), city) in limited_cities {
                sql.push_str(&format!(
                    "INSERT INTO {} (city_no, city, city_en) VALUES ({}, '{}', '{}');\n",
                    table_name,
                    city.city_no,
                    city.city.replace("'", "''"),
                    city.city_en.replace("'", "''")
                ));
            }
            sql.push_str("\n");
        }
        
        // Step 12-14: Create district-level tables pcode_{state_no}{city_no}
        let mut created_district_tables = std::collections::HashSet::new();
        for ((state_no, city_no, _), _) in &data.districts {
            let table_name = format!("pcode_{:02}{:03}", state_no, city_no);
            if !created_district_tables.contains(&table_name) {
                sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                sql.push_str("    district_no INTEGER PRIMARY KEY,\n");
                sql.push_str("    district VARCHAR(255) NOT NULL,\n");
                sql.push_str("    district_en VARCHAR(255) NOT NULL\n");
                sql.push_str(");\n\n");
                created_district_tables.insert(table_name.clone());
            }
        }
        
        // Insert district data
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("pcode_{:02}{:03}", state_no, city_no);
            sql.push_str(&format!(
                "INSERT INTO {} (district_no, district, district_en) VALUES ({}, '{}', '{}');\n",
                table_name,
                district.district_no,
                district.district.replace("'", "''"),
                district.district_en.replace("'", "''")
            ));
        }
        sql.push_str("\n");
        
        // Step 17: Create street tables pcode_{state_no}{city_no}S
        let mut created_street_tables = std::collections::HashSet::new();
        for street in data.streets.values() {
            if street.street_code.len() >= 5 {
                let state_no = &street.street_code[0..2];
                let city_no = &street.street_code[2..5];
                let table_name = format!("pcode_{}{}S", state_no, city_no);
                
                if !created_street_tables.contains(&table_name) {
                    sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                    sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                    sql.push_str("    street_code VARCHAR(255) PRIMARY KEY,\n");
                    sql.push_str("    street VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    street_en VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    postcode VARCHAR(10) NOT NULL,\n");
                    sql.push_str("    district_code VARCHAR(255) NOT NULL\n");
                    sql.push_str(");\n\n");
                    created_street_tables.insert(table_name.clone());
                }
            }
        }
        
        // Insert street data  
        for street in data.streets.values() {
            if street.street_code.len() >= 5 {
                let state_no = &street.street_code[0..2];
                let city_no = &street.street_code[2..5];
                let table_name = format!("pcode_{}{}S", state_no, city_no);
                
                sql.push_str(&format!(
                    "INSERT INTO {} (street_code, street, street_en, postcode, district_code) VALUES ('{}', '{}', '{}', '{}', '{}');\n",
                    table_name,
                    street.street_code,
                    street.street.replace("'", "''"),
                    street.street_en.replace("'", "''"),
                    street.postcode,
                    street.district_code
                ));
            }
        }
        sql.push_str("\n");
        
        // Step 19: Create address tables pcode_{state_no}{city_no}A
        let mut created_address_tables = std::collections::HashSet::new();
        for address in data.addresses.values() {
            if address.district_code.len() >= 5 {
                let state_no = &address.district_code[0..2];
                let city_no = &address.district_code[2..5];
                let table_name = format!("pcode_{}{}A", state_no, city_no);
                
                if !created_address_tables.contains(&table_name) {
                    sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                    sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                    sql.push_str("    district_code VARCHAR(255) PRIMARY KEY,\n");
                    sql.push_str("    district_name VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    ri_name VARCHAR(255),\n");
                    sql.push_str("    admin_name VARCHAR(255)\n");
                    sql.push_str(");\n\n");
                    created_address_tables.insert(table_name.clone());
                }
            }
        }
        
        // Insert address data
        for address in data.addresses.values() {
            if address.district_code.len() >= 5 {
                let state_no = &address.district_code[0..2];
                let city_no = &address.district_code[2..5];
                let table_name = format!("pcode_{}{}A", state_no, city_no);
                
                sql.push_str(&format!(
                    "INSERT INTO {} (district_code, district_name, ri_name, admin_name) VALUES ('{}', '{}', '{}', '{}');\n",
                    table_name,
                    address.district_code,
                    address.district_name.replace("'", "''"),
                    address.ri_name.replace("'", "''"),
                    address.admin_name.replace("'", "''")
                ));
            }
        }
        sql.push_str("\n");
        
        // Step 21: Create building tables pcode_{state_no}{city_no}{district_no}
        let mut created_building_tables = std::collections::HashSet::new();
        for (building_key, buildings) in &data.buildings {
            if let Some(first_building) = buildings.first() {
                // Extract state, city, district from building management code
                if first_building.building_code.len() >= 7 {
                    let state_no = &first_building.building_code[0..2];
                    let city_no = &first_building.building_code[2..5];
                    let district_no = &first_building.building_code[5..7];
                    
                    let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);
                    
                    if !created_building_tables.contains(&table_name) {
                        sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                        sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                        sql.push_str("    street_code VARCHAR(255) PRIMARY KEY,\n");
                        sql.push_str("    building_main VARCHAR(255),\n");
                        sql.push_str("    building_sub VARCHAR(255),\n");
                        sql.push_str("    building_code VARCHAR(255),\n");
                        sql.push_str("    building_name VARCHAR(255),\n");
                        sql.push_str("    mountain VARCHAR(10),\n");
                        sql.push_str("    ground_main VARCHAR(255),\n");
                        sql.push_str("    district_order VARCHAR(255),\n");
                        sql.push_str("    ground_sub VARCHAR(255),\n");
                        sql.push_str("    street_code_state_no VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(street_code, 1, 2)) STORED,\n");
                        sql.push_str("    street_code_city_no VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(street_code, 3, 3)) STORED,\n");
                        sql.push_str("    building_code_state_no VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(building_code, 1, 2)) STORED,\n");
                        sql.push_str("    building_code_city_no VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(building_code, 3, 3)) STORED\n");
                        sql.push_str(");\n\n");
                        created_building_tables.insert(table_name.clone());
                    }
                }
            }
        }
        
        // Insert building data
        for (_building_key, buildings) in &data.buildings {
            if let Some(first_building) = buildings.first() {
                if first_building.building_code.len() >= 7 {
                    let state_no = &first_building.building_code[0..2];
                    let city_no = &first_building.building_code[2..5];
                    let district_no = &first_building.building_code[5..7];
                    let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);
                    
                    for building in buildings {
                        sql.push_str(&format!(
                            "INSERT INTO {} (street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, district_order, ground_sub) VALUES ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}');\n",
                            table_name,
                            building.street_code,
                            building.building_main.replace("'", "''"),
                            building.building_sub.replace("'", "''"),
                            building.building_code,
                            building.building_name.replace("'", "''"),
                            building.mountain,
                            building.ground_main.replace("'", "''"),
                            building.district_order.replace("'", "''"),
                            building.ground_sub.replace("'", "''")
                        ));
                    }
                }
            }
        }
        
        sql
    }
}

impl DatabaseExporter for PostgreSQLExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path) -> Result<()> {
        let sql = self.generate_sql(data);
        fs::write(output_path, sql).await
            .context("Failed to write PostgreSQL dump")?;
        Ok(())
    }
    
    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize) -> Result<()> {
        let sql = self.generate_sql_with_limit(data, limit_per_table);
        fs::write(output_path, sql).await
            .context("Failed to write PostgreSQL dump")?;
        Ok(())
    }
}

pub struct MySQLExporter;

impl MySQLExporter {
    pub fn new() -> Self {
        Self
    }
    
    fn generate_sql(&self, data: &PostcodeData) -> String {
        self.generate_sql_with_limit(data, 0)
    }
    
    fn generate_sql_with_limit(&self, data: &PostcodeData, limit_per_table: usize) -> String {
        let mut sql = String::new();
        
        sql.push_str("-- MySQL dump for Korean postcode data\n");
        sql.push_str("-- Generated according to detailed specification\n");
        sql.push_str("SET NAMES utf8mb4;\n");
        sql.push_str("SET CHARACTER SET utf8mb4;\n\n");
        
        // Step 2: Create main pcode table (state table)
        sql.push_str("DROP TABLE IF EXISTS `pcode`;\n");
        sql.push_str("CREATE TABLE `pcode` (\n");
        sql.push_str("    `state_no` INT PRIMARY KEY,\n");
        sql.push_str("    `state` VARCHAR(255) NOT NULL,\n");
        sql.push_str("    `state_en` VARCHAR(255) NOT NULL\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        // Insert state data
        let limited_states: Vec<_> = if limit_per_table > 0 {
            data.states.values().take(limit_per_table).collect()
        } else {
            data.states.values().collect()
        };
        
        for state in limited_states {
            sql.push_str(&format!(
                "INSERT INTO `pcode` (`state_no`, `state`, `state_en`) VALUES ({}, '{}', '{}');\n",
                state.state_no, 
                state.state.replace("'", "\\'"), 
                state.state_en.replace("'", "\\'")
            ));
        }
        sql.push_str("\n");
        
        // Step 6-8: Create city-level tables pcode_{state_no}
        for state in data.states.values() {
            let table_name = format!("`pcode_{:02}`", state.state_no);
            sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
            sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
            sql.push_str("    `city_no` INT PRIMARY KEY,\n");
            sql.push_str("    `city` VARCHAR(255) NOT NULL,\n");
            sql.push_str("    `city_en` VARCHAR(255) NOT NULL\n");
            sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
            
            // Insert city data for this state
            let cities_for_state: Vec<_> = data.cities.iter()
                .filter(|((state_no, _), _)| *state_no == state.state_no)
                .collect();
            
            let limited_cities = if limit_per_table > 0 {
                cities_for_state.into_iter().take(limit_per_table).collect::<Vec<_>>()
            } else {
                cities_for_state
            };
            
            for ((_, _city_no), city) in limited_cities {
                sql.push_str(&format!(
                    "INSERT INTO {} (`city_no`, `city`, `city_en`) VALUES ({}, '{}', '{}');\n",
                    table_name,
                    city.city_no,
                    city.city.replace("'", "\\'"),
                    city.city_en.replace("'", "\\'")
                ));
            }
            sql.push_str("\n");
        }
        
        // Step 12-14: Create district-level tables pcode_{state_no}{city_no}
        let mut created_district_tables = std::collections::HashSet::new();
        for ((state_no, city_no, _), _) in &data.districts {
            let table_name = format!("`pcode_{:02}{:03}`", state_no, city_no);
            if !created_district_tables.contains(&table_name) {
                sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
                sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                sql.push_str("    `district_no` INT PRIMARY KEY,\n");
                sql.push_str("    `district` VARCHAR(255) NOT NULL,\n");
                sql.push_str("    `district_en` VARCHAR(255) NOT NULL\n");
                sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
                created_district_tables.insert(table_name.clone());
            }
        }
        
        // Insert district data
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("`pcode_{:02}{:03}`", state_no, city_no);
            sql.push_str(&format!(
                "INSERT INTO {} (`district_no`, `district`, `district_en`) VALUES ({}, '{}', '{}');\n",
                table_name,
                district.district_no,
                district.district.replace("'", "\\'"),
                district.district_en.replace("'", "\\'")
            ));
        }
        sql.push_str("\n");
        
        // Step 17: Create street tables pcode_{state_no}{city_no}S
        let mut created_street_tables = std::collections::HashSet::new();
        for street in data.streets.values() {
            if street.street_code.len() >= 5 {
                let state_no = &street.street_code[0..2];
                let city_no = &street.street_code[2..5];
                let table_name = format!("`pcode_{}{}S`", state_no, city_no);
                
                if !created_street_tables.contains(&table_name) {
                    sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
                    sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                    sql.push_str("    `street_code` VARCHAR(255) PRIMARY KEY,\n");
                    sql.push_str("    `street` VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    `street_en` VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    `postcode` VARCHAR(10) NOT NULL,\n");
                    sql.push_str("    `district_code` VARCHAR(255) NOT NULL\n");
                    sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
                    created_street_tables.insert(table_name.clone());
                }
            }
        }
        
        // Insert street data
        for street in data.streets.values() {
            if street.street_code.len() >= 5 {
                let state_no = &street.street_code[0..2];
                let city_no = &street.street_code[2..5];
                let table_name = format!("`pcode_{}{}S`", state_no, city_no);
                
                sql.push_str(&format!(
                    "INSERT INTO {} (`street_code`, `street`, `street_en`, `postcode`, `district_code`) VALUES ('{}', '{}', '{}', '{}', '{}');\n",
                    table_name,
                    street.street_code,
                    street.street.replace("'", "\\'"),
                    street.street_en.replace("'", "\\'"),
                    street.postcode,
                    street.district_code
                ));
            }
        }
        sql.push_str("\n");
        
        // Step 19: Create address tables pcode_{state_no}{city_no}A
        let mut created_address_tables = std::collections::HashSet::new();
        for address in data.addresses.values() {
            if address.district_code.len() >= 5 {
                let state_no = &address.district_code[0..2];
                let city_no = &address.district_code[2..5];
                let table_name = format!("`pcode_{}{}A`", state_no, city_no);
                
                if !created_address_tables.contains(&table_name) {
                    sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
                    sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                    sql.push_str("    `district_code` VARCHAR(255) PRIMARY KEY,\n");
                    sql.push_str("    `district_name` VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    `ri_name` VARCHAR(255),\n");
                    sql.push_str("    `admin_name` VARCHAR(255)\n");
                    sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
                    created_address_tables.insert(table_name.clone());
                }
            }
        }
        
        // Insert address data
        for address in data.addresses.values() {
            if address.district_code.len() >= 5 {
                let state_no = &address.district_code[0..2];
                let city_no = &address.district_code[2..5];
                let table_name = format!("`pcode_{}{}A`", state_no, city_no);
                
                sql.push_str(&format!(
                    "INSERT INTO {} (`district_code`, `district_name`, `ri_name`, `admin_name`) VALUES ('{}', '{}', '{}', '{}');\n",
                    table_name,
                    address.district_code,
                    address.district_name.replace("'", "\\'"),
                    address.ri_name.replace("'", "\\'"),
                    address.admin_name.replace("'", "\\'")
                ));
            }
        }
        sql.push_str("\n");
        
        // Step 21: Create building tables pcode_{state_no}{city_no}{district_no}
        let mut created_building_tables = std::collections::HashSet::new();
        for (_building_key, buildings) in &data.buildings {
            if let Some(first_building) = buildings.first() {
                // Extract state, city, district from building management code
                if first_building.building_code.len() >= 7 {
                    let state_no = &first_building.building_code[0..2];
                    let city_no = &first_building.building_code[2..5];
                    let district_no = &first_building.building_code[5..7];
                    
                    let table_name = format!("`pcode_{}{}{}`", state_no, city_no, district_no);
                    
                    if !created_building_tables.contains(&table_name) {
                        sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
                        sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                        sql.push_str("    `street_code` VARCHAR(255) PRIMARY KEY,\n");
                        sql.push_str("    `building_main` VARCHAR(255),\n");
                        sql.push_str("    `building_sub` VARCHAR(255),\n");
                        sql.push_str("    `building_code` VARCHAR(255),\n");
                        sql.push_str("    `building_name` VARCHAR(255),\n");
                        sql.push_str("    `mountain` VARCHAR(10),\n");
                        sql.push_str("    `ground_main` VARCHAR(255),\n");
                        sql.push_str("    `district_order` VARCHAR(255),\n");
                        sql.push_str("    `ground_sub` VARCHAR(255),\n");
                        sql.push_str("    `street_code_state_no` VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(`street_code`, 1, 2)) STORED,\n");
                        sql.push_str("    `street_code_city_no` VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(`street_code`, 3, 3)) STORED,\n");
                        sql.push_str("    `building_code_state_no` VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(`building_code`, 1, 2)) STORED,\n");
                        sql.push_str("    `building_code_city_no` VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(`building_code`, 3, 3)) STORED\n");
                        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
                        created_building_tables.insert(table_name.clone());
                    }
                }
            }
        }
        
        // Insert building data
        for (_building_key, buildings) in &data.buildings {
            if let Some(first_building) = buildings.first() {
                if first_building.building_code.len() >= 7 {
                    let state_no = &first_building.building_code[0..2];
                    let city_no = &first_building.building_code[2..5];
                    let district_no = &first_building.building_code[5..7];
                    let table_name = format!("`pcode_{}{}{}`", state_no, city_no, district_no);
                    
                    for building in buildings {
                        sql.push_str(&format!(
                            "INSERT INTO {} (`street_code`, `building_main`, `building_sub`, `building_code`, `building_name`, `mountain`, `ground_main`, `district_order`, `ground_sub`) VALUES ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}');\n",
                            table_name,
                            building.street_code,
                            building.building_main.replace("'", "\\'"),
                            building.building_sub.replace("'", "\\'"),
                            building.building_code,
                            building.building_name.replace("'", "\\'"),
                            building.mountain,
                            building.ground_main.replace("'", "\\'"),
                            building.district_order.replace("'", "\\'"),
                            building.ground_sub.replace("'", "\\'")
                        ));
                    }
                }
            }
        }
        
        sql
    }
}

impl DatabaseExporter for MySQLExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path) -> Result<()> {
        let sql = self.generate_sql(data);
        fs::write(output_path, sql).await
            .context("Failed to write MySQL dump")?;
        Ok(())
    }
    
    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize) -> Result<()> {
        let sql = self.generate_sql_with_limit(data, limit_per_table);
        fs::write(output_path, sql).await
            .context("Failed to write MySQL dump")?;
        Ok(())
    }
}

pub struct SQLiteExporter;

impl SQLiteExporter {
    pub fn new() -> Self {
        Self
    }
    
    async fn create_connection_pool(db_path: &Path) -> Result<Pool<SqliteConnectionManager>> {
        let manager = SqliteConnectionManager::file(db_path);
        let pool = Pool::builder()
            .max_size(15) // Allow up to 15 concurrent connections
            .build(manager)
            .context("Failed to create SQLite connection pool")?;
        Ok(pool)
    }
}

impl DatabaseExporter for SQLiteExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path) -> Result<()> {
        self.export_with_limit(data, output_path, 0).await
    }
    
    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize) -> Result<()> {
        let pool = Self::create_connection_pool(output_path).await?;
        
        // (A) Create main state table - pcode
        {
            let pool_clone = pool.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                conn.execute(
                    "CREATE TABLE IF NOT EXISTS pcode (
                        state_no INTEGER PRIMARY KEY,
                        state TEXT NOT NULL,
                        state_en TEXT NOT NULL
                    )",
                    [],
                ).context("Failed to create pcode table")?;
                Ok(())
            }).await??;
        }

        // Enhanced multithreaded processing with optimal chunking and parallelism
        let state_task = {
            let pool_clone = pool.clone();
            let states = data.states.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;
                
                let limited_states: Vec<_> = if limit_per_table > 0 {
                    states.values().take(limit_per_table).collect()
                } else {
                    states.values().collect()
                };
                
                for state in limited_states {
                    tx.execute(
                        "INSERT OR REPLACE INTO pcode (state_no, state, state_en) VALUES (?1, ?2, ?3)",
                        params![state.state_no, state.state, state.state_en],
                    ).context("Failed to insert state data")?;
                }
                
                tx.commit().context("Failed to commit state data")?;
                Ok(())
            })
        };

        // (B) Multithreaded city tables - pcode_{state_no}
        let city_task = {
            let pool_clone = pool.clone();
            let states = data.states.clone();
            let cities = data.cities.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                use std::collections::HashMap;
                
                // Group cities by state for parallel processing
                let mut cities_by_state: HashMap<u8, Vec<_>> = HashMap::new();
                for ((state_no, _), city) in cities.iter() {
                    cities_by_state.entry(*state_no).or_default().push(city.clone());
                }

                // Process each state's cities in parallel
                let handles: Vec<_> = states.values().map(|state| {
                    let pool_clone = pool_clone.clone();
                    let state_cities = cities_by_state.get(&state.state_no).cloned().unwrap_or_default();
                    let state_no = state.state_no;
                    
                    std::thread::spawn(move || -> Result<()> {
                        let conn = pool_clone.get().context("Failed to get connection from pool")?;
                        let table_name = format!("pcode_{:02}", state_no);
                        
                        conn.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    city_no INTEGER PRIMARY KEY,
                                    city TEXT NOT NULL,
                                    city_en TEXT NOT NULL
                                )", table_name
                            ),
                            [],
                        ).context("Failed to create city table")?;
                        
                        // Batch inserts for better performance
                        let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;
                        
                        let limited_cities: Vec<_> = if limit_per_table > 0 {
                            state_cities.into_iter().take(limit_per_table).collect()
                        } else {
                            state_cities
                        };
                        
                        for city in limited_cities {
                            tx.execute(
                                &format!("INSERT OR REPLACE INTO {} (city_no, city, city_en) VALUES (?1, ?2, ?3)", table_name),
                                params![city.city_no, city.city, city.city_en],
                            ).context("Failed to insert city data")?;
                        }
                        tx.commit().context("Failed to commit city data")?;
                        Ok(())
                    })
                }).collect();

                for handle in handles {
                    handle.join().map_err(|_| anyhow::anyhow!("Thread panicked"))??;
                }
                Ok(())
            })
        };

        // (C) Multithreaded district tables - pcode_{state_no}{city_no}
        let district_task = {
            let pool_clone = pool.clone();
            let districts = data.districts.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                use std::collections::HashMap;
                
                // Group districts by table name for parallel processing
                let mut districts_by_table: HashMap<String, Vec<_>> = HashMap::new();
                for ((state_no, city_no, _), district) in districts.iter() {
                    let table_name = format!("pcode_{:02}{:03}", state_no, city_no);
                    districts_by_table.entry(table_name).or_default().push(district.clone());
                }

                // Process each district table in parallel with chunked batches
                let handles: Vec<_> = districts_by_table.into_iter().map(|(table_name, table_districts)| {
                    let pool_clone = pool_clone.clone();
                    
                    std::thread::spawn(move || -> Result<()> {
                        let conn = pool_clone.get().context("Failed to get connection from pool")?;
                        
                        conn.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    district_no INTEGER PRIMARY KEY,
                                    district TEXT NOT NULL,
                                    district_en TEXT NOT NULL
                                )", table_name
                            ),
                            [],
                        ).context("Failed to create district table")?;
                        
                        // Batch insert for better performance
                        let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;
                        
                        let limited_districts: Vec<_> = if limit_per_table > 0 {
                            table_districts.into_iter().take(limit_per_table).collect()
                        } else {
                            table_districts
                        };
                        
                        for district in limited_districts {
                            tx.execute(
                                &format!("INSERT OR REPLACE INTO {} (district_no, district, district_en) VALUES (?1, ?2, ?3)", table_name),
                                params![district.district_no, district.district, district.district_en],
                            ).context("Failed to insert district data")?;
                        }
                        tx.commit().context("Failed to commit district data")?;
                        Ok(())
                    })
                }).collect();

                for handle in handles {
                    handle.join().map_err(|_| anyhow::anyhow!("Thread panicked"))??;
                }
                Ok(())
            })
        };

        // (D) Multithreaded street tables - pcode_{state_no}{city_no}S
        let street_task = {
            let pool_clone = pool.clone();
            let streets = data.streets.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                use std::collections::HashMap;
                
                // Group streets by table name for parallel processing
                let mut streets_by_table: HashMap<String, Vec<_>> = HashMap::new();
                for street in streets.values() {
                    if street.street_code.len() >= 5 {
                        let state_no = &street.street_code[0..2];
                        let city_no = &street.street_code[2..5];
                        let table_name = format!("pcode_{}{}S", state_no, city_no);
                        streets_by_table.entry(table_name).or_default().push(street.clone());
                    }
                }

                // Process each street table in parallel with optimized batching
                let handles: Vec<_> = streets_by_table.into_iter().map(|(table_name, table_streets)| {
                    let pool_clone = pool_clone.clone();
                    
                    std::thread::spawn(move || -> Result<()> {
                        let conn = pool_clone.get().context("Failed to get connection from pool")?;
                        
                        conn.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    street_code TEXT PRIMARY KEY,
                                    street TEXT NOT NULL,
                                    street_en TEXT NOT NULL,
                                    postcode TEXT NOT NULL,
                                    district_code TEXT NOT NULL
                                )", table_name
                            ),
                            [],
                        ).context("Failed to create street table")?;
                        
                        // Optimized batch insert with chunking for large datasets
                        const BATCH_SIZE: usize = 1000;
                        
                        let limited_streets: Vec<_> = if limit_per_table > 0 {
                            table_streets.into_iter().take(limit_per_table).collect()
                        } else {
                            table_streets
                        };
                        
                        for chunk in limited_streets.chunks(BATCH_SIZE) {
                            let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;
                            for street in chunk {
                                tx.execute(
                                    &format!("INSERT OR REPLACE INTO {} (street_code, street, street_en, postcode, district_code) VALUES (?1, ?2, ?3, ?4, ?5)", table_name),
                                    params![street.street_code, street.street, street.street_en, street.postcode, street.district_code],
                                ).context("Failed to insert street data")?;
                            }
                            tx.commit().context("Failed to commit street data")?;
                        }
                        Ok(())
                    })
                }).collect();

                for handle in handles {
                    handle.join().map_err(|_| anyhow::anyhow!("Thread panicked"))??;
                }
                Ok(())
            })
        };

        // (E) Multithreaded address tables - pcode_{state_no}{city_no}A
        let address_task = {
            let pool_clone = pool.clone();
            let addresses = data.addresses.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                use std::collections::HashMap;
                
                // Group addresses by table name for parallel processing
                let mut addresses_by_table: HashMap<String, Vec<_>> = HashMap::new();
                for address in addresses.values() {
                    if address.district_code.len() >= 5 {
                        let state_no = &address.district_code[0..2];
                        let city_no = &address.district_code[2..5];
                        let table_name = format!("pcode_{}{}A", state_no, city_no);
                        addresses_by_table.entry(table_name).or_default().push(address.clone());
                    }
                }

                // Process each address table in parallel with chunked processing
                let handles: Vec<_> = addresses_by_table.into_iter().map(|(table_name, table_addresses)| {
                    let pool_clone = pool_clone.clone();
                    
                    std::thread::spawn(move || -> Result<()> {
                        let conn = pool_clone.get().context("Failed to get connection from pool")?;
                        
                        conn.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    district_code TEXT PRIMARY KEY,
                                    district_name TEXT NOT NULL,
                                    ri_name TEXT,
                                    admin_name TEXT
                                )", table_name
                            ),
                            [],
                        ).context("Failed to create address table")?;
                        
                        // Chunked batch processing for large address datasets
                        const BATCH_SIZE: usize = 1000;
                        
                        let limited_addresses: Vec<_> = if limit_per_table > 0 {
                            table_addresses.into_iter().take(limit_per_table).collect()
                        } else {
                            table_addresses
                        };
                        
                        for chunk in limited_addresses.chunks(BATCH_SIZE) {
                            let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;
                            for address in chunk {
                                tx.execute(
                                    &format!("INSERT OR REPLACE INTO {} (district_code, district_name, ri_name, admin_name) VALUES (?1, ?2, ?3, ?4)", table_name),
                                    params![address.district_code, address.district_name, address.ri_name, address.admin_name],
                                ).context("Failed to insert address data")?;
                            }
                            tx.commit().context("Failed to commit address data")?;
                        }
                        Ok(())
                    })
                }).collect();

                for handle in handles {
                    handle.join().map_err(|_| anyhow::anyhow!("Thread panicked"))??;
                }
                Ok(())
            })
        };

        // (F) Multithreaded building tables - pcode_{state_no}{city_no}{district_no}
        let building_task = {
            let pool_clone = pool.clone();
            let buildings = data.buildings.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                use std::collections::HashMap;
                
                // Group buildings by table name for parallel processing
                let mut buildings_by_table: HashMap<String, Vec<_>> = HashMap::new();
                for (_building_key, buildings_list) in buildings.iter() {
                    if let Some(first_building) = buildings_list.first() {
                        if first_building.building_code.len() >= 7 {
                            let state_no = &first_building.building_code[0..2];
                            let city_no = &first_building.building_code[2..5];
                            let district_no = &first_building.building_code[5..7];
                            let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);
                            buildings_by_table.entry(table_name).or_default().extend(buildings_list.iter().cloned());
                        }
                    }
                }

                // Process building tables in parallel with aggressive chunking for large datasets
                let handles: Vec<_> = buildings_by_table.into_iter().map(|(table_name, table_buildings)| {
                    let pool_clone = pool_clone.clone();
                    
                    std::thread::spawn(move || -> Result<()> {
                        let conn = pool_clone.get().context("Failed to get connection from pool")?;
                        
                        conn.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    street_code TEXT PRIMARY KEY,
                                    building_main TEXT,
                                    building_sub TEXT,
                                    building_code TEXT,
                                    building_name TEXT,
                                    mountain TEXT,
                                    ground_main TEXT,
                                    district_order TEXT,
                                    ground_sub TEXT,
                                    street_code_state_no TEXT GENERATED ALWAYS AS (substr(street_code, 1, 2)) STORED,
                                    street_code_city_no TEXT GENERATED ALWAYS AS (substr(street_code, 3, 3)) STORED,
                                    building_code_state_no TEXT GENERATED ALWAYS AS (substr(building_code, 1, 2)) STORED,
                                    building_code_city_no TEXT GENERATED ALWAYS AS (substr(building_code, 3, 3)) STORED
                                )", table_name
                            ),
                            [],
                        ).context("Failed to create building table")?;
                        
                        // Aggressive chunking for buildings (typically the largest dataset)
                        const BATCH_SIZE: usize = 500;
                        
                        let limited_buildings: Vec<_> = if limit_per_table > 0 {
                            table_buildings.into_iter().take(limit_per_table).collect()
                        } else {
                            table_buildings
                        };
                        
                        for chunk in limited_buildings.chunks(BATCH_SIZE) {
                            let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;
                            for building in chunk {
                                tx.execute(
                                    &format!("INSERT OR REPLACE INTO {} (street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, district_order, ground_sub) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", table_name),
                                    params![
                                        building.street_code,
                                        building.building_main,
                                        building.building_sub,
                                        building.building_code,
                                        building.building_name,
                                        building.mountain,
                                        building.ground_main,
                                        building.district_order,
                                        building.ground_sub
                                    ],
                                ).context("Failed to insert building data")?;
                            }
                            tx.commit().context("Failed to commit building data")?;
                        }
                        Ok(())
                    })
                }).collect();

                for handle in handles {
                    handle.join().map_err(|_| anyhow::anyhow!("Thread panicked"))??;
                }
                Ok(())
            })
        };

        // Execute all table operations concurrently for maximum parallelism
        let (_, _, _, _, _, _) = tokio::try_join!(
            state_task,
            city_task,
            district_task,
            street_task,
            address_task,
            building_task
        )?;
        
        info!("SQLite database created with {} states, {} cities, {} districts, {} streets, {} addresses, {} building groups", 
              data.states.len(), data.cities.len(), data.districts.len(), 
              data.streets.len(), data.addresses.len(), data.buildings.len());
        
        Ok(())
    }
}
