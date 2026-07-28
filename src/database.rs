use anyhow::{Result, Context};
use log::info;
use r2d2_sqlite::SqliteConnectionManager;
use r2d2::Pool;
use rusqlite::params;
use std::path::Path;
use tokio::fs;
use std::sync::{Arc, Mutex};

use crate::parser::{PostcodeData, StreamingParser};

pub trait DatabaseExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path, minimal: bool) -> Result<()>;
    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize, minimal: bool) -> Result<()>;
    async fn export_streaming(&self, input_path: &Path, output_path: &Path, minimal: bool) -> Result<()>;
}

pub struct PostgreSQLExporter;

impl PostgreSQLExporter {
    pub fn new() -> Self {
        Self
    }

    fn generate_sql(&self, data: &PostcodeData, minimal: bool) -> String {
        self.generate_sql_with_limit(data, 0, minimal)
    }

    fn generate_sql_with_limit(&self, data: &PostcodeData, limit_per_table: usize, minimal: bool) -> String {
        let mut sql = String::new();

        // PostgreSQL dump header
        sql.push_str("-- PostgreSQL dump for Korean postcode data\n");
        sql.push_str("-- Generated according to detailed specification\n\n");

        // Step 2: Create main pcode table (state table)
        sql.push_str("DROP TABLE IF EXISTS pcode CASCADE;\n");
        sql.push_str("CREATE TABLE pcode (\n");
        sql.push_str("    state_no INTEGER PRIMARY KEY,\n");
        sql.push_str("    state VARCHAR(255) NOT NULL");
        if !minimal {
            sql.push_str(",\n    state_en VARCHAR(255) NOT NULL");
        }
        sql.push_str("\n);\n\n");

        // Insert state data
        let limited_states: Vec<_> = if limit_per_table > 0 {
            data.states.values().take(limit_per_table).collect()
        } else {
            data.states.values().collect()
        };

        for state in limited_states {
            if minimal {
                sql.push_str(&format!(
                    "INSERT INTO pcode (state_no, state) VALUES ({}, '{}');\n",
                    state.state_no,
                    state.state.replace("'", "''")
                ));
            } else {
                sql.push_str(&format!(
                    "INSERT INTO pcode (state_no, state, state_en) VALUES ({}, '{}', '{}');\n",
                    state.state_no,
                    state.state.replace("'", "''"),
                    state.state_en.replace("'", "''")
                ));
            }
        }
        sql.push_str("\n");
        
        // Step 6-8: Create city-level tables pcode_{state_no}
        for state in data.states.values() {
            let table_name = format!("pcode_{:02}", state.state_no);
            sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
            sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
            sql.push_str("    city_no INTEGER PRIMARY KEY,\n");
            sql.push_str("    city VARCHAR(255) NOT NULL");
            if !minimal {
                sql.push_str(",\n    city_en VARCHAR(255) NOT NULL");
            }
            sql.push_str("\n);\n\n");
            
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
                if minimal {
                    sql.push_str(&format!(
                        "INSERT INTO {} (city_no, city) VALUES ({}, '{}');\n",
                        table_name,
                        city.city_no,
                        city.city.replace("'", "''")
                    ));
                } else {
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
        
        // Step 12-14: Create district-level tables pcode_{state_no}{city_no}
        let mut created_district_tables = std::collections::HashSet::new();
        for ((state_no, city_no, _), _) in &data.districts {
            let table_name = format!("pcode_{:02}{:03}", state_no, city_no);
            if !created_district_tables.contains(&table_name) {
                sql.push_str(&format!("DROP TABLE IF EXISTS {} CASCADE;\n", table_name));
                sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                sql.push_str("    district_no INTEGER PRIMARY KEY,\n");
                sql.push_str("    district VARCHAR(255) NOT NULL");
                if !minimal {
                    sql.push_str(",\n    district_en VARCHAR(255) NOT NULL");
                }
                sql.push_str("\n);\n\n");
                created_district_tables.insert(table_name.clone());
            }
        }
        
        // Insert district data
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("pcode_{:02}{:03}", state_no, city_no);
            if minimal {
                sql.push_str(&format!(
                    "INSERT INTO {} (district_no, district) VALUES ({}, '{}');\n",
                    table_name,
                    district.district_no,
                    district.district.replace("'", "''")
                ));
            } else {
                sql.push_str(&format!(
                    "INSERT INTO {} (district_no, district, district_en) VALUES ({}, '{}', '{}');\n",
                    table_name,
                    district.district_no,
                    district.district.replace("'", "''"),
                    district.district_en.replace("'", "''")
                ));
            }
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
                    sql.push_str("    street VARCHAR(255) NOT NULL");
                    if !minimal {
                        sql.push_str(",\n    street_en VARCHAR(255) NOT NULL");
                    }
                    sql.push_str(",\n    postcode VARCHAR(10) NOT NULL,\n");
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

                if minimal {
                    sql.push_str(&format!(
                        "INSERT INTO {} (street_code, street, postcode, district_code) VALUES ('{}', '{}', '{}', '{}');\n",
                        table_name,
                        street.street_code,
                        street.street.replace("'", "''"),
                        street.postcode,
                        street.district_code
                    ));
                } else {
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
        for (_building_key, buildings) in &data.buildings {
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
                        sql.push_str("    ground_main VARCHAR(255)");
                        if !minimal {
                            sql.push_str(",\n    district_order VARCHAR(255)");
                        }
                        sql.push_str(",\n    ground_sub VARCHAR(255)");
                        if !minimal {
                            sql.push_str(",\n    street_code_state_no VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(street_code, 1, 2)) STORED");
                            sql.push_str(",\n    street_code_city_no VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(street_code, 3, 3)) STORED");
                            sql.push_str(",\n    building_code_state_no VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(building_code, 1, 2)) STORED");
                            sql.push_str(",\n    building_code_city_no VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(building_code, 3, 3)) STORED");
                        }
                        sql.push_str("\n);\n\n");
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
                        if minimal {
                            sql.push_str(&format!(
                                "INSERT INTO {} (street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, ground_sub) VALUES ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}');\n",
                                table_name,
                                building.street_code,
                                building.building_main.replace("'", "''"),
                                building.building_sub.replace("'", "''"),
                                building.building_code,
                                building.building_name.replace("'", "''"),
                                building.mountain,
                                building.ground_main.replace("'", "''"),
                                building.ground_sub.replace("'", "''")
                            ));
                        } else {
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
        }
        
        sql
    }
}

impl DatabaseExporter for PostgreSQLExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path, minimal: bool) -> Result<()> {
        let sql = self.generate_sql(data, minimal);
        fs::write(output_path, sql).await
            .context("Failed to write PostgreSQL dump")?;
        Ok(())
    }

    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize, minimal: bool) -> Result<()> {
        let sql = self.generate_sql_with_limit(data, limit_per_table, minimal);
        fs::write(output_path, sql).await
            .context("Failed to write PostgreSQL dump")?;
        Ok(())
    }

    async fn export_streaming(&self, input_path: &Path, output_path: &Path, minimal: bool) -> Result<()> {
        let streaming_parser = StreamingParser::new(Some(1000), None);
        let output_file = Arc::new(Mutex::new(
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(output_path)
                .context("Failed to create output file")?
        ));

        // Write schema first
        {
            let mut file = output_file.lock().unwrap();
            use std::io::Write;
            writeln!(file, "-- PostgreSQL dump for Korean postcode data (streaming)")?;
            writeln!(file, "-- Generated according to detailed specification\n")?;
        }

        streaming_parser.parse_file_streamed(input_path, move |chunk| {
            let output_file = Arc::clone(&output_file);
            async move {
                let mut accumulated_data = PostcodeData::default();
                
                // Process this chunk and accumulate data
                for line in chunk {
                    // Merge states
                    for state in line.states {
                        accumulated_data.states.insert(state.state_no, state);
                    }
                    
                    // Handle other data types similarly...
                    if let Some(street) = line.street {
                        accumulated_data.streets.insert(street.street_code.clone(), street);
                    }
                    
                    if let Some(address) = line.address {
                        accumulated_data.addresses.insert(address.district_code.clone(), address);
                    }
                    
                    if let Some((key, building)) = line.building {
                        accumulated_data.buildings.entry(key).or_insert_with(Vec::new).push(building);
                    }
                }

                // Generate SQL for this chunk and append to file
                let exporter = PostgreSQLExporter::new();
                let chunk_sql = exporter.generate_sql(&accumulated_data, minimal);
                
                {
                    let mut file = output_file.lock().unwrap();
                    use std::io::Write;
                    write!(file, "{}", chunk_sql)?;
                }
                
                Ok(())
            }
        }).await?;

        info!("Streaming PostgreSQL export completed");
        Ok(())
    }
}

pub struct MySQLExporter;

impl MySQLExporter {
    pub fn new() -> Self {
        Self
    }

