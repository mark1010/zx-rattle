//! Writes a picture as an uncompressed PNG with the Spectrum's palette.

fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn number(out: &mut Vec<u8>, value: u32) {
    out.push((value >> 24) as u8);
    out.push((value >> 16) as u8);
    out.push((value >> 8) as u8);
    out.push(value as u8);
}

fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    number(out, data.len() as u32);
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(kind);
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    number(out, checksum(&body));
}

fn palette() -> Vec<u8> {
    let mut colours: Vec<u8> = Vec::new();
    for colour in 0..16u8 {
        let level = if colour >= 8 { 0xFFu8 } else { 0xD7u8 };
        colours.push(if colour & 2 != 0 { level } else { 0 });
        colours.push(if colour & 4 != 0 { level } else { 0 });
        colours.push(if colour & 1 != 0 { level } else { 0 });
    }
    colours
}

/// `pixels` holds colour numbers below 16, a row at a time. Each becomes `scale` by `scale`.
pub fn encode(pixels: &[u8], width: usize, height: usize, scale: usize) -> Vec<u8> {
    let mut rows: Vec<u8> = Vec::new();
    for y in 0..height * scale {
        rows.push(0);
        for x in 0..width * scale {
            rows.push(pixels[(y / scale) * width + x / scale]);
        }
    }

    let mut data: Vec<u8> = vec![0x78, 0x01];
    let mut at = 0usize;
    while at < rows.len() {
        let size = (rows.len() - at).min(65535);
        data.push(if at + size == rows.len() { 1 } else { 0 });
        let length = size as u16;
        data.push(length as u8);
        data.push((length >> 8) as u8);
        data.push(!length as u8);
        data.push((!length >> 8) as u8);
        data.extend_from_slice(&rows[at..at + size]);
        at += size;
    }
    let mut first = 1u32;
    let mut second = 0u32;
    for byte in &rows {
        first = (first + *byte as u32) % 65521;
        second = (second + first) % 65521;
    }
    number(&mut data, (second << 16) | first);

    let mut header: Vec<u8> = Vec::new();
    number(&mut header, (width * scale) as u32);
    number(&mut header, (height * scale) as u32);
    // 8 bits a pixel, by palette.
    header.extend_from_slice(&[8, 3, 0, 0, 0]);

    let mut out: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"PLTE", &palette());
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    out
}
