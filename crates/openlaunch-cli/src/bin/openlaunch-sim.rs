use openlaunch_core::brands::by_id;
use openlaunch_core::elm327::serve_elm327;
use openlaunch_core::sim::MockTransport;
use std::net::TcpListener;

const USAGE: &str = "usage: openlaunch-sim [brand] [addr]\n\
  defaults: renault 127.0.0.1:35000\n\
  serves ELM327 ASCII over TCP backed by the in-memory simulator";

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
            eprintln!("openlaunch-sim: unknown brand '{brand_id}' (try: openlaunch-cli brands)");
            std::process::exit(2);
        }
    };
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:35000".to_string());
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("openlaunch-sim: bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    let local = listener
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| addr.clone());
    println!(
        "{{\"command\":\"serve\",\"protocol\":\"elm327-tcp\",\"brand\":\"{}\",\"addr\":\"{}\"}}",
        brand.id, local
    );
    if let Err(e) = serve_elm327(listener, move || MockTransport::new(brand)) {
        eprintln!("openlaunch-sim: server error: {e}");
        std::process::exit(1);
    }
}
