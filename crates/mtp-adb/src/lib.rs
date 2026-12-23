//! A small client for the ADB device protocol. It connects straight to one emulator's adbd,
//! so MTPlayer needs no `adb.exe` and never starts or disturbs an adb server.
#![deny(unsafe_code)]

mod key;

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

pub use key::AdbKey;

const CNXN: u32 = 0x4e58_4e43;
const AUTH: u32 = 0x4854_5541;
const OPEN: u32 = 0x4e45_504f;
const OKAY: u32 = 0x5941_4b4f;
const CLSE: u32 = 0x4553_4c43;
const WRTE: u32 = 0x4554_5257;

const AUTH_TOKEN: u32 = 1;
const AUTH_SIGNATURE: u32 = 2;
const VERSION: u32 = 0x0100_0001;
const MAX_PAYLOAD: u32 = 1 << 20;

/// The largest piece of a file the sync protocol takes.
const SYNC_CHUNK: u64 = 64 * 1024;

/// Why an ADB call failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("adb connection: {0}")]
    Io(#[from] io::Error),
    #[error("adb key {path}: {message}")]
    Key { path: String, message: String },
    #[error("Android refused MTPlayer's adb key")]
    KeyRefused,
    #[error("adb protocol: {0}")]
    Protocol(String),
    #[error("`{command}` failed in Android: {output}")]
    Command { command: String, output: String },
}

pub type Result<T> = std::result::Result<T, Error>;

struct Message {
    command: u32,
    arg0: u32,
    arg1: u32,
    data: Vec<u8>,
}

/// One connection to an adbd. It runs one command at a time.
pub struct Adb {
    socket: TcpStream,
    max_payload: usize,
    next_id: u32,
}

