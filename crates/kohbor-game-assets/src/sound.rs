//! Read-only decoding of compiled Source 2 sounds (`*.vsnd_c`) that store raw PCM.
//!
//! Layout (worked out from the installed game's bytes in the 2026-11-30 Blink spike; the
//! resource container is the same one `texture.rs` reads):
//! * resource header: u32 resource size, u16 header version (12), u16 type version,
//!   u32 block-table offset (relative to byte 8), u32 block count; block offsets are
//!   relative to their own offset field.
//! * `DATA` block, type version < 4: a bit-packed u32 (type bits 0-1, bits per sample 2-6,
//!   channels 7-8, sample size 9-11, audio format 12-13, sample rate 14-30), then i32 loop
//!   start, u32 sample count, f32 duration.
//! * `DATA` block, type version >= 4: u16 sample rate, u8 format (0 = PCM16), u8 channels,
//!   i32 loop start, u32 sample count, f32 duration.
//! * the audio bytes follow the resource (from the declared resource size to the end).
//!
//! Only 16-bit PCM whose byte count equals `samples * channels * 2` is accepted; MP3 and
//! anything else fail closed with a reason.

use crate::vpk::{Error, Result};

/// Longest sound accepted (seconds); the Blink sounds are 2-4 s.
const MAX_SECONDS: u64 = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundPcm {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved signed 16-bit samples.
    pub samples: Vec<i16>,
}

impl SoundPcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }
}

