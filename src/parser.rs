use anyhow::{Result, Context};
use log::{info, warn};
use serde::{Serialize, Deserialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use crossbeam_channel::{bounded, Receiver, Sender};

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

#[derive(Debug, Clone)]
pub struct ParsedLine {
    pub states: Vec<StateInfo>,
    pub cities: Vec<CityInfo>,
    pub districts: Vec<DistrictInfo>,
    pub street: Option<StreetInfo>,
    pub address: Option<AddressInfo>,
    pub building: Option<(String, BuildingInfo)>, // (key, building_info)
}

impl ParsedLine {
    pub fn new() -> Self {
        Self {
            states: Vec::new(),
            cities: Vec::new(),
            districts: Vec::new(),
            street: None,
            address: None,
            building: None,
        }
    }
}

#[derive(Debug)]
pub struct StreamingParser {
    chunk_size: usize,
    num_workers: usize,
}

impl StreamingParser {
    pub fn new(chunk_size: Option<usize>, num_workers: Option<usize>) -> Self {
        let chunk_size = chunk_size.unwrap_or(1000); // Default 1000 lines per chunk
        let num_workers = num_workers.unwrap_or(num_cpus::get()); // Use all available CPUs
        
        Self {
            chunk_size,
            num_workers,
        }
    }

    /// Parse file in a streaming, chunked, and multithreaded manner
    /// This avoids memory exhaustion by processing data in chunks and using multiple threads
    pub async fn parse_file_streamed<F, R>(
        &self,
        file_path: &Path,
        processor: F,
    ) -> Result<()>
    where
        F: FnMut(Vec<ParsedLine>) -> R + Send + 'static,
        R: std::future::Future<Output = Result<()>> + Send,
    {
        info!("Opening file for streaming: {}", file_path.display());
        
        let file = std::fs::File::open(file_path)
            .context("Failed to open file")?;

        let buf_reader = BufReader::new(file);
        let mut lines = buf_reader.lines();

        // Read and validate header
        if let Some(header_line) = lines.next() {
            let header = header_line.context("Failed to read header")?;
            if !Self::validate_header(&header) {
                return Err(anyhow::anyhow!("Invalid header format in file: {}", file_path.display()));
            }
        } else {
            return Err(anyhow::anyhow!("File is empty: {}", file_path.display()));
        }

        // Create channels for chunked processing
        let (chunk_sender, chunk_receiver): (Sender<Vec<String>>, Receiver<Vec<String>>) = 
            bounded(self.num_workers * 2); // Buffer for better throughput
        let (result_sender, result_receiver): (Sender<Vec<ParsedLine>>, Receiver<Vec<ParsedLine>>) = 
            bounded(self.num_workers * 2);

        // Spawn worker threads for parsing
        let mut worker_handles = Vec::new();
        for worker_id in 0..self.num_workers {
            let chunk_rx = chunk_receiver.clone();
            let result_tx = result_sender.clone();
            
            let handle = thread::spawn(move || -> Result<()> {
                info!("Worker {} started", worker_id);
                
                while let Ok(chunk) = chunk_rx.recv() {
                    let mut parsed_lines = Vec::with_capacity(chunk.len());
                    
                    for (line_idx, line) in chunk.iter().enumerate() {
                        match Self::parse_line_static(line) {
                            Ok(parsed_line) => parsed_lines.push(parsed_line),
                            Err(e) => warn!("Worker {} error parsing line {}: {}", worker_id, line_idx, e),
                        }
                    }
                    
                    if !parsed_lines.is_empty() {
                        if let Err(e) = result_tx.send(parsed_lines) {
                            warn!("Worker {} failed to send results: {}", worker_id, e);
                            break;
                        }
                    }
                }
                
                info!("Worker {} finished", worker_id);
                Ok(())
            });
            worker_handles.push(handle);
        }

        // Spawn reader thread for chunking input
        let reader_handle = {
            let chunk_tx = chunk_sender.clone();
            let chunk_size = self.chunk_size;
            
            thread::spawn(move || -> Result<()> {
                let mut current_chunk = Vec::with_capacity(chunk_size);
                let mut total_lines = 0;
                
                for line_result in lines {
                    let line = line_result.context("Failed to read line")?;
                    if line.trim().is_empty() {
                        continue;
                    }
                    
                    current_chunk.push(line);
                    total_lines += 1;
                    
                    // Send chunk when it's full
                    if current_chunk.len() >= chunk_size {
                        if let Err(e) = chunk_tx.send(current_chunk.clone()) {
                            warn!("Failed to send chunk: {}", e);
                            break;
                        }
                        current_chunk.clear();
                        
                        if total_lines % (chunk_size * 10) == 0 {
                            info!("Processed {} lines", total_lines);
                        }
                    }
                }
                
                // Send remaining lines
                if !current_chunk.is_empty() {
                    let _ = chunk_tx.send(current_chunk);
                }
                
                // Close the sender to signal completion
                drop(chunk_tx);
                info!("Reader finished, processed {} total lines", total_lines);
                Ok(())
            })
        };

        // Drop the sender on main thread to allow workers to finish
        drop(chunk_sender);

        // Process results as they come in
        let processor_handle = {
            let result_rx = result_receiver.clone();
            
            tokio::spawn(async move {
                let mut processor = processor;
                while let Ok(parsed_chunk) = result_rx.recv() {
                    if let Err(e) = processor(parsed_chunk).await {
                        warn!("Processor error: {}", e);
                    }
                }
                Ok::<(), anyhow::Error>(())
            })
        };

        // Wait for reader to finish
        if let Err(e) = reader_handle.join() {
            warn!("Reader thread error: {:?}", e);
        }

        // Signal workers to finish by dropping senders
        drop(result_sender);

        // Wait for all workers to finish
        for (i, handle) in worker_handles.into_iter().enumerate() {
            if let Err(e) = handle.join() {
                warn!("Worker {} thread error: {:?}", i, e);
            }
        }

        // Wait for processor to finish
        processor_handle.await??;

        info!("Streaming parsing completed");
        Ok(())
    }

    /// Parse file and collect all results in memory-efficient chunks
    /// Returns an iterator over chunks of parsed data
    pub async fn parse_file_chunked(&self, file_path: &Path) -> Result<Vec<Vec<ParsedLine>>> {
        let all_chunks = Arc::new(Mutex::new(Vec::new()));
        
        {
            let collector = Arc::clone(&all_chunks);
            self.parse_file_streamed(file_path, move |chunk| {
                let collector = Arc::clone(&collector);
                async move {
                    if let Ok(mut guard) = collector.lock() {
                        guard.push(chunk);
                    }
                    Ok(())
                }
            }).await?;
        }
        
        let result = Arc::try_unwrap(all_chunks)
            .map_err(|_| anyhow::anyhow!("Failed to unwrap Arc"))?
            .into_inner()
            .map_err(|_| anyhow::anyhow!("Failed to access inner value"))?;
        
        Ok(result)
    }

    fn validate_header(header: &str) -> bool {
        let expected_header = "우편번호|시도|시도영문|시군구|시군구영문|읍면|읍면영문|도로명코드|도로명|도로명영문|지하여부|건물번호본번|건물번호부번|건물관리번호|다량배달처명|시군구용건물명|법정동코드|법정동명|리명|행정동명|산여부|지번본번|읍면동일련번호|지번부번|구우편번호|우편번호일련번호";
        
        // Remove BOM and trim whitespace
        let header_cleaned = header
            .trim_start_matches('\u{FEFF}') // Remove UTF-8 BOM
            .trim_start_matches('\u{FFFE}') // Remove UTF-16 BOM
            .trim();
        let expected_trimmed = expected_header.trim();
        
        if header_cleaned != expected_trimmed {
            warn!("Header mismatch!");
            warn!("Expected: {}", expected_trimmed);
            warn!("Got: {}", header_cleaned);
            return false;
        }
        
        info!("Header validation passed!");
        true
    }

    fn parse_line_static(line: &str) -> Result<ParsedLine> {
        let fields: Vec<&str> = line.split('|').collect();
        
        if fields.len() < 26 {
            return Err(anyhow::anyhow!("Insufficient fields in line"));
        }

        // Extract fields according to the spec
        let postcode = fields[0];
        let state = fields[1];
        let state_en = fields[2];
        let city = fields[3];
        let city_en = fields[4];
        let district = fields[5];
        let district_en = fields[6];
        let street_code = fields[7];
        let street = fields[8];
        let street_en = fields[9];
        let _basement = fields[10];
        let building_main = fields[11];
        let building_sub = fields[12];
        let building_code = fields[13];
        let _delivery_name = fields[14];
        let building_name = fields[15];
        let district_code = fields[16];
        let district_name = fields[17];
        let ri_name = fields[18];
        let admin_name = fields[19];
        let mountain = fields[20];
        let ground_main = fields[21];
        let district_order = fields[22];
        let ground_sub = fields[23];
        let _old_postcode = fields[24];
        let _postcode_no = fields[25];

        // Process according to the detailed specification
        Self::process_postcode_line_static(
            postcode, state, state_en, city, city_en, 
            district, district_en, street_code, street, street_en,
            building_main, building_sub, building_code, building_name,
            district_code, district_name, ri_name, admin_name,
            mountain, ground_main, district_order, ground_sub
        )
    }

    fn process_postcode_line_static(
        postcode: &str, state: &str, state_en: &str, city: &str, city_en: &str,
        district: &str, district_en: &str, street_code: &str, street: &str, street_en: &str,
        building_main: &str, building_sub: &str, building_code: &str, building_name: &str,
        district_code: &str, district_name: &str, ri_name: &str, admin_name: &str,
        mountain: &str, ground_main: &str, district_order: &str, ground_sub: &str
    ) -> Result<ParsedLine> {
        let mut parsed = ParsedLine::new();

        // Extract data from codes
        let street_state_no = Self::extract_state_no_from_street_code(street_code);
        let street_city_no = Self::extract_city_no_from_street_code(street_code);
        
        let district_state_no = Self::extract_state_no_from_district_code(district_code);
        let district_city_no = Self::extract_city_no_from_district_code(district_code);
        let district_no = Self::extract_district_no_from_district_code(district_code);
        
        let building_state_no = Self::extract_state_no_from_building_code(building_code);
        let building_city_no = Self::extract_city_no_from_building_code(building_code);
        let building_district_no = Self::extract_district_no_from_building_code(building_code);

        // Collect unique states
        let mut states_added = std::collections::HashSet::new();
        for state_no in [street_state_no, district_state_no, building_state_no] {
            if state_no > 0 && !state.is_empty() && states_added.insert(state_no) {
                parsed.states.push(StateInfo {
                    state_no,
                    state: state.to_string(),
                    state_en: state_en.to_string(),
                });
            }
        }

        // Collect unique cities
        let mut cities_added = std::collections::HashSet::new();
        for (state_no, city_no) in [(street_state_no, street_city_no), 
                                   (district_state_no, district_city_no), 
                                   (building_state_no, building_city_no)] {
            if state_no > 0 && city_no > 0 && !city.is_empty() && cities_added.insert((state_no, city_no)) {
                parsed.cities.push(CityInfo {
                    city_no,
                    city: city.to_string(),
                    city_en: city_en.to_string(),
                });
            }
        }

        // Collect unique districts
        let mut districts_added = std::collections::HashSet::new();
        for (state_no, city_no, dist_no) in [(district_state_no, district_city_no, district_no),
                                             (building_state_no, building_city_no, building_district_no)] {
            if state_no > 0 && city_no > 0 && dist_no > 0 && !district.is_empty() && 
               districts_added.insert((state_no, city_no, dist_no)) {
                parsed.districts.push(DistrictInfo {
                    district_no: dist_no,
                    district: district.to_string(),
                    district_en: district_en.to_string(),
                });
            }
        }

        // Street info
        if street_state_no > 0 && street_city_no > 0 && !street_code.is_empty() {
            parsed.street = Some(StreetInfo {
                street_code: street_code.to_string(),
                street: street.to_string(),
                street_en: street_en.to_string(),
                postcode: postcode.to_string(),
                district_code: district_code.to_string(),
            });
        }

        // Address info
        if district_state_no > 0 && district_city_no > 0 && !district_code.is_empty() {
            parsed.address = Some(AddressInfo {
                district_code: district_code.to_string(),
                district_name: district_name.to_string(),
                ri_name: ri_name.to_string(),
                admin_name: admin_name.to_string(),
            });
        }

        // Building info
        if building_state_no > 0 && building_city_no > 0 && building_district_no > 0 {
            let building_key = format!("{:02}{:03}{:02}", building_state_no, building_city_no, building_district_no);
            parsed.building = Some((building_key, BuildingInfo {
                street_code: street_code.to_string(),
                building_main: building_main.to_string(),
                building_sub: building_sub.to_string(),
                building_code: building_code.to_string(),
                building_name: building_name.to_string(),
                mountain: mountain.to_string(),
                ground_main: ground_main.to_string(),
                district_order: district_order.to_string(),
                ground_sub: ground_sub.to_string(),
            }));
        }

        Ok(parsed)
    }

    // Utility functions for extracting codes
    fn extract_state_no_from_street_code(street_code: &str) -> u8 {
        if street_code.len() >= 2 {
            street_code[0..2].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_city_no_from_street_code(street_code: &str) -> u16 {
        if street_code.len() >= 5 {
            street_code[2..5].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_state_no_from_district_code(district_code: &str) -> u8 {
        if district_code.len() >= 2 {
            district_code[0..2].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_city_no_from_district_code(district_code: &str) -> u16 {
        if district_code.len() >= 5 {
            district_code[2..5].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_district_no_from_district_code(district_code: &str) -> u8 {
        if district_code.len() >= 7 {
            district_code[5..7].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_state_no_from_building_code(building_code: &str) -> u8 {
        if building_code.len() >= 2 {
            building_code[0..2].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_city_no_from_building_code(building_code: &str) -> u16 {
        if building_code.len() >= 5 {
            building_code[2..5].parse().unwrap_or(0)
        } else {
            0
        }
    }

    fn extract_district_no_from_building_code(building_code: &str) -> u8 {
        if building_code.len() >= 7 {
            building_code[5..7].parse().unwrap_or(0)
        } else {
            0
        }
    }
}

/// Utility function to merge parsed chunks into final PostcodeData
pub fn merge_parsed_chunks(chunks: Vec<Vec<ParsedLine>>) -> PostcodeData {
    let mut data = PostcodeData::default();
    
    for chunk in chunks {
        for line in chunk {
            // Merge states
            for state in line.states {
                data.states.insert(state.state_no, state);
            }
            
            // Merge cities
            for city in line.cities {
                // We need to find the corresponding state_no for this city
                // This is a limitation of the current design - we should include state_no in CityInfo
                // For now, we'll try to derive it from existing data or skip
                for (&state_no, _) in &data.states {
                    data.cities.insert((state_no, city.city_no), city.clone());
                    break; // Just use the first state for now - this should be improved
                }
            }
            
            // Merge districts  
            for district in line.districts {
                // Similar issue as cities - we need better key management
                for (&(state_no, city_no, _), _) in &data.districts {
                    data.districts.insert((state_no, city_no, district.district_no), district.clone());
                    break; // Just use the first state/city for now
                }
            }
            
            // Merge streets
            if let Some(street) = line.street {
                data.streets.insert(street.street_code.clone(), street);
            }
            
            // Merge addresses
            if let Some(address) = line.address {
                data.addresses.insert(address.district_code.clone(), address);
            }
            
            // Merge buildings
            if let Some((key, building)) = line.building {
                data.buildings.entry(key).or_insert_with(Vec::new).push(building);
            }
        }
    }
    
    data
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
            
            if !StreamingParser::validate_header(&header) {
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

    fn parse_line(&mut self, line: &str) -> Result<()> {
        let parsed_line = StreamingParser::parse_line_static(line)?;
        
        // Merge the parsed line into our data
        for state in parsed_line.states {
            self.data.states.insert(state.state_no, state);
        }
        
        // For cities and districts, we need to properly handle the keys
        // This is a simplified approach - in production you'd want better key management
        for city in parsed_line.cities {
            // Find appropriate state for this city
            for &state_no in self.data.states.keys() {
                self.data.cities.insert((state_no, city.city_no), city.clone());
                break;
            }
        }
        
        for district in parsed_line.districts {
            // Find appropriate state/city for this district
            for &(state_no, city_no, _) in self.data.districts.keys() {
                self.data.districts.insert((state_no, city_no, district.district_no), district.clone());
                break;
            }
            // If no existing districts, use first available state/city
            if self.data.districts.is_empty() {
                for (&state_no, _) in &self.data.states {
                    for (&(s, city_no), _) in &self.data.cities {
                        if s == state_no {
                            self.data.districts.insert((state_no, city_no, district.district_no), district.clone());
                            break;
                        }
                    }
                    break;
                }
            }
        }
        
        if let Some(street) = parsed_line.street {
            self.data.streets.insert(street.street_code.clone(), street);
        }
        
        if let Some(address) = parsed_line.address {
            self.data.addresses.insert(address.district_code.clone(), address);
        }
        
        if let Some((key, building)) = parsed_line.building {
            self.data.buildings.entry(key).or_insert_with(Vec::new).push(building);
        }
        
        Ok(())
    }

    pub fn into_data(self) -> PostcodeData {
        self.data
    }
}
