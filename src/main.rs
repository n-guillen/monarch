use std::time::Instant;
pub mod memory;
use text_io::read;

use crate::memory::process::*;
use crate::memory::value::*;

fn main() {
    // Loop until the user selects a process (by id)
    let pid = loop {
        match select_process() {
            Ok(n) => break n,
            Err(_) => clearscreen::clear().unwrap(),
        }
    };
    
    // Loop until the user provides parsable input.
    let value_type = loop {
        match ValueType::try_parse_value_type(read!()) {
            Ok(o) => break o,
            Err(e) => println!("{:?}", e),
        }
    };
    
    let mut mode = ScanMode::Initial(value_type, InitialScanType::Current(CurrentScan::Exact));
    // let mut mode = ScanMode::Initial(value_type, InitialScanType::Unknown);

    let mut now = Instant::now(); // Benchmarking scanned time.
    let mut scanned = scan(pid, mode);

    let _ = loop {
        let elapsed = now.elapsed(); 
        println!("{:?}\nElapsed: {:.2?}", &scanned, elapsed);
        
        match scanned {
            Some(addresses) => {
                println!("{:?} addresses found.", &addresses.len());
                if addresses.len() <= 1 { break addresses; }

                // Loop until the user provides parsable input (matching the initial value_type).
                let value_type = loop {
                    match ValueType::try_parse_value_type(read!()) {
                        Ok(o) => if std::mem::discriminant(&value_type) == std::mem::discriminant(&o) {break o},
                        Err(e) => println!("{:?}", e),
                    }
                };
                mode = ScanMode::Continuous(value_type, ContinuousScanType::Current(CurrentScan::Exact), addresses);
                // mode = ScanMode::Continuous(value_type, ContinuousScanType::Last(LastScan::Decreased), addresses);
            },
            None => {
                // Loop until the user provides parsable input (matching the initial value_type).
                let value_type = loop {
                    match ValueType::try_parse_value_type(read!()) {
                        Ok(o) => if std::mem::discriminant(&value_type) == std::mem::discriminant(&o) {break o},
                        Err(e) => println!("{:?}", e),
                    }
                };
                mode = ScanMode::Initial(value_type, InitialScanType::Current(CurrentScan::Exact));
            },
        };

        now = Instant::now();
        scanned = scan(pid, mode);
    };
}