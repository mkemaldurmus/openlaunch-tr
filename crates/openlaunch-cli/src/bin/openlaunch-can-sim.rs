#[cfg(target_os = "linux")]
mod imp {
    use openlaunch_core::brands::by_id;
    use openlaunch_core::sim::MockTransport;
    use openlaunch_core::socketcan::serve_socketcan_ecu_with_ready;

    pub const USAGE: &str = "usage: openlaunch-can-sim [brand] [iface]\n\
  defaults: renault vcan0\n\
  serves the in-memory virtual ECUs as raw CAN frames on a Linux SocketCAN interface\n\
  (create a virtual bus first: sudo modprobe vcan; sudo ip link add dev vcan0 type vcan; sudo ip link set up vcan0)";

    pub fn run() {
        let mut args = std::env::args().skip(1);
        let brand_id = args.next().unwrap_or_else(|| "renault".to_string());
        if brand_id == "-h" || brand_id == "--help" || brand_id == "help" {
            println!("{USAGE}");
            return;
        }
        let brand = match by_id(&brand_id) {
            Some(b) => b,
            None => {
                eprintln!("openlaunch-can-sim: unknown brand '{brand_id}' (try: openlaunch-cli brands)");
                std::process::exit(2);
            }
        };
        let iface = args.next().unwrap_or_else(|| "vcan0".to_string());
        let brand_id = brand.id.to_string();
        let iface_log = iface.clone();
        if let Err(e) = serve_socketcan_ecu_with_ready(&iface, MockTransport::new(brand), || {
            println!(
                "{{\"command\":\"serve\",\"protocol\":\"socketcan\",\"brand\":\"{brand_id}\",\"iface\":\"{iface_log}\"}}"
            );
        }) {
            eprintln!("openlaunch-can-sim: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(target_os = "linux")]
fn main() {
    imp::run();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("openlaunch-can-sim: SocketCAN is only available on Linux");
    std::process::exit(2);
}
