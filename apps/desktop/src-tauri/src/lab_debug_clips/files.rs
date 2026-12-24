//! Folder checks and the lossless PNG encoder of the debug clips (LAB-002).

use std::fs;
use std::io::{self, Write};
use std::path::Path;

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// A real directory, never a link to one.
pub(super) fn safe_directory(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_dir())
        .unwrap_or(false)
}

/// `Ok(false)` when nothing is there; an error when something else is in the way.
pub(super) fn safe_directory_if_present(path: &Path) -> Result<bool, ()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() => Ok(true),
        Ok(_) => Err(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(()),
    }
}

/// Bytes held by the files under `path`; links are not followed.
pub(super) fn directory_bytes(path: &Path) -> Result<u64, ()> {
    if !safe_directory_if_present(path)? {
        return Ok(0);
    }
    let Ok(entries) = fs::read_dir(path) else {
        return Ok(0);
    };
    let mut total = 0_u64;
    for entry in entries {
        let path = entry.map_err(|_| ())?.path();
        let metadata = fs::symlink_metadata(&path).map_err(|_| ())?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_file() {
            total = total.saturating_add(metadata.len());
        } else if metadata.is_dir() {
            total = total.saturating_add(directory_bytes(&path)?);
        }
    }
    Ok(total)
}

pub(super) fn encode_png_bgra(
    width: u32,
    height: u32,
    stride: u32,
    bgra: &[u8],
) -> Result<Vec<u8>, ()> {
    if width == 0
        || height == 0
        || width > 4096
        || height > 4096
        || stride < width.saturating_mul(4)
    {
        return Err(());
    }
    let expected = usize::try_from(height)
        .ok()
        .and_then(|height| height.checked_mul(stride as usize))
        .ok_or(())?;
    if bgra.len() != expected {
        return Err(());
    }
    let row_bytes = usize::try_from(width)
        .ok()
        .and_then(|width| width.checked_mul(4))
        .ok_or(())?;
    let mut raw = Vec::with_capacity(height as usize * (row_bytes + 1));
    for row in 0..height as usize {
        raw.push(0); // PNG filter 0: lossless, bounded, and simple to decode.
        let source = row * stride as usize;
        for pixel in bgra[source..source + row_bytes].chunks_exact(4) {
            raw.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&raw).map_err(|_| ())?;
    let compressed = encoder.finish().map_err(|_| ())?;

    let mut png = PNG_SIGNATURE.to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_png_chunk(&mut png, b"IHDR", &header)?;
    push_png_chunk(&mut png, b"IDAT", &compressed)?;
    push_png_chunk(&mut png, b"IEND", &[])?;
    Ok(png)
}

fn push_png_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<(), ()> {
    let length = u32::try_from(data.len()).map_err(|_| ())?;
    png.extend_from_slice(&length.to_be_bytes());
    let start = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let crc = png_crc32(&png[start..]);
    png.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

fn png_crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    #[test]
    fn png_encoding_round_trips_a_synthetic_bgra_frame() {
        let (width, height) = (32_u32, 16_u32);
        let mut pixels = Vec::new();
        let mut expected = Vec::new();
        for y in 0..height {
            expected.push(0);
            for x in 0..width {
                let (blue, green, red) = (x as u8, y as u8, x.wrapping_add(y) as u8);
                pixels.extend_from_slice(&[blue, green, red, 255]);
                expected.extend_from_slice(&[red, green, blue, 255]);
            }
        }
        let png = encode_png_bgra(width, height, width * 4, &pixels).unwrap();
        assert!(png.starts_with(PNG_SIGNATURE));
        assert_eq!(&png[16..20], width.to_be_bytes());
        assert_eq!(&png[20..24], height.to_be_bytes());
        let length = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let mut raw = Vec::new();
        ZlibDecoder::new(&png[41..41 + length])
            .read_to_end(&mut raw)
            .unwrap();
        assert_eq!(raw, expected);
    }
}