    fn generate_sql(&self, data: &PostcodeData, minimal: bool) -> String {
        self.generate_sql_with_limit(data, 0, minimal)
    }

    fn generate_sql_with_limit(&self, data: &PostcodeData, limit_per_table: usize, minimal: bool) -> String {
        let mut sql = String::new();
        
        sql.push_str("-- MySQL dump for Korean postcode data\n");
        sql.push_str("-- Generated according to detailed specification\n");
        sql.push_str("SET NAMES utf8mb4;\n");
        sql.push_str("SET CHARACTER SET utf8mb4;\n\n");
        
        // Step 2: Create main pcode table (state table)
        sql.push_str("DROP TABLE IF EXISTS `pcode`;\n");
        sql.push_str("CREATE TABLE `pcode` (\n");
        sql.push_str("    `state_no` INT PRIMARY KEY,\n");
        sql.push_str("    `state` VARCHAR(255) NOT NULL");
        if !minimal {
            sql.push_str(",\n    `state_en` VARCHAR(255) NOT NULL");
        }
        sql.push_str("\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
        
        // Insert state data
        let limited_states: Vec<_> = if limit_per_table > 0 {
            data.states.values().take(limit_per_table).collect()
        } else {
            data.states.values().collect()
        };
        
        for state in limited_states {
            if minimal {
                sql.push_str(&format!(
                    "INSERT INTO `pcode` (`state_no`, `state`) VALUES ({}, '{}');\n",
                    state.state_no,
                    state.state.replace("'", "\\'")
                ));
            } else {
                sql.push_str(&format!(
                    "INSERT INTO `pcode` (`state_no`, `state`, `state_en`) VALUES ({}, '{}', '{}');\n",
                    state.state_no,
                    state.state.replace("'", "\\'"),
                    state.state_en.replace("'", "\\'")
                ));
            }
        }
        sql.push_str("\n");
        
        // Step 6-8: Create city-level tables pcode_{state_no}
        for state in data.states.values() {
            let table_name = format!("`pcode_{:02}`", state.state_no);
            sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
            sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
            sql.push_str("    `city_no` INT PRIMARY KEY,\n");
            sql.push_str("    `city` VARCHAR(255) NOT NULL");
            if !minimal {
                sql.push_str(",\n    `city_en` VARCHAR(255) NOT NULL");
            }
            sql.push_str("\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
            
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
                if minimal {
                    sql.push_str(&format!(
                        "INSERT INTO {} (`city_no`, `city`) VALUES ({}, '{}');\n",
                        table_name,
                        city.city_no,
                        city.city.replace("'", "\\'")
                    ));
                } else {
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
        
        // Step 12-14: Create district-level tables pcode_{state_no}{city_no}
        let mut created_district_tables = std::collections::HashSet::new();
        for ((state_no, city_no, _), _) in &data.districts {
            let table_name = format!("`pcode_{:02}{:03}`", state_no, city_no);
            if !created_district_tables.contains(&table_name) {
                sql.push_str(&format!("DROP TABLE IF EXISTS {};\n", table_name));
                sql.push_str(&format!("CREATE TABLE {} (\n", table_name));
                sql.push_str("    `district_no` INT PRIMARY KEY,\n");
                sql.push_str("    `district` VARCHAR(255) NOT NULL");
                if !minimal {
                    sql.push_str(",\n    `district_en` VARCHAR(255) NOT NULL");
                }
                sql.push_str("\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
                created_district_tables.insert(table_name.clone());
            }
        }
        
        // Insert district data
        for ((state_no, city_no, _district_no), district) in &data.districts {
            let table_name = format!("`pcode_{:02}{:03}`", state_no, city_no);
            if minimal {
                sql.push_str(&format!(
                    "INSERT INTO {} (`district_no`, `district`) VALUES ({}, '{}');\n",
                    table_name,
                    district.district_no,
                    district.district.replace("'", "\\'")
                ));
            } else {
                sql.push_str(&format!(
                    "INSERT INTO {} (`district_no`, `district`, `district_en`) VALUES ({}, '{}', '{}');\n",
                    table_name,
                    district.district_no,
                    district.district.replace("'", "\\'"),
                    district.district_en.replace("'", "\\'")
                ));
            }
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
                    sql.push_str("    `street` VARCHAR(255) NOT NULL");
                    if !minimal {
                        sql.push_str(",\n    `street_en` VARCHAR(255) NOT NULL");
                    }
                    sql.push_str(",\n    `postcode` VARCHAR(10) NOT NULL,\n");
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

                if minimal {
                    sql.push_str(&format!(
                        "INSERT INTO {} (`street_code`, `street`, `postcode`, `district_code`) VALUES ('{}', '{}', '{}', '{}');\n",
                        table_name,
                        street.street_code,
                        street.street.replace("'", "\\'"),
                        street.postcode,
                        street.district_code
                    ));
                } else {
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
                        sql.push_str("    `ground_main` VARCHAR(255)");
                        if !minimal {
                            sql.push_str(",\n    `district_order` VARCHAR(255)");
                        }
                        sql.push_str(",\n    `ground_sub` VARCHAR(255)");
                        if !minimal {
                            sql.push_str(",\n    `street_code_state_no` VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(`street_code`, 1, 2)) STORED");
                            sql.push_str(",\n    `street_code_city_no` VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(`street_code`, 3, 3)) STORED");
                            sql.push_str(",\n    `building_code_state_no` VARCHAR(2) GENERATED ALWAYS AS (SUBSTRING(`building_code`, 1, 2)) STORED");
                            sql.push_str(",\n    `building_code_city_no` VARCHAR(3) GENERATED ALWAYS AS (SUBSTRING(`building_code`, 3, 3)) STORED");
                        }
                        sql.push_str("\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n\n");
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
                        if minimal {
                            sql.push_str(&format!(
                                "INSERT INTO {} (`street_code`, `building_main`, `building_sub`, `building_code`, `building_name`, `mountain`, `ground_main`, `ground_sub`) VALUES ('{}', '{}', '{}', '{}', '{}', '{}', '{}', '{}');\n",
                                table_name,
                                building.street_code,
                                building.building_main.replace("'", "\\'"),
                                building.building_sub.replace("'", "\\'"),
                                building.building_code,
                                building.building_name.replace("'", "\\'"),
                                building.mountain,
                                building.ground_main.replace("'", "\\'"),
                                building.ground_sub.replace("'", "\\'")
                            ));
                        } else {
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
        }
        
        sql
    }
}

impl DatabaseExporter for MySQLExporter {
    async fn export(&self, data: &PostcodeData, output_path: &Path, minimal: bool) -> Result<()> {
        let sql = self.generate_sql(data, minimal);
        fs::write(output_path, sql).await
            .context("Failed to write MySQL dump")?;
        Ok(())
    }

    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize, minimal: bool) -> Result<()> {
        let sql = self.generate_sql_with_limit(data, limit_per_table, minimal);
        fs::write(output_path, sql).await
            .context("Failed to write MySQL dump")?;
        Ok(())
    }

    async fn export_streaming(&self, input_path: &Path, output_path: &Path, minimal: bool) -> Result<()> {
        let streaming_parser = StreamingParser::new(Some(1000), None);
        let output_file = Arc::new(Mutex::new(
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(output_path)
                .context("Failed to create output file")?
        ));

        // Write schema first
        {
            let mut file = output_file.lock().unwrap();
            use std::io::Write;
            writeln!(file, "-- MySQL dump for Korean postcode data (streaming)")?;
            writeln!(file, "SET NAMES utf8mb4;")?;
            writeln!(file, "SET CHARACTER SET utf8mb4;\n")?;
        }

        streaming_parser.parse_file_streamed(input_path, move |chunk| {
            let output_file = Arc::clone(&output_file);
            async move {
                let mut accumulated_data = PostcodeData::default();
                
                // Process this chunk and accumulate data
                for line in chunk {
                    // Merge states
                    for state in line.states {
                        accumulated_data.states.insert(state.state_no, state);
                    }
                    
                    if let Some(street) = line.street {
                        accumulated_data.streets.insert(street.street_code.clone(), street);
                    }
                    
                    if let Some(address) = line.address {
                        accumulated_data.addresses.insert(address.district_code.clone(), address);
                    }
                    
                    if let Some((key, building)) = line.building {
                        accumulated_data.buildings.entry(key).or_insert_with(Vec::new).push(building);
                    }
                }

                // Generate SQL for this chunk and append to file
                let exporter = MySQLExporter::new();
                let chunk_sql = exporter.generate_sql(&accumulated_data, minimal);
                
                {
                    let mut file = output_file.lock().unwrap();
                    use std::io::Write;
                    write!(file, "{}", chunk_sql)?;
                }
                
                Ok(())
            }
        }).await?;

        info!("Streaming MySQL export completed");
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
    async fn export(&self, data: &PostcodeData, output_path: &Path, minimal: bool) -> Result<()> {
        self.export_with_limit(data, output_path, 0, minimal).await
    }

    async fn export_with_limit(&self, data: &PostcodeData, output_path: &Path, limit_per_table: usize, minimal: bool) -> Result<()> {
        let pool = Self::create_connection_pool(output_path).await?;

        // Create main state table - pcode
        {
            let pool_clone = pool.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                let create_sql = if minimal {
                    "CREATE TABLE IF NOT EXISTS pcode (
                        state_no INTEGER PRIMARY KEY,
                        state TEXT NOT NULL
                    )"
                } else {
                    "CREATE TABLE IF NOT EXISTS pcode (
                        state_no INTEGER PRIMARY KEY,
                        state TEXT NOT NULL,
                        state_en TEXT NOT NULL
                    )"
                };
                conn.execute(create_sql, []).context("Failed to create pcode table")?;
                Ok(())
            }).await??;
        }

        // Insert state data
        {
            let pool_clone = pool.clone();
            let states = data.states.clone();
            let minimal_flag = minimal;
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;

                let limited_states: Vec<_> = if limit_per_table > 0 {
                    states.values().take(limit_per_table).collect()
                } else {
                    states.values().collect()
                };

                for state in limited_states {
                    if minimal_flag {
                        tx.execute(
                            "INSERT OR REPLACE INTO pcode (state_no, state) VALUES (?1, ?2)",
                            params![state.state_no, state.state],
                        ).context("Failed to insert state data")?;
                    } else {
                        tx.execute(
                            "INSERT OR REPLACE INTO pcode (state_no, state, state_en) VALUES (?1, ?2, ?3)",
                            params![state.state_no, state.state, state.state_en],
                        ).context("Failed to insert state data")?;
                    }
                }

                tx.commit().context("Failed to commit state data")?;
                Ok(())
            }).await??;
        }

        // Insert street data
        if !data.streets.is_empty() {
            let pool_clone = pool.clone();
            let streets = data.streets.clone();
            let minimal_flag = minimal;
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;

                for street in streets.values() {
                    if street.street_code.len() >= 5 {
                        let state_no = &street.street_code[0..2];
                        let city_no = &street.street_code[2..5];
                        let table_name = format!("pcode_{}{}S", state_no, city_no);

                        // Create table if it doesn't exist
                        let create_sql = if minimal_flag {
                            format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    street_code TEXT PRIMARY KEY,
                                    street TEXT NOT NULL,
                                    postcode TEXT NOT NULL,
                                    district_code TEXT NOT NULL
                                )", table_name
                            )
                        } else {
                            format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    street_code TEXT PRIMARY KEY,
                                    street TEXT NOT NULL,
                                    street_en TEXT NOT NULL,
                                    postcode TEXT NOT NULL,
                                    district_code TEXT NOT NULL
                                )", table_name
                            )
                        };
                        tx.execute(&create_sql, [])?;

                        if minimal_flag {
                            tx.execute(
                                &format!("INSERT OR REPLACE INTO {} (street_code, street, postcode, district_code) VALUES (?1, ?2, ?3, ?4)", table_name),
                                params![street.street_code, street.street, street.postcode, street.district_code],
                            )?;
                        } else {
                            tx.execute(
                                &format!("INSERT OR REPLACE INTO {} (street_code, street, street_en, postcode, district_code) VALUES (?1, ?2, ?3, ?4, ?5)", table_name),
                                params![street.street_code, street.street, street.street_en, street.postcode, street.district_code],
                            )?;
                        }
                    }
                }

