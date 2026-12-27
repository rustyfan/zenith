use std::io::{self, Write};
use std::path::Path;

pub(super) fn save_rgba8(
    path: &Path,
    width: u32,
    height: u32,
    mut pixels: Vec<u8>,
) -> io::Result<()> {
    debug_assert_eq!(pixels.len(), width as usize * height as usize * 4);
    let mut header = [0u8; 54];
    header[..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
    header[10..14].copy_from_slice(&54u32.to_le_bytes());
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[18..22].copy_from_slice(&width.to_le_bytes());
    // A negative BMP height keeps the readback rows in top-to-bottom order.
    header[22..26].copy_from_slice(&(-(height as i32)).to_le_bytes());
    header[26..28].copy_from_slice(&1u16.to_le_bytes());
    header[28..30].copy_from_slice(&32u16.to_le_bytes());
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let mut file = std::fs::File::create(path)?;
    file.write_all(&header)?;
    file.write_all(&pixels)
}
