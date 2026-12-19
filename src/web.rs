//! Plays the Spectrum in a browser on this computer. One small page draws the pictures that come
//! over a WebSocket, fifty a second, and sends the keys back.
//!
//! A message to the page starts with 0 for a picture, which is WIDTH x HEIGHT colour numbers, two to
//! a byte with the left one in the high half, or 1 for that frame's sound, which is 16-bit samples. A
//! message from the page starts with a byte that says what it is:
//!
//! - 0: a key, as its half row times 8 plus its bit, and then whether it went down
//! - 1: switch the machine off and on
//! - 2: a .sna snapshot to run
//! - 3: a .tap tape to load
//! - 4: a .z80 snapshot to run
//! - 5: a Kempston joystick, as whether it's plugged in and then its byte

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::files::{self, Tape};
use crate::keys::Keys;
use crate::spectrum::{BOOT_FRAMES, Spectrum};

const PAGE: &str = include_str!("page.html");
/// 69888 T-states at 3.5 MHz.
const FRAME: Duration = Duration::from_micros(19968);
/// The largest message that the page may send. A tape can't usefully be longer.
const LARGEST: usize = 1 << 20;

/// What the thread that reads from the browser passes to the one that runs the machine.
struct Inbox {
    messages: Vec<Vec<u8>>,
    closed: bool,
}

pub fn serve(rom: Vec<u8>, port: u16) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("The Spectrum is at http://localhost:{}/ (Ctrl+C stops it)", port);
    let rom = Arc::new(rom);
    loop {
        // A browser also opens connections that it never uses, so each has its own thread.
        if let Ok((stream, _)) = listener.accept() {
            let rom = rom.clone();
            thread::spawn(move || {
                let _ = answer(stream, &rom, port);
            });
        }
    }
}

struct Request {
    path: String,
    host: String,
    origin: String,
    key: String,
}

/// Reads a request's headers. It gives up on one that is too long, slow or odd.
fn request(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut byte = [0u8; 1];
    while !bytes.ends_with(b"\r\n\r\n") {
        if bytes.len() >= 16384 || stream.read(&mut byte)? == 0 {
            return Ok(None);
        }
        bytes.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    let mut lines = text.lines();
    let first = match lines.next() {
        Some(line) => line,
        None => return Ok(None),
    };
    let mut words = first.split(' ');
    if words.next() != Some("GET") {
        return Ok(None);
    }
    let path = match words.next() {
        Some(path) => path.to_string(),
        None => return Ok(None),
    };
    let mut request =
        Request { path, host: String::new(), origin: String::new(), key: String::new() };
    for line in lines {
        if let Some(colon) = line.find(':') {
            let name = line[..colon].to_ascii_lowercase();
            let value = line[colon + 1..].trim().to_string();
            if name == "host" {
                request.host = value;
            } else if name == "origin" {
                request.origin = value;
            } else if name == "sec-websocket-key" {
                request.key = value;
            }
        }
    }
    Ok(Some(request))
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &str) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        status,
        kind,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

fn answer(mut stream: TcpStream, rom: &[u8], port: u16) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let request = match request(&mut stream)? {
        Some(request) => request,
        None => return Ok(()),
    };
    // Another site can point its name at this computer, or open a WebSocket to it. Neither gets in.
    let ours = request.host == format!("localhost:{}", port)
        || request.host == format!("127.0.0.1:{}", port);
    if !ours {
        return respond(&mut stream, "403 Forbidden", "text/plain", "Use localhost.");
    }
    if request.path == "/" {
        respond(&mut stream, "200 OK", "text/html", PAGE)
    } else if request.path == "/play" && !request.key.is_empty() {
        if request.origin != format!("http://{}", request.host) {
            return respond(&mut stream, "403 Forbidden", "text/plain", "Wrong origin.");
        }
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {}\r\n\r\n",
            accept_key(&request.key)
        );
        stream.write_all(head.as_bytes())?;
        play(stream, rom)
    } else {
        respond(&mut stream, "404 Not Found", "text/plain", "There is nothing here.")
    }
}

/// Reads the browser's messages until it leaves.
fn listen(mut stream: TcpStream, inbox: Arc<Mutex<Inbox>>) {
    loop {
        match message(&mut stream) {
            Ok(Some(bytes)) => {
                let mut inbox = inbox.lock().unwrap();
                if inbox.messages.len() < 1000 {
                    inbox.messages.push(bytes);
                }
            }
            _ => break,
        }
    }
    inbox.lock().unwrap().closed = true;
}

/// One message, or `None` if the browser is closing or sent something that our page never does.
fn message(stream: &mut TcpStream) -> io::Result<Option<Vec<u8>>> {
    let mut whole: Vec<u8> = Vec::new();
    loop {
        // A long message can come in several parts. The first is binary and the others continue it.
        let mut head = [0u8; 2];
        stream.read_exact(&mut head)?;
        let last = head[0] & 0x80 != 0;
        let kind = if whole.is_empty() { 2 } else { 0 };
        // Every browser masks what it sends.
        if head[0] & 0x7F != kind || head[1] & 0x80 == 0 {
            return Ok(None);
        }
        let mut size = (head[1] & 0x7F) as u64;
        if size >= 126 {
            let mut length = [0u8; 8];
            let count = if size == 126 { 2usize } else { 8usize };
            stream.read_exact(&mut length[..count])?;
            size = 0;
            for byte in &length[..count] {
                size = (size << 8) | (*byte as u64);
            }
        }
        if size == 0 || size > (LARGEST - whole.len()) as u64 {
            return Ok(None);
        }
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask)?;
        let mut part = vec![0u8; size as usize];
        stream.read_exact(&mut part)?;
        for place in 0..part.len() {
            part[place] ^= mask[place & 3];
        }
        whole.extend_from_slice(&part);
        if last {
            return Ok(Some(whole));
        }
    }
}

