use anyhow::{Result, Context};
use log::info;
use rusqlite::{Connection, params};
use std::path::Path;
use tokio::fs;

use crate::parser::PostcodeData;

pub trait DatabaseExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path) -> Result<()>;
}

pub struct PostgreSQLExporter;

impl PostgreSQLExporter {
    pub fn new() -> Self {
        Self
    }
    
    fn generate_sql(&self, data: &PostcodeData) -> String {
        let mut sql = String::new();
        
        // Create main state table
        sql.push_str("-- PostgreSQL dump for Korean postcode data\n");
        sql.push_str("DROP TABLE IF EXISTS pcode CASCADE;\n");
        sql.push_str("CREATE TABLE pcode (\n");
        sql.push_str("    state_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state VARCHAR(255) NOT NULL,\n");
        sql.push_str("    state_en VARCHAR(255) NOT NULL\n");
        sql.push_str(");\n\n");
        
        // Insert state data
        for state in data.states.values() {
            sql.push_str(&format!(
                "INSERT INTO pcode (state_no, state, state_en) VALUES ({}, '{}', '{}');\n",
                state.state_no, 
                state.state.replace("'", "''"), 
                state.state_en.replace("'", "''")
            ));
        }
        sql.push_str("\n");
        
        // Create city tables for each state
        for state in data.states.values() {
            let table_name = format!("pcode_{}", state.state_no);
            sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
            sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
            sql.push_str("    city_no INTEGER PRIMARY KEY,\n");
            sql.push_str("    city VARCHAR(255) NOT NULL,\n");
            sql.push_str("    city_en VARCHAR(255) NOT NULL\n");
            sql.push_str(");\n\n");
            
            // Insert city data for this state
            for ((state_no, _city_no), city) in &data.cities {
                if *state_no == state.state_no {
                    sql.push_str(&format!(
                        "INSERT INTO {} (city_no, city, city_en) VALUES ({}, '{}', '{}');\n",
                        table_name,
                        city.city_no,
                        city.city.replace("'", "''"),
                        city.city_en.replace("'", "''")
                    ));
                }
            }
            sql.push_str("\n");
        }
        
        // Create district tables
        for ((state_no, city_no, _), _) in &data.districts {
            let table_name = format!("pcode_{}{}", state_no, city_no);
            if !sql.contains(&format!("CREATE TABLE {} (", table_name)) {
                sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                sql.push_str("    district_no INTEGER PRIMARY KEY,\n");
                sql.push_str("    district VARCHAR(255) NOT NULL,\n");
                sql.push_str("    district_en VARCHAR(255) NOT NULL\n");
                sql.push_str(");\n\n");
            }
        }
        
        // Insert district data
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("pcode_{}{}", state_no, city_no);
            sql.push_str(&format!(
                "INSERT INTO {} (district_no, district, district_en) VALUES ({}, '{}', '{}');\n",
                table_name,
                district.district_no,
                district.district.replace("'", "''"),
                district.district_en.replace("'", "''")
            ));
        }
        
