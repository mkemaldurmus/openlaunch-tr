//! ELM327/STN-style ASCII transport over a byte stream (TCP, later serial)
//! and a matching in-process ELM327 server backed by any raw-frame Transport.
//! Std-only: no external crates.
//!
//! Wire format used (raw CAN mode):
//! - Client sends `ATZ`, `ATE0`, `ATL0`, `ATS1`, `ATH1`, `ATCAF0`, `ATSP6`,
//!   then `ATSH<3-hex-id>` to set the request header.
//! - Data requests are hex bytes (framed ISO-TP payload, PCI byte included).
//! - Each response frame line is `<3-hex-id> <byte> <byte> ...` with `ATH1`;
//!   `NO DATA` means no ECU answered. Every response ends with the `>` prompt.

use crate::transport::{Error, Frame, Result, Transport};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

fn io_err(e: std::io::Error) -> Error {
    Error::Io(e.to_string())
}

/// Raw-frame Transport that speaks ELM327 ASCII over any Read+Write stream.
pub struct Elm327Transport<S: Read + Write> {
    stream: S,
    current_header: Option<u32>,
    pending: VecDeque<Frame>,
}

impl<S: Read + Write> Elm327Transport<S> {
    pub fn new(stream: S) -> Result<Self> {
        let mut transport = Elm327Transport {
            stream,
            current_header: None,
            pending: VecDeque::new(),
        };
        transport.command("ATZ")?;
        for cmd in ["ATE0", "ATL0", "ATS1", "ATH1", "ATCAF0", "ATSP6"] {
            let resp = transport.command(cmd)?;
            if resp.trim() == "?" {
                return Err(Error::Protocol(format!("ELM327 does not support {cmd}")));
            }
        }
        Ok(transport)
    }

    fn command(&mut self, cmd: &str) -> Result<String> {
        self.stream.write_all(cmd.as_bytes()).map_err(io_err)?;
        self.stream.write_all(b"\r").map_err(io_err)?;
        self.stream.flush().map_err(io_err)?;
        self.read_until_prompt()
    }

    fn read_until_prompt(&mut self) -> Result<String> {
        let mut out = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            let n = self.stream.read(&mut byte).map_err(io_err)?;
            if n == 0 {
                return Err(Error::Io("ELM327 connection closed".into()));
            }
            if byte[0] == b'>' {
                break;
            }
            out.push(byte[0]);
        }
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn set_header(&mut self, id: u32) -> Result<()> {
        if self.current_header == Some(id) {
            return Ok(());
        }
        let resp = self.command(&format!("ATSH{id:03X}"))?;
        if !resp.contains("OK") {
            return Err(Error::Protocol(format!(
                "ELM327 rejected header 0x{id:03X}: {}",
                resp.trim()
            )));
        }
        self.current_header = Some(id);
        Ok(())
    }
}

impl Elm327Transport<TcpStream> {
    pub fn connect_tcp(addr: &str) -> Result<Self> {
        let stream = TcpStream::connect(addr)
            .map_err(|e| Error::Io(format!("tcp connect {addr}: {e}")))?;
        let _ = stream.set_nodelay(true);
        Self::new(stream)
    }
}

fn parse_response_frames(resp: &str) -> Vec<Frame> {
    let mut frames = Vec::new();
    for raw_line in resp.split(['\r', '\n']) {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }
        let Ok(id) = u32::from_str_radix(tokens[0], 16) else {
            continue;
        };
        let mut data = Vec::new();
        let mut valid = true;
        for tok in &tokens[1..] {
            if tok.len() % 2 != 0 || !tok.chars().all(|c| c.is_ascii_hexdigit()) {
                valid = false;
                break;
            }
            for i in (0..tok.len()).step_by(2) {
                match u8::from_str_radix(&tok[i..i + 2], 16) {
                    Ok(b) => data.push(b),
                    Err(_) => {
                        valid = false;
                        break;
                    }
                }
            }
            if !valid {
                break;
            }
        }
        if valid && !data.is_empty() {
            frames.push(Frame::standard(id, data));
        }
    }
    frames
}

