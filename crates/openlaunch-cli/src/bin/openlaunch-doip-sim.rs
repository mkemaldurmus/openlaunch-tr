use openlaunch_core::brands::by_id;
use openlaunch_core::doip::serve_doip;
use std::io::Write;

pub const USAGE: &str = "usage: openlaunch-doip-sim [brand] [host:port]\n\
  defaults: renault 127.0.0.1:13400\n\
  serves the in-memory virtual ECUs over ISO 13400 DoIP/TCP\n\
  (try: openlaunch-cli read-vin renault 0 --doip 127.0.0.1:13400)";

fn main() {
    let mut args = std::env::args().skip(1);
    let brand_id = args.next().unwrap_or_else(|| "renault".to_string());
    if brand_id == "-h" || brand_id == "--help" || brand_id == "help" {
        println!("{USAGE}");
        return;
    }
    let brand = match by_id(&brand_id) {
        Some(b) => b,
        None => {
            eprintln!("openlaunch-doip-sim: unknown brand '{brand_id}' (try: openlaunch-cli brands)");
            std::process::exit(2);
        }
    };
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:13400".to_string());
    println!(
        "{{\"command\":\"serve\",\"protocol\":\"doip\",\"brand\":\"{}\",\"addr\":\"{}\"}}",
        brand.id, addr
    );
    let _ = std::io::stdout().flush();
    if let Err(e) = serve_doip(&addr, brand) {
        eprintln!("openlaunch-doip-sim: {e}");
        std::process::exit(1);
    }
}