        // Create street tables
        for street in data.streets.values() {
            if street.street_code.len() >= 5 {
                let state_no = &street.street_code[0..2];
                let city_no = &street.street_code[2..5];
                let table_name = format!("pcode_{}{}S", state_no, city_no);
                
                if !sql.contains(&format!("CREATE TABLE {} (", table_name)) {
                    sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                    sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                    sql.push_str("    street_code VARCHAR(255) PRIMARY KEY,\n");
                    sql.push_str("    street VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    street_en VARCHAR(255) NOT NULL,\n");
                    sql.push_str("    postcode VARCHAR(10) NOT NULL,\n");
                    sql.push_str("    district_code VARCHAR(255) NOT NULL\n");
                    sql.push_str(");\n\n");
                }
                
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
        
        // Create address tables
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
        
        // Create building tables
        for (_building_key, buildings) in &data.buildings {
            // Extract state, city, district from building code pattern
            if let Some(first_building) = buildings.first() {
                if first_building.street_code.len() >= 5 {
                    let state_no = &first_building.street_code[0..2];
                    let city_no = &first_building.street_code[2..5];
                    
                    // Try to extract district from building code
                    let district_no = if first_building.building_code.len() >= 7 {
                        &first_building.building_code[5..7]
                    } else {
                        "00"
                    };
                    
                    let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);
                    
                    if !sql.contains(&format!("CREATE TABLE {} (", table_name)) {
                        sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                        sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                        sql.push_str("    id SERIAL PRIMARY KEY,\n");
                        sql.push_str("    street_code VARCHAR(255),\n");
                        sql.push_str("    building_main VARCHAR(255),\n");
                        sql.push_str("    building_sub VARCHAR(255),\n");
                        sql.push_str("    building_code VARCHAR(255),\n");
                        sql.push_str("    building_name VARCHAR(255),\n");
                        sql.push_str("    mountain VARCHAR(10),\n");
                        sql.push_str("    ground_main VARCHAR(255),\n");
                        sql.push_str("    district_order VARCHAR(255),\n");
                        sql.push_str("    ground_sub VARCHAR(255)\n");
                        sql.push_str(");\n\n");
                    }
                    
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
}

pub struct MySQLExporter;

impl MySQLExporter {
    pub fn new() -> Self {
        Self
    }
    
    fn generate_sql(&self, data: &PostcodeData) -> String {
        let mut sql = String::new();
        
        sql.push_str("-- MySQL dump for Korean postcode data\n");
        sql.push_str("SET NAMES utf8mb4;\n");
        sql.push_str("SET CHARACTER SET utf8mb4;\n\n");
        
        // Similar structure to PostgreSQL but with MySQL syntax
        sql.push_str("DROP TABLE IF EXISTS `pcode`;\n");
        sql.push_str("CREATE TABLE `pcode` (\n");
        sql.push_str("    `state_no` INT PRIMARY KEY,\n");
        sql.push_str("    `state` VARCHAR(255) NOT NULL,\n");
        sql.push_str("    `state_en` VARCHAR(255) NOT NULL\n");
        sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        // Insert state data
        for state in data.states.values() {
            sql.push_str(&format!(
                "INSERT INTO `pcode` (`state_no`, `state`, `state_en`) VALUES ({}, '{}', '{}');\n",
                state.state_no, 
                state.state.replace("'", "\\'"), 
                state.state_en.replace("'", "\\'")
            ));
        }
        sql.push_str("\n");
        
        // Create city tables for each state
        for state in data.states.values() {
            let table_name = format!("`pcode_{}`", state.state_no);
            sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
            sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
            sql.push_str("    `city_no` INT PRIMARY KEY,\n");
            sql.push_str("    `city` VARCHAR(255) NOT NULL,\n");
            sql.push_str("    `city_en` VARCHAR(255) NOT NULL\n");
            sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
            
            // Insert city data for this state
            for ((state_no, _city_no), city) in &data.cities {
                if *state_no == state.state_no {
                    sql.push_str(&format!(
                        "INSERT INTO {} (`city_no`, `city`, `city_en`) VALUES ({}, '{}', '{}');\n",
                        table_name,
                        city.city_no,
                        city.city.replace("'", "\\'"),
                        city.city_en.replace("'", "\\'")
                    ));
                }
            }
            sql.push_str("\n");
        }
        
        // Create district tables
        let mut created_tables = std::collections::HashSet::new();
        for ((state_no, city_no, _), _) in &data.districts {
            let table_name = format!("`pcode_{}{}`", state_no, city_no);
            if !created_tables.contains(&table_name) {
                sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
                sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                sql.push_str("    `district_no` INT PRIMARY KEY,\n");
                sql.push_str("    `district` VARCHAR(255) NOT NULL,\n");
                sql.push_str("    `district_en` VARCHAR(255) NOT NULL\n");
                sql.push_str(") ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
                created_tables.insert(table_name.clone());
            }
        }
        
        // Insert district data
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("`pcode_{}{}`", state_no, city_no);
            sql.push_str(&format!(
                "INSERT INTO {} (`district_no`, `district`, `district_en`) VALUES ({}, '{}', '{}');\n",
                table_name,
                district.district_no,
                district.district.replace("'", "\\'"),
                district.district_en.replace("'", "\\'")
            ));
        }
        sql.push_str("\n");
        
        // Create street tables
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
        
        // Create address tables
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
}

pub struct SQLiteExporter;

impl SQLiteExporter {
    pub fn new() -> Self {
        Self
    }
}

impl DatabaseExporter for SQLiteExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path) -> Result<()> {
        let conn = Connection::open(output_path)
            .context("Failed to create SQLite database")?;
        
        // Create main state table
        conn.execute(
            "CREATE TABLE IF NOT EXISTS pcode (
                state_no INTEGER PRIMARY KEY,
                state TEXT NOT NULL,
                state_en TEXT NOT NULL
            )",
            [],
        ).context("Failed to create pcode table")?;
        
        // Insert state data
        for state in data.states.values() {
            conn.execute(
                "INSERT OR REPLACE INTO pcode (state_no, state, state_en) VALUES (?1, ?2, ?3)",
                params![state.state_no, state.state, state.state_en],
            ).context("Failed to insert state data")?;
        }
        
        // Create and populate city tables
        for state in data.states.values() {
            let table_name = format!("pcode_{}", state.state_no);
            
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
            
            // Insert city data for this state
            for ((state_no, _city_no), city) in &data.cities {
                if *state_no == state.state_no {
                    conn.execute(
                        &format!("INSERT OR REPLACE INTO {} (city_no, city, city_en) VALUES (?1, ?2, ?3)", table_name),
                        params![city.city_no, city.city, city.city_en],
                    ).context("Failed to insert city data")?;
                }
            }
        }
        
        // Create and populate district tables
        let mut created_district_tables = std::collections::HashSet::new();
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("pcode_{}{}", state_no, city_no);
            
            if !created_district_tables.contains(&table_name) {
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
                
                created_district_tables.insert(table_name.clone());
            }
            
            conn.execute(
                &format!("INSERT OR REPLACE INTO {} (district_no, district, district_en) VALUES (?1, ?2, ?3)", table_name),
                params![district.district_no, district.district, district.district_en],
            ).context("Failed to insert district data")?;
        }
        
        // Create and populate street tables
        let mut created_street_tables = std::collections::HashSet::new();
        for street in data.streets.values() {
            if street.street_code.len() >= 5 {
                let state_no = &street.street_code[0..2];
                let city_no = &street.street_code[2..5];
                let table_name = format!("pcode_{}{}S", state_no, city_no);
                
                if !created_street_tables.contains(&table_name) {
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
                    
                    created_street_tables.insert(table_name.clone());
                }
                
                conn.execute(
                    &format!("INSERT OR REPLACE INTO {} (street_code, street, street_en, postcode, district_code) VALUES (?1, ?2, ?3, ?4, ?5)", table_name),
                    params![street.street_code, street.street, street.street_en, street.postcode, street.district_code],
                ).context("Failed to insert street data")?;
            }
        }
        
        // Create and populate address tables
        let mut created_address_tables = std::collections::HashSet::new();
        for address in data.addresses.values() {
            if address.district_code.len() >= 5 {
                let state_no = &address.district_code[0..2];
                let city_no = &address.district_code[2..5];
                let table_name = format!("pcode_{}{}A", state_no, city_no);
                
                if !created_address_tables.contains(&table_name) {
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
                    
                    created_address_tables.insert(table_name.clone());
                }
                
                conn.execute(
                    &format!("INSERT OR REPLACE INTO {} (district_code, district_name, ri_name, admin_name) VALUES (?1, ?2, ?3, ?4)", table_name),
                    params![address.district_code, address.district_name, address.ri_name, address.admin_name],
                ).context("Failed to insert address data")?;
            }
        }
        
        // Create and populate building tables
        let mut created_building_tables = std::collections::HashSet::new();
        for (_building_key, buildings) in &data.buildings {
            if let Some(first_building) = buildings.first() {
                if first_building.street_code.len() >= 5 {
                    let state_no = &first_building.street_code[0..2];
                    let city_no = &first_building.street_code[2..5];
                    
                    let district_no = if first_building.building_code.len() >= 7 {
                        &first_building.building_code[5..7]
                    } else {
                        "00"
                    };
                    
                    let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);
                    
                    if !created_building_tables.contains(&table_name) {
                        conn.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                                    street_code TEXT,
                                    building_main TEXT,
                                    building_sub TEXT,
                                    building_code TEXT,
                                    building_name TEXT,
                                    mountain TEXT,
                                    ground_main TEXT,
                                    district_order TEXT,
                                    ground_sub TEXT
                                )", table_name
                            ),
                            [],
                        ).context("Failed to create building table")?;
                        
                        created_building_tables.insert(table_name.clone());
                    }
                    
                    for building in buildings {
                        conn.execute(
                            &format!("INSERT INTO {} (street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, district_order, ground_sub) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", table_name),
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
                }
            }
        }
        
        info!("SQLite database created with {} states, {} cities, {} districts, {} streets, {} addresses, {} building groups", 
              data.states.len(), data.cities.len(), data.districts.len(), 
              data.streets.len(), data.addresses.len(), data.buildings.len());
        
        Ok(())
    }
}
