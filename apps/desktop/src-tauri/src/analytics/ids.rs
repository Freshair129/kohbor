use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn uuid_v7() -> Result<String, &'static str> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "id_generation_failed")?;
    uuid_v7_at(now.as_millis().min(u64::MAX as u128) as u64)
}

pub(crate) fn uuid_v7_at(unix_ms: u64) -> Result<String, &'static str> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes[6..]).map_err(|_| "id_generation_failed")?;

    let timestamp = unix_ms.to_be_bytes();
    bytes[..6].copy_from_slice(&timestamp[2..]);
    bytes[6] = (bytes[6] & 0x0f) | 0x70;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

pub(crate) fn is_uuid_v7(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && bytes[14] == b'7'
        && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 8 | 13 | 18 | 23) || byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_v7_has_the_requested_timestamp_version_and_variant() {
        let id = uuid_v7_at(1_767_000_000_123).unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "7");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
        assert_eq!(format!("{}{}", &id[0..8], &id[9..13]), "019b6968467b");
    }

    #[test]
    fn generated_ids_are_distinct() {
        assert_ne!(uuid_v7_at(42).unwrap(), uuid_v7_at(42).unwrap());
    }
}