/// Decode one compiled sound resource whose payload is raw 16-bit PCM.
pub fn decode_vsnd_c(bytes: &[u8]) -> Result<SoundPcm> {
    if bytes.len() < 16 {
        return Err(Error::InvalidSound("resource header is truncated"));
    }
    let resource_size = usize::try_from(u32_at(bytes, 0)?)
        .map_err(|_| Error::InvalidSound("resource size does not fit memory"))?;
    if resource_size < 16 || resource_size > bytes.len() {
        return Err(Error::InvalidSound(
            "declared resource size is outside the file",
        ));
    }
    if u16_at(bytes, 4)? != 12 {
        return Err(Error::InvalidSound("unsupported resource header version"));
    }
    let type_version = u16_at(bytes, 6)?;
    let table_start = 8_usize
        .checked_add(
            usize::try_from(u32_at(bytes, 8)?)
                .map_err(|_| Error::InvalidSound("block table offset does not fit memory"))?,
        )
        .ok_or(Error::InvalidSound("block table offset overflow"))?;
    let block_count = usize::try_from(u32_at(bytes, 12)?)
        .map_err(|_| Error::InvalidSound("block count does not fit memory"))?;
    let table_end = block_count
        .checked_mul(12)
        .and_then(|length| table_start.checked_add(length))
        .ok_or(Error::InvalidSound("block table length overflow"))?;
    if block_count > 64 || table_start < 16 || table_end > resource_size {
        return Err(Error::InvalidSound("block table is outside the resource"));
    }
    let mut data_block = None;
    for index in 0..block_count {
        let entry = table_start + index * 12;
        let tag = bytes
            .get(entry..entry + 4)
            .ok_or(Error::InvalidSound("block tag is truncated"))?;
        let relative = usize::try_from(u32_at(bytes, entry + 4)?)
            .map_err(|_| Error::InvalidSound("block offset does not fit memory"))?;
        let offset = (entry + 4)
            .checked_add(relative)
            .ok_or(Error::InvalidSound("block offset overflow"))?;
        let length = usize::try_from(u32_at(bytes, entry + 8)?)
            .map_err(|_| Error::InvalidSound("block length does not fit memory"))?;
        let end = offset
            .checked_add(length)
            .ok_or(Error::InvalidSound("block range overflow"))?;
        if end > resource_size {
            return Err(Error::InvalidSound("block exceeds the resource"));
        }
        if tag == b"DATA" {
            if data_block.is_some() {
                return Err(Error::InvalidSound("duplicate DATA block"));
            }
            data_block = Some((offset, length));
        }
    }
    let (data, length) = data_block.ok_or(Error::InvalidSound("DATA block is absent"))?;
    if length < 16 {
        return Err(Error::InvalidSound(
            "DATA block is too short for a sound header",
        ));
    }
    let (sample_rate, channels, pcm16) = if type_version < 4 {
        let packed = u32_at(bytes, data)?;
        let kind = packed & 0b11;
        let bits = (packed >> 2) & 0b1_1111;
        let channels = (packed >> 7) & 0b11;
        let rate = (packed >> 14) & 0x1_FFFF;
        (rate, channels, kind == 1 && bits == 16)
    } else {
        let rate = u32::from(u16_at(bytes, data)?);
        let format = *bytes
            .get(data + 2)
            .ok_or(Error::InvalidSound("sound format is truncated"))?;
        let channels = u32::from(
            *bytes
                .get(data + 3)
                .ok_or(Error::InvalidSound("channel count is truncated"))?,
        );
        (rate, channels, format == 0)
    };
    if !pcm16 {
        return Err(Error::InvalidSound("sound is not 16-bit PCM"));
    }
    if !(1..=2).contains(&channels) {
        return Err(Error::InvalidSound("unsupported channel count"));
    }
    if !(8_000..=96_000).contains(&sample_rate) {
        return Err(Error::InvalidSound("unsupported sample rate"));
    }
    let sample_count = u64::from(u32_at(bytes, data + 8)?);
    if sample_count == 0 || sample_count > MAX_SECONDS * u64::from(sample_rate) {
        return Err(Error::InvalidSound(
            "sample count is outside the accepted range",
        ));
    }
    let audio = &bytes[resource_size..];
    let expected = sample_count
        .checked_mul(u64::from(channels) * 2)
        .ok_or(Error::InvalidSound("audio length overflow"))?;
    if audio.len() as u64 != expected {
        return Err(Error::InvalidSound(
            "audio byte count does not match the header",
        ));
    }
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(audio.len() / 2)
        .map_err(|_| Error::AllocationFailed)?;
    samples.extend(
        audio
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]])),
    );
    Ok(SoundPcm {
        sample_rate,
        channels: channels as u16,
        samples,
    })
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16> {
    let slice = offset
        .checked_add(2)
        .and_then(|end| bytes.get(offset..end))
        .ok_or(Error::InvalidSound("integer is truncated"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32> {
    let slice = offset
        .checked_add(4)
        .and_then(|end| bytes.get(offset..end))
        .ok_or(Error::InvalidSound("integer is truncated"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Build a synthetic compiled sound for tests (type version 4 layout).
#[doc(hidden)]
pub fn synthetic_vsnd_c(sample_rate: u16, format: u8, channels: u8, samples: &[i16]) -> Vec<u8> {
    let resource_size = 16 + 12 + 16;
    let mut bytes = vec![0u8; resource_size];
    bytes[0..4].copy_from_slice(&(resource_size as u32).to_le_bytes());
    bytes[4..6].copy_from_slice(&12u16.to_le_bytes());
    bytes[6..8].copy_from_slice(&4u16.to_le_bytes());
    bytes[8..12].copy_from_slice(&8u32.to_le_bytes());
    bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
    bytes[16..20].copy_from_slice(b"DATA");
    // DATA starts at 28; its offset field is at 20, so the relative offset is 8.
    bytes[20..24].copy_from_slice(&8u32.to_le_bytes());
    bytes[24..28].copy_from_slice(&16u32.to_le_bytes());
    bytes[28..30].copy_from_slice(&sample_rate.to_le_bytes());
    bytes[30] = format;
    bytes[31] = channels;
    let frames = samples.len() / usize::from(channels.max(1));
    bytes[36..40].copy_from_slice(&(frames as u32).to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_synthetic_stereo_pcm16() {
        let samples = [1i16, -1, 300, -300, i16::MAX, i16::MIN];
        let pcm = decode_vsnd_c(&synthetic_vsnd_c(44_100, 0, 2, &samples)).unwrap();
        assert_eq!(pcm.sample_rate, 44_100);
        assert_eq!(pcm.channels, 2);
        assert_eq!(pcm.frames(), 3);
        assert_eq!(pcm.samples, samples);
    }

    #[test]
    fn rejects_mp3_truncated_and_mismatched_audio() {
        assert!(decode_vsnd_c(&synthetic_vsnd_c(44_100, 2, 2, &[0, 0])).is_err());
        let mut short = synthetic_vsnd_c(44_100, 0, 2, &[0, 0, 0, 0]);
        short.pop();
        assert!(decode_vsnd_c(&short).is_err());
        assert!(decode_vsnd_c(&[0u8; 10]).is_err());
        let mut wrong_header = synthetic_vsnd_c(44_100, 0, 1, &[0]);
        wrong_header[4] = 11;
        assert!(decode_vsnd_c(&wrong_header).is_err());
    }
}