impl<S: Read + Write> Transport for Elm327Transport<S> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        if frame.extended {
            return Err(Error::Protocol(
                "ELM327 transport: 29-bit frames not supported yet".into(),
            ));
        }
        self.set_header(frame.id)?;
        let mut cmd = String::with_capacity(frame.data.len() * 2);
        for b in &frame.data {
            cmd.push_str(&format!("{b:02X}"));
        }
        let resp = self.command(&cmd)?;
        for f in parse_response_frames(&resp) {
            self.pending.push_back(f);
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.pending.pop_front())
    }
}

/// Stateful ELM327 command handler around a raw-frame backend Transport.
pub struct Elm327Server<T: Transport> {
    transport: T,
    header: u32,
    headers_on: bool,
    echo: bool,
}

impl<T: Transport> Elm327Server<T> {
    pub fn new(transport: T) -> Self {
        Elm327Server {
            transport,
            header: 0x7E0,
            headers_on: true,
            echo: false,
        }
    }

    /// Handle one command line and return the response text (without the `>`).
    pub fn handle_line(&mut self, line: &str) -> String {
        let cmd = line.trim();
        if cmd.is_empty() {
            return String::new();
        }
        let upper = cmd.to_ascii_uppercase();
        if let Some(args) = upper.strip_prefix("AT") {
            return self.handle_at(args);
        }
        // Raw CAN frame payload as hex bytes (spaces optional).
        let hex: String = cmd.chars().filter(|c| !c.is_whitespace()).collect();
        if hex.is_empty() || hex.len() % 2 != 0 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return "?".into();
        }
        let data: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("validated hex"))
            .collect();
        let frame = Frame::standard(self.header, data);
        if let Err(e) = self.transport.send(&frame) {
            return format!("CAN ERROR: {e}");
        }
        let mut lines = Vec::new();
        loop {
            match self.transport.recv() {
                Ok(Some(resp)) => lines.push(self.format_frame(&resp)),
                Ok(None) | Err(_) => break,
            }
        }
        if lines.is_empty() {
            "NO DATA".into()
        } else {
            lines.join("\r")
        }
    }

    fn handle_at(&mut self, args: &str) -> String {
        match args {
            "Z" => {
                self.header = 0x7E0;
                self.headers_on = true;
                self.echo = false;
                "ELM327 v1.5".into()
            }
            "E0" => {
                self.echo = false;
                "OK".into()
            }
            "E1" => {
                self.echo = true;
                "OK".into()
            }
            "H0" => {
                self.headers_on = false;
                "OK".into()
            }
            "H1" => {
                self.headers_on = true;
                "OK".into()
            }
            "L0" | "L1" | "S0" | "S1" | "CAF0" | "CAF1" | "AL" => "OK".into(),
            "DPN" => "A6".into(),
            "RV" => "14.2V".into(),
            _ => {
                if let Some(rest) = args.strip_prefix("SH") {
                    if rest.len() == 3 && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                        if let Ok(id) = u32::from_str_radix(rest, 16) {
                            self.header = id;
                            return "OK".into();
                        }
                    }
                    return "?".into();
                }
                if args.starts_with("SP") && args.len() >= 3 {
                    return "OK".into();
                }
                if args.starts_with("ST") || args.starts_with("PP") {
                    return "OK".into();
                }
                "?".into()
            }
        }
    }

    fn format_frame(&self, frame: &Frame) -> String {
        let data: Vec<String> = frame.data.iter().map(|b| format!("{b:02X}")).collect();
        if self.headers_on {
            format!("{:03X} {}", frame.id, data.join(" "))
        } else {
            data.join(" ")
        }
    }
}