                tx.commit().context("Failed to commit street data")?;
                Ok(())
            }).await??;
        }

        // Insert address data
        if !data.addresses.is_empty() {
            let pool_clone = pool.clone();
            let addresses = data.addresses.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;

                for address in addresses.values() {
                    if address.district_code.len() >= 5 {
                        let state_no = &address.district_code[0..2];
                        let city_no = &address.district_code[2..5];
                        let table_name = format!("pcode_{}{}A", state_no, city_no);

                        // Create table if it doesn't exist
                        tx.execute(
                            &format!(
                                "CREATE TABLE IF NOT EXISTS {} (
                                    district_code TEXT PRIMARY KEY,
                                    district_name TEXT NOT NULL,
                                    ri_name TEXT,
                                    admin_name TEXT
                                )", table_name
                            ),
                            [],
                        )?;

                        tx.execute(
                            &format!("INSERT OR REPLACE INTO {} (district_code, district_name, ri_name, admin_name) VALUES (?1, ?2, ?3, ?4)", table_name),
                            params![address.district_code, address.district_name, address.ri_name, address.admin_name],
                        )?;
                    }
                }

                tx.commit().context("Failed to commit address data")?;
                Ok(())
            }).await??;
        }

        // Insert building data
        if !data.buildings.is_empty() {
            let pool_clone = pool.clone();
            let buildings = data.buildings.clone();
            let minimal_flag = minimal;
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;
                let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;

                for (_key, building_list) in &buildings {
                    for building in building_list {
                        if building.building_code.len() >= 7 {
                            let state_no = &building.building_code[0..2];
                            let city_no = &building.building_code[2..5];
                            let district_no = &building.building_code[5..7];
                            let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);

                            // Create table if it doesn't exist
                            let create_sql = if minimal_flag {
                                // Minimal: exclude district_order
                                format!(
                                    "CREATE TABLE IF NOT EXISTS {} (
                                        building_code TEXT PRIMARY KEY,
                                        street_code TEXT,
                                        postcode TEXT,
                                        building_main TEXT,
                                        building_sub TEXT,
                                        building_name TEXT,
                                        mountain TEXT,
                                        ground_main TEXT,
                                        ground_sub TEXT
                                    )", table_name
                                )
                            } else {
                                // Full: include all fields
                                format!(
                                    "CREATE TABLE IF NOT EXISTS {} (
                                        building_code TEXT PRIMARY KEY,
                                        street_code TEXT,
                                        postcode TEXT,
                                        building_main TEXT,
                                        building_sub TEXT,
                                        building_name TEXT,
                                        mountain TEXT,
                                        ground_main TEXT,
                                        district_order TEXT,
                                        ground_sub TEXT
                                    )", table_name
                                )
                            };
                            tx.execute(&create_sql, [])?;

                            if minimal_flag {
                                tx.execute(
                                    &format!("INSERT OR REPLACE INTO {} (building_code, street_code, postcode, building_main, building_sub, building_name, mountain, ground_main, ground_sub) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", table_name),
                                    params![
                                        building.building_code,
                                        building.street_code,
                                        building.postcode,
                                        building.building_main,
                                        building.building_sub,
                                        building.building_name,
                                        building.mountain,
                                        building.ground_main,
                                        building.ground_sub
                                    ],
                                )?;
                            } else {
                                tx.execute(
                                    &format!("INSERT OR REPLACE INTO {} (building_code, street_code, postcode, building_main, building_sub, building_name, mountain, ground_main, district_order, ground_sub) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)", table_name),
                                    params![
                                        building.building_code,
                                        building.street_code,
                                        building.postcode,
                                        building.building_main,
                                        building.building_sub,
                                        building.building_name,
                                        building.mountain,
                                        building.ground_main,
                                        building.district_order,
                                        building.ground_sub
                                    ],
                                )?;
                            }
                        }
                    }
                }

                tx.commit().context("Failed to commit building data")?;
                Ok(())
            }).await??;
        }

        info!("SQLite database created");
        Ok(())
    }

    async fn export_streaming(&self, input_path: &Path, output_path: &Path, minimal: bool) -> Result<()> {
        let pool = Self::create_connection_pool(output_path).await?;
        let streaming_parser = StreamingParser::new(Some(1000), None);
        
        // Create all tables first
        {
            let pool_clone = pool.clone();
            let minimal_flag = minimal;
            tokio::task::spawn_blocking(move || -> Result<()> {
                let conn = pool_clone.get().context("Failed to get connection from pool")?;

                // Create main state table
                let create_sql = if minimal_flag {
                    "CREATE TABLE IF NOT EXISTS pcode (
                        state_no INTEGER PRIMARY KEY,
                        state TEXT NOT NULL
                    )"
                } else {
                    "CREATE TABLE IF NOT EXISTS pcode (
                        state_no INTEGER PRIMARY KEY,
                        state TEXT NOT NULL,
                        state_en TEXT NOT NULL
                    )"
                };
                conn.execute(create_sql, []).context("Failed to create pcode table")?;

                Ok(())
            }).await??;
        }

        // Use streaming parser to process chunks
        let pool_for_streaming = pool.clone();
        let minimal_flag = minimal;
        streaming_parser.parse_file_streamed(input_path, move |chunk| {
            let pool = pool_for_streaming.clone();
            let minimal_flag = minimal_flag;
            async move {
                tokio::task::spawn_blocking(move || -> Result<()> {
                    let conn = pool.get().context("Failed to get connection from pool")?;
                    let tx = conn.unchecked_transaction().context("Failed to begin transaction")?;

                    // Process chunk data
                    for line in chunk {
                        // Insert states
                        for state in line.states {
                            if minimal_flag {
                                tx.execute(
                                    "INSERT OR REPLACE INTO pcode (state_no, state) VALUES (?1, ?2)",
                                    params![state.state_no, state.state],
                                ).context("Failed to insert state data")?;
                            } else {
                                tx.execute(
                                    "INSERT OR REPLACE INTO pcode (state_no, state, state_en) VALUES (?1, ?2, ?3)",
                                    params![state.state_no, state.state, state.state_en],
                                ).context("Failed to insert state data")?;
                            }
                        }
                        
                        // Handle streets
                        if let Some(street) = line.street {
                            if street.street_code.len() >= 5 {
                                let state_no = &street.street_code[0..2];
                                let city_no = &street.street_code[2..5];
                                let table_name = format!("pcode_{}{}S", state_no, city_no);

                                // Create table if it doesn't exist
                                let create_sql = if minimal_flag {
                                    format!(
                                        "CREATE TABLE IF NOT EXISTS {} (
                                            street_code TEXT PRIMARY KEY,
                                            street TEXT NOT NULL,
                                            postcode TEXT NOT NULL,
                                            district_code TEXT NOT NULL
                                        )", table_name
                                    )
                                } else {
                                    format!(
                                        "CREATE TABLE IF NOT EXISTS {} (
                                            street_code TEXT PRIMARY KEY,
                                            street TEXT NOT NULL,
                                            street_en TEXT NOT NULL,
                                            postcode TEXT NOT NULL,
                                            district_code TEXT NOT NULL
                                        )", table_name
                                    )
                                };
                                tx.execute(&create_sql, []).ok(); // Ignore if table already exists

                                if minimal_flag {
                                    tx.execute(
                                        &format!("INSERT OR REPLACE INTO {} (street_code, street, postcode, district_code) VALUES (?1, ?2, ?3, ?4)", table_name),
                                        params![street.street_code, street.street, street.postcode, street.district_code],
                                    ).context("Failed to insert street data")?;
                                } else {
                                    tx.execute(
                                        &format!("INSERT OR REPLACE INTO {} (street_code, street, street_en, postcode, district_code) VALUES (?1, ?2, ?3, ?4, ?5)", table_name),
                                        params![street.street_code, street.street, street.street_en, street.postcode, street.district_code],
                                    ).context("Failed to insert street data")?;
                                }
                            }
                        }
                        
                        // Handle addresses
                        if let Some(address) = line.address {
                            if address.district_code.len() >= 5 {
                                let state_no = &address.district_code[0..2];
                                let city_no = &address.district_code[2..5];
                                let table_name = format!("pcode_{}{}A", state_no, city_no);
                                
                                // Create table if it doesn't exist
                                tx.execute(
                                    &format!(
                                        "CREATE TABLE IF NOT EXISTS {} (
                                            district_code TEXT PRIMARY KEY,
                                            district_name TEXT NOT NULL,
                                            ri_name TEXT,
                                            admin_name TEXT
                                        )", table_name
                                    ),
                                    [],
                                ).ok(); // Ignore if table already exists
                                
                                tx.execute(
                                    &format!("INSERT OR REPLACE INTO {} (district_code, district_name, ri_name, admin_name) VALUES (?1, ?2, ?3, ?4)", table_name),
                                    params![address.district_code, address.district_name, address.ri_name, address.admin_name],
                                ).context("Failed to insert address data")?;
                            }
                        }
                        
                        // Handle buildings
                        if let Some((_key, building)) = line.building {
                            if building.building_code.len() >= 7 {
                                let state_no = &building.building_code[0..2];
                                let city_no = &building.building_code[2..5];
                                let district_no = &building.building_code[5..7];
                                let table_name = format!("pcode_{}{}{}", state_no, city_no, district_no);

                                // Create table if it doesn't exist
                                let create_sql = if minimal_flag {
                                    format!(
                                        "CREATE TABLE IF NOT EXISTS {} (
                                            street_code TEXT PRIMARY KEY,
                                            building_main TEXT,
                                            building_sub TEXT,
                                            building_code TEXT,
                                            building_name TEXT,
                                            mountain TEXT,
                                            ground_main TEXT,
                                            ground_sub TEXT
                                        )", table_name
                                    )
                                } else {
                                    format!(
                                        "CREATE TABLE IF NOT EXISTS {} (
                                            street_code TEXT PRIMARY KEY,
                                            building_main TEXT,
                                            building_sub TEXT,
                                            building_code TEXT,
                                            building_name TEXT,
                                            mountain TEXT,
                                            ground_main TEXT,
                                            district_order TEXT,
                                            ground_sub TEXT
                                        )", table_name
                                    )
                                };
                                tx.execute(&create_sql, []).ok(); // Ignore if table already exists

                                if minimal_flag {
                                    tx.execute(
                                        &format!("INSERT OR REPLACE INTO {} (street_code, building_main, building_sub, building_code, building_name, mountain, ground_main, ground_sub) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)", table_name),
                                        params![
                                            building.street_code,
                                            building.building_main,
                                            building.building_sub,
                                            building.building_code,
                                            building.building_name,
                                            building.mountain,
                                            building.ground_main,
                                            building.ground_sub
                                        ],
                                    ).context("Failed to insert building data")?;
                                } else {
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
                            }
                        }
                    }
                    
                    tx.commit().context("Failed to commit chunk data")?;
                    Ok(())
                }).await?
            }
        }).await?;

        info!("Streaming SQLite export completed");
        Ok(())
    }
}
