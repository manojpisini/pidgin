use std::path::PathBuf;

use pidgin_protocol::parser::parse_packet;

pub fn run(file: PathBuf, json: bool) {
    let content = match super::read_packet_input(&file) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error reading file: {}", e);
            std::process::exit(1);
        }
    };
    match parse_packet(&content) {
        Ok(packet) if json => {
            let output = serde_json::json!({ "packet": packet });
            println!("{}", serde_json::to_string_pretty(&output).unwrap());
        }
        Ok(packet) => println!("{:#?}", packet),
        Err(e) => {
            eprintln!("Parse error: {}", e);
            std::process::exit(1);
        }
    }
}