impl Adb {
    /// Connects to `127.0.0.1:port` and proves that MTPlayer holds the key adbd trusts.
    pub fn connect(port: u16, key: &AdbKey, timeout: Duration) -> Result<Self> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let socket = TcpStream::connect_timeout(&address, timeout)?;
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        let mut adb = Self {
            socket,
            max_payload: 4096,
            next_id: 1,
        };
        adb.send(CNXN, VERSION, MAX_PAYLOAD, b"host::features=cmd\0")?;
        let mut signed = false;
        loop {
            let message = adb.receive()?;
            match message.command {
                CNXN => {
                    adb.max_payload = message.arg1.clamp(4096, MAX_PAYLOAD) as usize;
                    return Ok(adb);
                }
                AUTH if message.arg0 == AUTH_TOKEN && !signed => {
                    adb.send(AUTH, AUTH_SIGNATURE, 0, &key.sign(&message.data)?)?;
                    signed = true;
                }
                AUTH => return Err(Error::KeyRefused),
                other => return Err(unexpected(other)),
            }
        }
    }

    /// Sets how long one read or write may wait, for commands that are quiet for a while.
    pub fn set_timeout(&self, timeout: Duration) -> Result<()> {
        self.socket.set_read_timeout(Some(timeout))?;
        self.socket.set_write_timeout(Some(timeout))?;
        Ok(())
    }

    /// Runs a shell command. Returns its output, or an error when its exit code isn't 0.
    pub fn shell(&mut self, command: &str) -> Result<String> {
        let service = format!("exec:( {command} ) 2>&1; echo \"|$?\"");
        let output = self.request(&service, &mut io::empty(), 0)?;
        let text = String::from_utf8_lossy(&output);
        let failed = |output: &str| Error::Command {
            command: command.to_string(),
            output: output.trim().to_string(),
        };
        let (body, code) = text
            .trim_end()
            .rsplit_once('|')
            .ok_or_else(|| failed(&text))?;
        if code == "0" {
            Ok(body.to_string())
        } else {
            Err(failed(body))
        }
    }

    /// Hands `length` bytes of `input` to the package manager. This goes straight to the
    /// system service, as in Google's adb, and is several times faster than a shell pipe.
    pub fn package_command(
        &mut self,
        arguments: &[&str],
        input: &mut dyn Read,
        length: u64,
    ) -> Result<()> {
        let service = format!("abb_exec:package\0{}", arguments.join("\0"));
        let output = self.request(&service, input, length)?;
        let text = String::from_utf8_lossy(&output);
        if text.starts_with("Success") {
            return Ok(());
        }
        Err(Error::Command {
            command: format!("package {}", arguments.join(" ")),
            output: text.trim().to_string(),
        })
    }

    /// Writes `length` bytes of `input` to a file in Android.
    pub fn push(&mut self, remote: &str, input: &mut dyn Read, length: u64) -> Result<()> {
        let mut head = Vec::new();
        let target = format!("{remote},{}", 0o100_660);
        head.extend(b"SEND");
        head.extend((target.len() as u32).to_le_bytes());
        head.extend(target.as_bytes());
        // DONE carries the file's time, and QUIT makes adbd close the stream.
        let tail = b"DONE\0\0\0\0QUIT\0\0\0\0";
        let framed = length + length.div_ceil(SYNC_CHUNK) * 8;
        let total = head.len() as u64 + framed + tail.len() as u64;
        let body = SyncFrames {
            input,
            remaining: length,
            header: Vec::new(),
            chunk: 0,
        };
        let mut stream = head.as_slice().chain(body).chain(&tail[..]);
        let output = self.request("sync:", &mut stream, total)?;
        if output.starts_with(b"OKAY") {
            return Ok(());
        }
        let message = output.get(8..).unwrap_or_default();
        Err(Error::Command {
            command: format!("push {remote}"),
            output: String::from_utf8_lossy(message).into_owned(),
        })
    }

    /// Opens a service, feeds it `length` bytes as fast as it takes them, and returns all it
    /// sends back until it closes.
    fn request(&mut self, service: &str, input: &mut dyn Read, length: u64) -> Result<Vec<u8>> {
        let local = self.next_id;
        self.next_id += 1;
        self.send(OPEN, local, 0, format!("{service}\0").as_bytes())?;

        let mut output = Vec::new();
        let mut remaining = length;
        let mut buffer = vec![0; self.max_payload];
        loop {
            let message = self.receive()?;
            // A late packet of an earlier, already closed stream.
            if message.arg1 != local {
                continue;
            }
            match message.command {
                OKAY if remaining > 0 => {
                    let want = remaining.min(buffer.len() as u64) as usize;
                    input.read_exact(&mut buffer[..want])?;
                    self.send(WRTE, local, message.arg0, &buffer[..want])?;
                    remaining -= want as u64;
                }
                OKAY => {}
                WRTE => {
                    output.extend_from_slice(&message.data);
                    self.send(OKAY, local, message.arg0, &[])?;
                }
                CLSE => {
                    // An arg0 of 0 means that adbd refused to open the stream.
                    if message.arg0 == 0 {
                        return Err(Error::Protocol("adbd refused the command".into()));
                    }
                    self.send(CLSE, local, message.arg0, &[])?;
                    return Ok(output);
                }
                other => return Err(unexpected(other)),
            }
        }
    }

    fn send(&mut self, command: u32, arg0: u32, arg1: u32, data: &[u8]) -> Result<()> {
        let sum = data
            .iter()
            .fold(0u32, |sum, b| sum.wrapping_add(u32::from(*b)));
        let mut packet = Vec::with_capacity(24 + data.len());
        for word in [command, arg0, arg1, data.len() as u32, sum, !command] {
            packet.extend_from_slice(&word.to_le_bytes());
        }
        packet.extend_from_slice(data);
        self.socket.write_all(&packet)?;
        Ok(())
    }

    fn receive(&mut self) -> Result<Message> {
        let mut header = [0; 24];
        self.socket.read_exact(&mut header)?;
        let word = |i: usize| u32::from_le_bytes(header[i * 4..][..4].try_into().unwrap());
        // The guest is not trusted, so its length is checked before anything is allocated.
        if word(5) != !word(0) || word(3) > MAX_PAYLOAD {
            return Err(Error::Protocol("a malformed packet".into()));
        }
        let mut data = vec![0; word(3) as usize];
        self.socket.read_exact(&mut data)?;
        Ok(Message {
            command: word(0),
            arg0: word(1),
            arg1: word(2),
            data,
        })
    }
}

/// Splits a file into the sync protocol's `DATA` chunks while it is read.
struct SyncFrames<'a> {
    input: &'a mut dyn Read,
    remaining: u64,
    header: Vec<u8>,
    chunk: u64,
}

impl Read for SyncFrames<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.header.is_empty() && self.chunk == 0 {
            self.chunk = self.remaining.min(SYNC_CHUNK);
            if self.chunk == 0 {
                return Ok(0);
            }
            self.remaining -= self.chunk;
            self.header.extend(b"DATA");
            self.header.extend((self.chunk as u32).to_le_bytes());
        }
        if !self.header.is_empty() {
            let count = self.header.len().min(buffer.len());
            buffer[..count].copy_from_slice(&self.header[..count]);
            self.header.drain(..count);
            return Ok(count);
        }
        let limit = (buffer.len() as u64).min(self.chunk) as usize;
        let count = self.input.read(&mut buffer[..limit])?;
        self.chunk -= count as u64;
        Ok(count)
    }
}