/// Does what a message asks for. One that makes no sense changes nothing.
fn obey(message: &[u8], machine: &mut Spectrum, keys: &mut Keys, rom: &[u8]) {
    let kind = message[0];
    let body = &message[1..];
    if kind == 0 && body.len() == 2 {
        keys.add(body[0], body[1] != 0);
        return;
    }
    if kind == 5 && body.len() == 2 {
        machine.ula.joystick = if body[0] != 0 { Some(body[1] & 0x1F) } else { None };
        return;
    }
    let mut fresh = match Spectrum::new(rom) {
        Some(fresh) => fresh,
        None => return,
    };
    fresh.ula.joystick = machine.ula.joystick;
    let mut typed = Keys::new();
    if kind == 2 {
        if !files::load_snapshot(&mut fresh, body) {
            return;
        }
    } else if kind == 3 {
        match Tape::parse(body) {
            Some(tape) => {
                for _ in 0..BOOT_FRAMES {
                    fresh.frame();
                }
                fresh.tape = tape;
                typed.type_load();
            }
            None => return,
        }
    } else if kind == 4 {
        if !files::load_z80(&mut fresh, body) {
            return;
        }
    } else if kind != 1 {
        return;
    }
    *machine = fresh;
    *keys = typed;
}

/// Starts a whole binary message of a kind and then `size` bytes, from 125 to 65534 of them.
fn start_message(out: &mut Vec<u8>, kind: u8, size: usize) {
    let length = size + 1;
    out.push(0x82);
    out.push(126);
    out.push((length >> 8) as u8);
    out.push(length as u8);
    out.push(kind);
}

fn play(mut stream: TcpStream, rom: &[u8]) -> io::Result<()> {
    stream.set_read_timeout(None)?;
    stream.set_nodelay(true)?;
    let inbox = Arc::new(Mutex::new(Inbox { messages: Vec::new(), closed: false }));
    let reading = stream.try_clone()?;
    let theirs = inbox.clone();
    thread::spawn(move || listen(reading, theirs));

    let mut machine = match Spectrum::new(rom) {
        Some(machine) => machine,
        None => return Ok(()),
    };
    let mut keys = Keys::new();
    let mut next = Instant::now();
    loop {
        let messages = {
            let mut inbox = inbox.lock().unwrap();
            if inbox.closed {
                return Ok(());
            }
            std::mem::take(&mut inbox.messages)
        };
        for message in &messages {
            obey(message, &mut machine, &mut keys, rom);
        }
        keys.apply(&mut machine);
        machine.frame();

        let pixels = machine.picture();
        let half = pixels.len() / 2;
        let samples = &machine.ula.beeper.samples;
        let mut out: Vec<u8> = Vec::with_capacity(half + samples.len() * 2 + 10);
        start_message(&mut out, 1, samples.len() * 2);
        for sample in samples {
            out.push(*sample as u8);
            out.push((*sample >> 8) as u8);
        }
        start_message(&mut out, 0, half);
        for pair in 0..half {
            out.push((pixels[pair * 2] << 4) | pixels[pair * 2 + 1]);
        }
        stream.write_all(&out)?;

        next += FRAME;
        let time = Instant::now();
        if next > time {
            thread::sleep(next - time);
        } else if time - next > Duration::from_millis(200) {
            // It was held up, and shouldn't race to catch up.
            next = time;
        }
    }
}

/// The answer that proves to a browser that this speaks WebSocket.
fn accept_key(key: &str) -> String {
    let mut text = String::from(key);
    text.push_str("258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64(&sha1(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for group in bytes.chunks(3) {
        let second = if group.len() > 1 { group[1] } else { 0 };
        let third = if group.len() > 2 { group[2] } else { 0 };
        let bits = ((group[0] as u32) << 16) | ((second as u32) << 8) | (third as u32);
        for place in 0..4usize {
            if place <= group.len() {
                let letter = (bits >> (18 - 6 * place)) & 63;
                out.push(letters[letter as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// SHA-1, which the WebSocket handshake asks for. It isn't used to protect anything.
fn sha1(bytes: &[u8]) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    data.extend_from_slice(bytes);
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    let bits = (bytes.len() as u64) * 8;
    for place in 0..8u32 {
        data.push((bits >> (56 - 8 * place)) as u8);
    }

    let mut state = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    for block in data.chunks(64) {
        let mut words = [0u32; 80];
        for i in 0..16usize {
            words[i] = ((block[i * 4] as u32) << 24)
                | ((block[i * 4 + 1] as u32) << 16)
                | ((block[i * 4 + 2] as u32) << 8)
                | (block[i * 4 + 3] as u32);
        }
        for i in 16..80usize {
            words[i] =
                (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
        }
        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        for i in 0..80usize {
            let (mixed, constant) = if i < 20 {
                ((b & c) | (!b & d), 0x5A82_7999u32)
            } else if i < 40 {
                (b ^ c ^ d, 0x6ED9_EBA1u32)
            } else if i < 60 {
                ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32)
            } else {
                (b ^ c ^ d, 0xCA62_C1D6u32)
            };
            let sum = a
                .rotate_left(5)
                .wrapping_add(mixed)
                .wrapping_add(e)
                .wrapping_add(constant)
                .wrapping_add(words[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = sum;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
    }
    let mut out: Vec<u8> = Vec::new();
    for value in state {
        out.push((value >> 24) as u8);
        out.push((value >> 16) as u8);
        out.push((value >> 8) as u8);
        out.push(value as u8);
    }
    out
}
