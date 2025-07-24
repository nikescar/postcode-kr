use anyhow::{Result, Context};
use log::{info, warn};
use serde::{Serialize, Deserialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateInfo {
    pub state_no: u8,
    pub state: String,
    pub state_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CityInfo {
    pub city_no: u16,
    pub city: String,
    pub city_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistrictInfo {
    pub district_no: u8,
    pub district: String,
    pub district_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreetInfo {
    pub street_code: String,
    pub street: String,
    pub street_en: String,
    pub postcode: String,
    pub district_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddressInfo {
    pub district_code: String,
    pub district_name: String,
    pub ri_name: String,
    pub admin_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingInfo {
    pub street_code: String,
    pub building_main: String,
    pub building_sub: String,
    pub building_code: String,
    pub building_name: String,
    pub mountain: String,
    pub ground_main: String,
    pub district_order: String,
    pub ground_sub: String,
}

#[derive(Debug, Default)]
pub struct PostcodeData {
    pub states: HashMap<u8, StateInfo>,
    pub cities: HashMap<(u8, u16), CityInfo>,
    pub districts: HashMap<(u8, u16, u8), DistrictInfo>,
    pub streets: HashMap<String, StreetInfo>,
    pub addresses: HashMap<String, AddressInfo>,
    pub buildings: HashMap<String, Vec<BuildingInfo>>,
}

pub struct PostcodeParser {
    data: PostcodeData,
}

impl PostcodeParser {
    pub fn new() -> Self {
        Self {
            data: PostcodeData::default(),
        }
    }

    pub async fn parse_file(&mut self, file_path: &Path) -> Result<()> {
        info!("Opening file: {}", file_path.display());
        
        let file = std::fs::File::open(file_path)
            .context("Failed to open file")?;

        let buf_reader = BufReader::new(file);
        let mut lines = buf_reader.lines();

        // Read and validate header
        if let Some(header_line) = lines.next() {
            let header = header_line.context("Failed to read header")?;
            
            // Debug: show raw bytes of the header
            info!("Header length: {} characters", header.chars().count());
            info!("Header bytes length: {} bytes", header.len());
            
            // Show first 50 characters safely
            let header_preview: String = header.chars().take(50).collect();
            info!("Header preview (first 50 chars): {}", header_preview);
            
            if !self.validate_header(&header) {
                return Err(anyhow::anyhow!("Invalid header format in file: {}", file_path.display()));
            }
        } else {
            return Err(anyhow::anyhow!("File is empty: {}", file_path.display()));
        }

        // Process data lines
        for (line_num, line) in lines.enumerate() {
            let line = line.context("Failed to read line")?;
            if line.trim().is_empty() {
                continue;
            }

            if let Err(e) = self.parse_line(&line) {
                warn!("Error parsing line {}: {}", line_num + 2, e);
            }
        }

        info!("Parsed {} lines from {}", 
              self.data.states.len() + 
              self.data.cities.len() + 
              self.data.districts.len(), 
              file_path.display());

        Ok(())
    }

    fn validate_header(&self, header: &str) -> bool {
        let expected_header = "우편번호|시도|시도영문|시군구|시군구영문|읍면|읍면영문|도로명코드|도로명|도로명영문|지하여부|건물번호본번|건물번호부번|건물관리번호|다량배달처명|시군구용건물명|법정동코드|법정동명|리명|행정동명|산여부|지번본번|읍면동일련번호|지번부번|구우편번호|우편번호일련번호";
        
        // Remove BOM and trim whitespace
        let header_cleaned = header
            .trim_start_matches('\u{FEFF}') // Remove UTF-8 BOM
            .trim_start_matches('\u{FFFE}') // Remove UTF-16 BOM
            .trim();
        let expected_trimmed = expected_header.trim();
        
        info!("Validating header...");
        info!("Expected header length: {}", expected_trimmed.len());
        info!("Actual header length: {}", header_cleaned.len());
        info!("Raw header bytes: {:?}", header.as_bytes().iter().take(20).collect::<Vec<_>>());
        info!("Expected header: {}", expected_trimmed);
        info!("Actual header (cleaned): {}", header_cleaned);
        
        if header_cleaned != expected_trimmed {
            warn!("Header mismatch!");
            
            // Split by pipe and compare field by field
            let expected_fields: Vec<&str> = expected_trimmed.split('|').collect();
            let actual_fields: Vec<&str> = header_cleaned.split('|').collect();
            
            info!("Expected fields count: {}", expected_fields.len());
            info!("Actual fields count: {}", actual_fields.len());
            
            for (i, (expected, actual)) in expected_fields.iter().zip(actual_fields.iter()).enumerate() {
                if expected != actual {
                    warn!("Field {} mismatch: expected '{}', got '{}'", i, expected, actual);
                }
            }
            
            if expected_fields.len() != actual_fields.len() {
                warn!("Field count mismatch! Expected {}, got {}", expected_fields.len(), actual_fields.len());
                if actual_fields.len() > expected_fields.len() {
                    for (i, extra_field) in actual_fields[expected_fields.len()..].iter().enumerate() {
                        warn!("Extra field {}: '{}'", expected_fields.len() + i, extra_field);
                    }
                }
            }
            
            return false;
        }
        
        info!("Header validation passed!");
        true
    }

    fn parse_line(&mut self, line: &str) -> Result<()> {
        let fields: Vec<&str> = line.split('|').collect();
        
        if fields.len() < 26 {
            return Err(anyhow::anyhow!("Insufficient fields in line"));
        }

        // Extract fields according to the spec
        let postcode = fields[0].to_string();
        let state = fields[1].to_string();
        let state_en = fields[2].to_string();
        let city = fields[3].to_string();
        let city_en = fields[4].to_string();
        let district = fields[5].to_string();
        let district_en = fields[6].to_string();
        let street_code = fields[7].to_string();
        let street = fields[8].to_string();
        let street_en = fields[9].to_string();
        let _basement = fields[10].to_string();
        let building_main = fields[11].to_string();
        let building_sub = fields[12].to_string();
        let building_code = fields[13].to_string();
        let _delivery_name = fields[14].to_string();
        let building_name = fields[15].to_string();
        let district_code = fields[16].to_string();
        let district_name = fields[17].to_string();
        let ri_name = fields[18].to_string();
        let admin_name = fields[19].to_string();
        let mountain = fields[20].to_string();
        let ground_main = fields[21].to_string();
        let district_order = fields[22].to_string();
        let ground_sub = fields[23].to_string();
        let _old_postcode = fields[24].to_string();
        let _postcode_no = fields[25].to_string();

        // Parse codes according to specification
        self.parse_codes(&street_code, &district_code, &building_code, 
                        &state, &state_en, &city, &city_en, 
                        &district, &district_en)?;

        // Store street info
        self.data.streets.insert(street_code.clone(), StreetInfo {
            street_code: street_code.clone(),
            street,
            street_en,
            postcode: postcode.clone(),
            district_code: district_code.clone(),
        });

        // Store address info
        self.data.addresses.insert(district_code.clone(), AddressInfo {
            district_code: district_code.clone(),
            district_name,
            ri_name,
            admin_name,
        });

        // Store building info
        let building_key = format!("{}{}", building_code, street_code);
        self.data.buildings.entry(building_key).or_insert_with(Vec::new).push(BuildingInfo {
            street_code,
            building_main,
            building_sub,
            building_code,
            building_name,
            mountain,
            ground_main,
            district_order,
            ground_sub,
        });

        Ok(())
    }

    fn parse_codes(&mut self, street_code: &str, district_code: &str, building_code: &str,
                   state: &str, state_en: &str, city: &str, city_en: &str,
                   district: &str, district_en: &str) -> Result<()> {
        
        // Parse street code (도로명코드)
        if street_code.len() >= 5 {
            let state_no = street_code[0..2].parse::<u8>().unwrap_or(0);
            let city_no = street_code[2..5].parse::<u16>().unwrap_or(0);
            
            self.insert_state(state_no, state, state_en);
            self.insert_city(state_no, city_no, city, city_en);
        }

        // Parse district code (법정동코드)
        if district_code.len() >= 7 {
            let state_no = district_code[0..2].parse::<u8>().unwrap_or(0);
            let city_no = district_code[2..5].parse::<u16>().unwrap_or(0);
            let district_no = district_code[5..7].parse::<u8>().unwrap_or(0);
            
            self.insert_state(state_no, state, state_en);
            self.insert_city(state_no, city_no, city, city_en);
            self.insert_district(state_no, city_no, district_no, district, district_en);
        }

        // Parse building code (건물관리번호)
        if building_code.len() >= 7 {
            let state_no = building_code[0..2].parse::<u8>().unwrap_or(0);
            let city_no = building_code[2..5].parse::<u16>().unwrap_or(0);
            let district_no = building_code[5..7].parse::<u8>().unwrap_or(0);
            
            self.insert_state(state_no, state, state_en);
            self.insert_city(state_no, city_no, city, city_en);
            self.insert_district(state_no, city_no, district_no, district, district_en);
        }

        Ok(())
    }

    fn insert_state(&mut self, state_no: u8, state: &str, state_en: &str) {
        if !state.is_empty() {
            self.data.states.insert(state_no, StateInfo {
                state_no,
                state: state.to_string(),
                state_en: state_en.to_string(),
            });
        }
    }

    fn insert_city(&mut self, state_no: u8, city_no: u16, city: &str, city_en: &str) {
        if !city.is_empty() {
            self.data.cities.insert((state_no, city_no), CityInfo {
                city_no,
                city: city.to_string(),
                city_en: city_en.to_string(),
            });
        }
    }

    fn insert_district(&mut self, state_no: u8, city_no: u16, district_no: u8, 
                      district: &str, district_en: &str) {
        if !district.is_empty() {
            self.data.districts.insert((state_no, city_no, district_no), DistrictInfo {
                district_no,
                district: district.to_string(),
                district_en: district_en.to_string(),
            });
        }
    }

    pub fn into_data(self) -> PostcodeData {
        self.data
    }
}