fn unexpected(command: u32) -> Error {
    Error::Protocol(format!("unexpected packet {command:#010x}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn peer(socket: TcpStream) -> Adb {
        Adb {
            socket,
            max_payload: 4096,
            next_id: 1,
        }
    }

    /// Runs `device` as adbd on a loopback port and returns the port.
    fn device(run: impl FnOnce(Adb) + Send + 'static) -> u16 {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || run(peer(listener.accept().unwrap().0)));
        port
    }

    fn connect(port: u16) -> Result<Adb> {
        let dir = tempfile::tempdir().unwrap();
        let key = AdbKey::load_or_create(dir.path()).unwrap();
        Adb::connect(port, &key, Duration::from_secs(5))
    }

    #[test]
    fn an_install_sends_the_file_and_checks_the_answer() {
        let port = device(|mut d| {
            assert_eq!(d.receive().unwrap().command, CNXN);
            d.send(AUTH, AUTH_TOKEN, 0, &[7; 20]).unwrap();
            let reply = d.receive().unwrap();
            assert_eq!(
                (reply.command, reply.arg0, reply.data.len()),
                (AUTH, AUTH_SIGNATURE, 256)
            );
            d.send(CNXN, VERSION, 4096, b"device::\0").unwrap();
            let open = d.receive().unwrap();
            assert_eq!(open.data, b"abb_exec:package\0install-write\x001\0");
            let mut got = Vec::new();
            while got.len() < 5000 {
                d.send(OKAY, 9, open.arg0, &[]).unwrap();
                got.extend(d.receive().unwrap().data);
            }
            assert_eq!(got, vec![3; 5000]);
            d.send(WRTE, 9, open.arg0, b"Success: streamed 5000 bytes\n")
                .unwrap();
            assert_eq!(d.receive().unwrap().command, OKAY);
            d.send(CLSE, 9, open.arg0, &[]).unwrap();
            d.receive().unwrap();
        });
        let mut adb = connect(port).unwrap();
        adb.package_command(&["install-write", "1"], &mut &[3; 5000][..], 5000)
            .unwrap();
    }

    #[test]
    fn a_failed_command_is_an_error_with_its_output() {
        let port = device(|mut d| {
            d.receive().unwrap();
            d.send(CNXN, VERSION, 4096, b"device::\0").unwrap();
            let open = d.receive().unwrap();
            d.send(WRTE, 9, open.arg0, b"no such app|1\n").unwrap();
            d.receive().unwrap();
            d.send(CLSE, 9, open.arg0, &[]).unwrap();
            d.receive().unwrap();
        });
        let error = connect(port).unwrap().shell("x").unwrap_err().to_string();
        assert!(error.contains("no such app"), "{error}");
    }

    #[test]
    fn a_pushed_file_is_split_into_chunks_of_the_right_size() {
        for size in [0, 1, SYNC_CHUNK, SYNC_CHUNK + 1, 3 * SYNC_CHUNK] {
            let data = vec![5; size as usize];
            let mut framed = Vec::new();
            let mut frames = SyncFrames {
                input: &mut data.as_slice(),
                remaining: size,
                header: Vec::new(),
                chunk: 0,
            };
            frames.read_to_end(&mut framed).unwrap();
            let expected: Vec<u8> = data
                .chunks(SYNC_CHUNK as usize)
                .flat_map(|c| [b"DATA", &(c.len() as u32).to_le_bytes()[..], c].concat())
                .collect();
            assert!(framed == expected, "{size}");
            assert_eq!(framed.len() as u64, size + size.div_ceil(SYNC_CHUNK) * 8);
        }
    }

    #[test]
    fn a_refused_key_is_reported() {
        let port = device(|mut d| {
            for _ in 0..2 {
                d.receive().unwrap();
                d.send(AUTH, AUTH_TOKEN, 0, &[7; 20]).unwrap();
            }
            let _ = d.receive();
        });
        assert!(matches!(connect(port), Err(Error::KeyRefused)));
    }

    #[test]
    fn an_oversized_packet_is_refused() {
        let port = device(|mut d| {
            d.receive().unwrap();
            let words = [CNXN, 0, 0, u32::MAX, 0, !CNXN];
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            d.socket.write_all(&bytes).unwrap();
            let _ = d.receive();
        });
        assert!(matches!(connect(port), Err(Error::Protocol(_))));
    }
}
