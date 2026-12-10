// Minimal PNG generator - pure Rust, no dependencies
// Creates a 256x256 icon with green VI text on dark background

use std::fs::File;
use std::io::Write;

// Simple DEFLATE implementation for PNG IDAT
mod deflate {
    pub fn compress(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        
        // Zlib header (CMF=0x78, FLG=0x01 for default compression)
        out.push(0x78);
        out.push(0x01);
        
        // Process in blocks of 65535
        for chunk in data.chunks(65535) {
            let is_last = chunk.len() < 65535 || chunk == data.chunks(65535).last().unwrap();
            let block_type = if is_last { 0x01 } else { 0x00 }; // BFINAL + BTYPE=00 (stored)
            
            out.push(block_type);
            
            let len = chunk.len() as u16;
            out.extend(&len.to_le_bytes());
            out.extend(&(!len).to_le_bytes());
            out.extend(chunk);
        }
        
        // Adler-32 checksum
        let mut a = 1u32;
        let mut b = 0u32;
        for &byte in data {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        let adler = (b << 16) | a;
        out.extend(&adler.to_be_bytes());
        
        out
    }
}

fn main() {
    // PNG signature
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    
    // IHDR chunk
    let ihdr_data = create_ihdr(256, 256, 8, 6); // RGBA
    png.extend(create_chunk(b"IHDR", &ihdr_data));
    
    // Create image data
    let mut raw = Vec::new();
    for y in 0..256 {
        raw.push(0); // filter type: none
        for x in 0..256 {
            let dx = (x as i32 - 128).abs();
            let dy = (y as i32 - 128).abs();
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            
            // Draw a green circle with "VI" text approximation
            let in_circle = dist < 96.0;
            let in_text = draw_vi_text(x, y);
            
            if in_text {
                // Bright green for text
                raw.extend([0x00, 0xFF, 0x88, 0xFF]);
            } else if in_circle {
                // Darker green for circle
                raw.extend([0x32, 0xB8, 0x46, 0xFF]);
            } else if dist < 112.0 {
                // Border
                raw.extend([0x4C, 0xD9, 0x64, 0xFF]);
            } else {
                // Dark background
                raw.extend([0x12, 0x12, 0x14, 0xFF]);
            }
        }
    }
    
    // Compress
    let compressed = deflate::compress(&raw);
    png.extend(create_chunk(b"IDAT", &compressed));
    
    // IEND chunk
    png.extend(create_chunk(b"IEND", &[]));
    
    File::create("assets/icon.png").unwrap().write_all(&png).unwrap();
    println!("Created assets/icon.png ({} bytes)", png.len());
    
    // Create ICO with embedded PNG
    let mut ico = Vec::new();
    // ICO header: reserved(2), type(2)=1, count(2)=1
    ico.extend([0, 0, 1, 0, 1, 0]);
    // Directory entry: width(1), height(1), colors(1), reserved(1), planes(2), bitcount(2), size(4), offset(4)
    ico.extend([0, 0, 0, 0, 0, 0, 32, 0]); // 256x256 (0=256), 32-bit
    let png_len = png.len() as u32;
    ico.extend(&png_len.to_le_bytes());
    ico.extend(&22u32.to_le_bytes()); // offset after header (6) + dir entry (16) = 22
    ico.extend(&png);
    
    File::create("assets/icon.ico").unwrap().write_all(&ico).unwrap();
    println!("Created assets/icon.ico ({} bytes)", ico.len());
}

fn draw_vi_text(x: u32, y: u32) -> bool {
    // Simple "VI" text drawing - approximate positions
    // V: left side, I: right side
    let cx = x as i32;
    let cy = y as i32;
    
    // Center at (128, 128), text size ~60x80
    let tx = cx - 128;
    let ty = cy - 128;
    
    // Scale coordinates
    let sx = tx * 2;
    let sy = ty * 2;
    
    // "V" shape (left, roughly -60 to 0 in x)
    if sx >= -120 && sx <= 0 && sy >= -80 && sy <= 80 {
        let v_left = -120 + (sy + 80).abs() / 2; // V widens toward bottom
        if sx >= v_left && sx <= v_left + 8 {
            return true;
        }
    }
    
    // "I" shape (right, roughly 0 to 60 in x)
    if sx >= 0 && sx <= 120 && sy >= -80 && sy <= 80 {
        // Top bar
        if sy >= -80 && sy <= -60 && sx >= 10 && sx <= 110 {
            return true;
        }
        // Middle stem
        if sy >= -60 && sy <= 60 && sx >= 50 && sx <= 70 {
            return true;
        }
        // Bottom bar
        if sy >= 60 && sy <= 80 && sx >= 10 && sx <= 110 {
            return true;
        }
    }
    
    false
}

fn create_ihdr(width: u32, height: u32, bit_depth: u8, color_type: u8) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend(&width.to_be_bytes());
    data.extend(&height.to_be_bytes());
    data.push(bit_depth);
    data.push(color_type);
    data.push(0); // compression method
    data.push(0); // filter method
    data.push(0); // interlace method
    data
}

fn create_chunk(chunk_type: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = Vec::new();
    chunk.extend(&(data.len() as u32).to_be_bytes());
    chunk.extend(chunk_type);
    chunk.extend(data);
    // CRC32 - compute properly over chunk_type + data
    let crc = crc32::crc32_combine(crc32::crc32(chunk_type), data);
    chunk.extend(&crc.to_be_bytes());
    chunk
}

// Simple CRC32
mod crc32 {
    pub fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFFFFFFu32;
        for &byte in data {
            crc = crc32_update(crc, &[byte]);
        }
        crc ^ 0xFFFFFFFF
    }
    
    pub fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
        for &byte in data {
            crc ^= byte as u32;
            for _ in 0..8 {
                if crc & 1 != 0 {
                    crc = (crc >> 1) ^ 0xEDB88320;
                } else {
                    crc >>= 1;
                }
            }
        }
        crc
    }
    
    // For chaining: compute CRC of first part, then continue with second part
    pub fn crc32_combine(crc1: u32, data2: &[u8]) -> u32 {
        let mut crc = crc1 ^ 0xFFFFFFFF; // Reverse the final XOR to get intermediate state
        for &byte in data2 {
            crc ^= byte as u32;
            for _ in 0..8 {
                if crc & 1 != 0 {
                    crc = (crc >> 1) ^ 0xEDB88320;
                } else {
                    crc >>= 1;
                }
            }
        }
        crc ^ 0xFFFFFFFF
    }
}