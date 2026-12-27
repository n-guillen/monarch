use std::str::FromStr;

use crate::memory::value::read::{collect_regions, pid_to_handle};
use thiserror::Error;
use regex::Regex;
use strum_macros::EnumString;

#[cfg_attr(windows, path = "read/windows.rs")]
pub mod read;

#[allow(non_camel_case_types)]
#[derive(Clone, Copy, EnumString, Debug)]
pub enum ValueType {
    u8([u8; 1]),
    u16([u8; 2]),
    u32([u8; 4]),
    u64([u8; 8]),
}

#[derive(Error, Debug)]
pub enum ValueTypeParseError {
    #[error("The Regex matching failed.")]
    RegexMatch,
    #[error("Unable to determine value type.")]
    UnknownType,
    #[error("Unable to parse value.")]
    ParseInt(#[from] std::num::ParseIntError),
}

impl ValueType{
    pub fn size(&self) -> usize {
        match self {
            ValueType::u8(_) => size_of::<u8>(),
            ValueType::u16(_) => size_of::<u16>(),
            ValueType::u32(_) => size_of::<u32>(),
            ValueType::u64(_) => size_of::<u64>(),
        }
    }
    
    pub fn try_parse_value_type(input: String) -> Result<ValueType, ValueTypeParseError> {
        let re = Regex::new("[A-Za-z]").unwrap();
        let Some(matched) = re.find(&input) else { return Err(ValueTypeParseError::RegexMatch) };
        let (raw_value, raw_type) = input.split_at(matched.start());

        let value_type = match raw_type {
            "u8"  => ValueType::u8(raw_value.parse::<u8>()?.to_le_bytes()),
            "u16" => ValueType::u16(raw_value.parse::<u16>()?.to_le_bytes()),
            "u32" => ValueType::u32(raw_value.parse::<u32>()?.to_le_bytes()),
            "u64" => ValueType::u64(raw_value.parse::<u64>()?.to_le_bytes()),
            _ => return Err(ValueTypeParseError::UnknownType),
        };

        Ok(value_type)
    }
    
    pub fn bytes_to_same(&self, bytes: &[u8]) -> Self  {
        match self {
            ValueType::u8(_) => {
                let mut value = [0u8; 1];
                value.clone_from_slice(bytes);

                ValueType::u8(value)
            },
            ValueType::u16(_) => {
                let mut value = [0u8; 2];
                value.clone_from_slice(bytes);

                ValueType::u16(value)
            },
            ValueType::u32(_) => {
                let mut value = [0u8; 4];
                value.clone_from_slice(bytes);

                ValueType::u32(value)
            },
            ValueType::u64(_) => {
                let mut value = [0u8; 8];
                value.clone_from_slice(bytes);

                ValueType::u64(value)
            },
        }
    }
}

#[derive(Debug)]
pub struct Address {
    base_address: usize,
    data: ValueType,
}

pub enum ScanMode {
    Initial(ValueType, InitialScanType),
    Continuous(ValueType, ContinuousScanType, Vec<Address>),
}

pub enum InitialScanType {
    Unknown,
    Current(CurrentScan),
}

pub enum ContinuousScanType {
    Current(CurrentScan),
    Last(LastScan),
}

pub enum CurrentScan {
    Exact(ValueType),
    BiggerThan(ValueType),
    SmallerThan(ValueType),
}

pub enum LastScan {
    Increased,
    Decreased,
    Changed,
    Unchanged,
}

impl InitialScanType {
    fn evaluate(&self, value_type: &ValueType, address_data: Vec<u8>) -> bool {
        match self {
            InitialScanType::Unknown => true,
            InitialScanType::Current(scan) => scan.evaluate(value_type, address_data),
        }
    }
}

impl ContinuousScanType {
    fn evaluate(&self, value_type: &ValueType, address_data: Vec<u8>, last_data: Vec<u8>) -> bool {
        match self {
            ContinuousScanType::Current(scan) => scan.evaluate(value_type, address_data),
            ContinuousScanType::Last(scan) => scan.evaluate(value_type, address_data, last_data),
        }
    }
}

impl CurrentScan {
    fn evaluate(&self, value_type: &ValueType, address_data: Vec<u8>) -> bool {
        match self {
            CurrentScan::Exact(value) => *value == address_data,
            CurrentScan::BiggerThan(value_data) => {
                match value_type {
                    ValueType::u32 => u32::from_le_bytes(address_data.try_into().unwrap()) > u32::from_le_bytes(value_data.clone().try_into().unwrap()),
                    ValueType::i32 => i32::from_le_bytes(address_data.try_into().unwrap()) > i32::from_le_bytes(value_data.clone().try_into().unwrap()),
                }
            },
            CurrentScan::SmallerThan(value_data) => {
                match value_type {
                    ValueType::u32 => u32::from_le_bytes(address_data.try_into().unwrap()) < u32::from_le_bytes(value_data.clone().try_into().unwrap()),
                    ValueType::i32 => i32::from_le_bytes(address_data.try_into().unwrap()) < i32::from_le_bytes(value_data.clone().try_into().unwrap()),
                }
            },
        }
    }
}

impl LastScan {
    fn evaluate(&self, value_type: &ValueType, address_data: Vec<u8>, last_data: Vec<u8>) -> bool {
        match self {
            LastScan::Increased => {
                match value_type {
                    ValueType::u32 => u32::from_le_bytes(address_data.try_into().unwrap()) > u32::from_le_bytes(last_data.try_into().unwrap()),
                    ValueType::i32 => i32::from_le_bytes(address_data.try_into().unwrap()) > i32::from_le_bytes(last_data.try_into().unwrap()),
                }
            },
            LastScan::Decreased => {
                match value_type {
                    ValueType::u32 => u32::from_le_bytes(address_data.try_into().unwrap()) < u32::from_le_bytes(last_data.try_into().unwrap()),
                    ValueType::i32 => i32::from_le_bytes(address_data.try_into().unwrap()) < i32::from_le_bytes(last_data.try_into().unwrap()),
                }
            },
            LastScan::Changed => address_data != last_data,
            LastScan::Unchanged => address_data == last_data,
        }
    }
}

// TO-DO: Consider memchr crate's memmem?
// https://varik.dev/blog/cheat-engine-rs
pub fn scan(pid: u32, mode: ScanMode) -> Option<Vec<Address>> {
    let handle  = pid_to_handle(pid).ok()?;
    let mut scanned_memory: Vec<Address> = vec![];
    
    match mode {
        ScanMode::Initial(value_type, initial_scan) => {
            for region in collect_regions(&handle).iter() {
                let buffer = region.to_bytes(&handle);
                let size = value_type.size();
                
                for (i, data) in buffer.chunks(size).enumerate() {
                    if initial_scan.evaluate(&value_type, data.to_vec()) {
                        let base_address = region.base_address.wrapping_add(i * size) as usize;
                        scanned_memory.push(Address { base_address, data: value_type.bytes_to_same(data)});
                    }
                }
            }
        },

        ScanMode::Continuous(value_type, continuous_scan, scanned_addresses) => {

            for address in scanned_addresses {
                let Some(address_data) = address.to_value_type(&value_type, &handle) else {continue};
                let original_data = address_data.clone();
                
                let valid = continuous_scan.evaluate(&value_type, address_data, address.data);

                if valid { scanned_memory.push(Address { base_address: address.base_address, data: original_data }); }
            }
            
        },
    }
    

    if scanned_memory.is_empty() {
        None
    } else {
        Some(scanned_memory)
    }
}