/// Serve one connected client (TCP stream or any Read+Write) until EOF.
pub fn handle_elm327_connection<S: Read + Write, T: Transport>(
    mut stream: S,
    transport: T,
) -> std::io::Result<()> {
    let mut server = Elm327Server::new(transport);
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let n = stream.read(&mut byte)?;
        if n == 0 {
            return Ok(());
        }
        match byte[0] {
            b'\r' | b'\n' => {
                if line.is_empty() {
                    continue;
                }
                let cmd = String::from_utf8_lossy(&line).into_owned();
                line.clear();
                let response = server.handle_line(&cmd);
                let mut out = String::new();
                if server.echo {
                    out.push_str(cmd.trim());
                    out.push('\r');
                }
                if !response.is_empty() {
                    out.push_str(&response);
                    out.push('\r');
                }
                out.push('>');
                stream.write_all(out.as_bytes())?;
                stream.flush()?;
            }
            b => line.push(b),
        }
    }
}

/// Accept ELM327 TCP connections forever, creating a fresh backend transport
/// per connection.
pub fn serve_elm327<T, F>(listener: TcpListener, mut make_transport: F) -> std::io::Result<()>
where
    T: Transport,
    F: FnMut() -> T,
{
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let _ = stream.set_nodelay(true);
        let transport = make_transport();
        let _ = handle_elm327_connection(stream, transport);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brands::by_id;
    use crate::sim::{sim_key_for_seed, MockTransport, SESSION_EXTENDED, WRITABLE_CODING_DID};
    use crate::transport::SafetyMode;
    use crate::uds::UdsClient;

    #[test]
    fn server_handles_at_and_raw_frames() {
        let brand = by_id("renault").unwrap();
        let mut server = Elm327Server::new(MockTransport::new(brand));
        assert_eq!(server.handle_line("ATZ"), "ELM327 v1.5");
        assert_eq!(server.handle_line("ATE0"), "OK");
        assert_eq!(server.handle_line("ATH1"), "OK");
        assert_eq!(server.handle_line("ATS1"), "OK");
        assert_eq!(server.handle_line("ATCAF0"), "OK");
        assert_eq!(server.handle_line("ATSP6"), "OK");
        assert_eq!(server.handle_line("ATSH7E0"), "OK");
        assert_eq!(server.handle_line("ATBOGUS"), "?");
        let resp = server.handle_line("0322F190");
        assert!(resp.starts_with("7E8 10 14 62 F1 90"), "resp: {resp}");
        assert_eq!(server.handle_line("ATSH7EF"), "OK");
        assert_eq!(server.handle_line("0322F194"), "NO DATA");
    }

    #[test]
    fn tcp_elm327_transport_end_to_end() {
        let brand = by_id("renault").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_elm327_connection(stream, MockTransport::new(brand)).unwrap();
        });

        let mut elm = Elm327Transport::connect_tcp(&addr.to_string()).unwrap();
        let req = brand.ecus[0].request_id;
        {
            let mut client = UdsClient::new(&mut elm, SafetyMode::Simulation);
            // 20-byte VIN response exercises multi-frame response over ELM.
            assert_eq!(client.read_vin(req).unwrap(), brand.vin);
            // Multi-frame request (FF/FC/CF) for a 16-byte write DID.
            client.diagnostic_session_control(req, SESSION_EXTENDED).unwrap();
            client.security_access(req, 0x01, sim_key_for_seed).unwrap();
            let coding: Vec<u8> = (0..16u8).map(|i| 0x30 + i).collect();
            client.write_did(req, WRITABLE_CODING_DID, &coding).unwrap();
            assert_eq!(client.read_did(req, WRITABLE_CODING_DID).unwrap(), coding);
            assert_eq!(client.read_dtcs(req).unwrap().len(), brand.dtcs.len());
            client.clear_dtcs(req).unwrap();
            assert!(client.read_dtcs(req).unwrap().is_empty());
        }
        drop(elm);
        handle.join().unwrap();
    }
}
