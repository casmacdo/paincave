use std::io::Read;

use flate2::read::DeflateDecoder;

const SIG_LOCAL_HEADER: u32 = 0x0403_4b50;
const SIG_CENTRAL_DIR: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;

pub const MAX_ZIP_ENTRIES: usize = 256;
pub const MAX_FIT_UNCOMPRESSED_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ZIP_COMPRESSION_RATIO: usize = 100;
// Constant-power indoor FITs compress extremely well; only apply the ratio check to larger outputs.
const MIN_RATIO_CHECK_BYTES: usize = 512 * 1024;

fn is_zip_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 30 && bytes[0..4] == [0x50, 0x4b, 0x03, 0x04]
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    let slice = bytes.get(off..end)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    let slice = bytes.get(off..end)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn decompress_entry(payload: &[u8], method: u16) -> Result<Vec<u8>, String> {
    match method {
        0 => {
            if payload.len() > MAX_FIT_UNCOMPRESSED_BYTES {
                return Err("FIT ZIP entry exceeds maximum uncompressed size".to_string());
            }
            Ok(payload.to_vec())
        }
        8 => {
            let cap = (MAX_FIT_UNCOMPRESSED_BYTES as u64) + 1;
            let mut decoder = DeflateDecoder::new(payload).take(cap);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|_| "Failed to inflate FIT ZIP entry".to_string())?;
            if out.len() > MAX_FIT_UNCOMPRESSED_BYTES {
                return Err("FIT ZIP entry exceeds 16 MiB decompressed limit".to_string());
            }
            if out.len() > MIN_RATIO_CHECK_BYTES
                && out.len() > payload.len().saturating_mul(MAX_ZIP_COMPRESSION_RATIO)
            {
                return Err("FIT ZIP entry compression ratio exceeds safety limit".to_string());
            }
            Ok(out)
        }
        _ => Err(format!("Unsupported ZIP compression method {method}")),
    }
}

struct ZipEntryRef {
    file_name: String,
    method: u16,
    comp_size: usize,
    local_header_offset: usize,
}

fn find_eocd(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let min_offset = bytes.len().saturating_sub(22 + 65_535);
    let mut i = bytes.len() - 22;
    loop {
        if read_u32_le(bytes, i) == Some(SIG_EOCD)
            && let Some(comment_len) = i.checked_add(20).and_then(|o| read_u16_le(bytes, o))
            && i.checked_add(22)
                .and_then(|o| o.checked_add(usize::from(comment_len)))
                == Some(bytes.len())
        {
            return Some(i);
        }
        if i <= min_offset {
            break;
        }
        i -= 1;
    }
    None
}

fn read_central_directory_entries(bytes: &[u8]) -> Vec<ZipEntryRef> {
    let Some(eocd) = find_eocd(bytes) else {
        return Vec::new();
    };
    let Some(total_entries) = eocd.checked_add(10).and_then(|o| read_u16_le(bytes, o)) else {
        return Vec::new();
    };
    let Some(cd_size) = eocd.checked_add(12).and_then(|o| read_u32_le(bytes, o)) else {
        return Vec::new();
    };
    let Some(cd_offset) = eocd.checked_add(16).and_then(|o| read_u32_le(bytes, o)) else {
        return Vec::new();
    };
    let cd_offset = cd_offset as usize;
    let cd_size = cd_size as usize;
    let Some(cd_end) = cd_offset.checked_add(cd_size) else {
        return Vec::new();
    };
    if cd_offset >= bytes.len() || cd_end > bytes.len() {
        return Vec::new();
    }

    let mut entries = Vec::new();
    let mut cursor = cd_offset;
    for _ in 0..usize::from(total_entries).min(MAX_ZIP_ENTRIES) {
        let Some(entry_hdr_end) = cursor.checked_add(46) else {
            break;
        };
        if entry_hdr_end > cd_end {
            break;
        }
        if read_u32_le(bytes, cursor) != Some(SIG_CENTRAL_DIR) {
            break;
        }
        let method = cursor
            .checked_add(10)
            .and_then(|o| read_u16_le(bytes, o))
            .unwrap_or(0);
        let comp_size = cursor
            .checked_add(20)
            .and_then(|o| read_u32_le(bytes, o))
            .unwrap_or(0) as usize;
        let name_len = usize::from(
            cursor
                .checked_add(28)
                .and_then(|o| read_u16_le(bytes, o))
                .unwrap_or(0),
        );
        let extra_len = usize::from(
            cursor
                .checked_add(30)
                .and_then(|o| read_u16_le(bytes, o))
                .unwrap_or(0),
        );
        let comment_len = usize::from(
            cursor
                .checked_add(32)
                .and_then(|o| read_u16_le(bytes, o))
                .unwrap_or(0),
        );
        let local_header_offset = cursor
            .checked_add(42)
            .and_then(|o| read_u32_le(bytes, o))
            .unwrap_or(0) as usize;
        let name_start = entry_hdr_end;
        let Some(name_end) = name_start.checked_add(name_len) else {
            break;
        };
        if name_end > cd_end {
            break;
        }
        let file_name = String::from_utf8_lossy(&bytes[name_start..name_end]).into_owned();
        if !file_name.ends_with('/') && comp_size > 0 {
            entries.push(ZipEntryRef {
                file_name,
                method,
                comp_size,
                local_header_offset,
            });
        }
        let Some(next_cursor) = name_end
            .checked_add(extra_len)
            .and_then(|n| n.checked_add(comment_len))
        else {
            break;
        };
        if next_cursor > cd_end {
            break;
        }
        cursor = next_cursor;
    }
    entries
}

fn is_macos_metadata_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("__macosx/")
        || lower.contains("/__macosx/")
        || lower
            .rsplit('/')
            .next()
            .is_some_and(|base| base.starts_with("._"))
}

fn is_valid_fit_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 14 && &bytes[8..12] == b".FIT"
}

/// Strictly unwraps a ZIP archive containing a `.fit` payload, rejecting oversized or
/// high-ratio ZIP bombs with an error. Returns raw bytes unchanged when not a ZIP archive.
pub fn unwrap_fit_zip_bytes_checked(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if !is_zip_bytes(bytes) {
        if bytes.len() > MAX_FIT_UNCOMPRESSED_BYTES {
            return Err("FIT payload exceeds 16 MiB limit".to_string());
        }
        return Ok(bytes.to_vec());
    }

    let cd_entries = read_central_directory_entries(bytes);
    if !cd_entries.is_empty() {
        let mut ordered: Vec<&ZipEntryRef> = cd_entries
            .iter()
            .filter(|e| {
                !is_macos_metadata_entry(&e.file_name)
                    && e.file_name.to_ascii_lowercase().ends_with(".fit")
            })
            .collect();
        ordered.extend(cd_entries.iter().filter(|e| {
            !is_macos_metadata_entry(&e.file_name)
                && !e.file_name.to_ascii_lowercase().ends_with(".fit")
        }));
        let mut fallback_payload: Option<Vec<u8>> = None;
        for chosen in ordered {
            if let Some(hdr_end) = chosen.local_header_offset.checked_add(30)
                && hdr_end <= bytes.len()
                && read_u32_le(bytes, chosen.local_header_offset) == Some(SIG_LOCAL_HEADER)
            {
                let local_name_len = usize::from(
                    chosen
                        .local_header_offset
                        .checked_add(26)
                        .and_then(|o| read_u16_le(bytes, o))
                        .unwrap_or(0),
                );
                let local_extra_len = usize::from(
                    chosen
                        .local_header_offset
                        .checked_add(28)
                        .and_then(|o| read_u16_le(bytes, o))
                        .unwrap_or(0),
                );
                if let Some(data_start) = hdr_end
                    .checked_add(local_name_len)
                    .and_then(|n| n.checked_add(local_extra_len))
                    && let Some(data_end) = data_start.checked_add(chosen.comp_size)
                    && data_end <= bytes.len()
                {
                    let payload = &bytes[data_start..data_end];
                    let extracted = decompress_entry(payload, chosen.method)?;
                    if is_valid_fit_magic(&extracted) {
                        return Ok(extracted);
                    }
                    if extracted.len() >= 14 && fallback_payload.is_none() {
                        fallback_payload = Some(extracted);
                    }
                }
            }
        }
        if let Some(payload) = fallback_payload {
            return Ok(payload);
        }
    }

    let mut offset = 0usize;
    let mut visited = 0usize;
    let mut first_fit_entry: Option<(u16, usize, usize)> = None;
    let mut first_entry: Option<(u16, usize, usize)> = None;
    while let Some(name_start) = offset.checked_add(30)
        && name_start <= bytes.len()
        && visited < MAX_ZIP_ENTRIES
    {
        visited += 1;
        if read_u32_le(bytes, offset) != Some(SIG_LOCAL_HEADER) {
            break;
        }
        let flags = offset
            .checked_add(6)
            .and_then(|o| read_u16_le(bytes, o))
            .unwrap_or(0);
        let method = offset
            .checked_add(8)
            .and_then(|o| read_u16_le(bytes, o))
            .unwrap_or(0);
        let comp_size = offset
            .checked_add(18)
            .and_then(|o| read_u32_le(bytes, o))
            .unwrap_or(0) as usize;
        let name_len = usize::from(
            offset
                .checked_add(26)
                .and_then(|o| read_u16_le(bytes, o))
                .unwrap_or(0),
        );
        let extra_len = usize::from(
            offset
                .checked_add(28)
                .and_then(|o| read_u16_le(bytes, o))
                .unwrap_or(0),
        );
        let Some(name_end) = name_start.checked_add(name_len) else {
            break;
        };
        let Some(data_start) = name_end.checked_add(extra_len) else {
            break;
        };
        if name_end > bytes.len() || data_start > bytes.len() {
            break;
        }
        let raw_name = String::from_utf8_lossy(&bytes[name_start..name_end]);
        let file_name = raw_name.to_ascii_lowercase();
        if comp_size == 0 && (flags & 0x0008) == 0 {
            offset = data_start;
            continue;
        }
        if comp_size > 0
            && let Some(data_end) = data_start.checked_add(comp_size)
            && data_end <= bytes.len()
        {
            if !is_macos_metadata_entry(&raw_name) {
                let payload = &bytes[data_start..data_end];
                if file_name.ends_with(".fit") {
                    let extracted = decompress_entry(payload, method)?;
                    if is_valid_fit_magic(&extracted) {
                        return Ok(extracted);
                    }
                    if extracted.len() >= 14 && first_fit_entry.is_none() {
                        first_fit_entry = Some((method, data_start, data_end));
                    }
                } else if first_entry.is_none() {
                    first_entry = Some((method, data_start, data_end));
                }
            }
            offset = data_end;
        } else {
            break;
        }
    }

    if let Some((method, data_start, data_end)) = first_fit_entry.or(first_entry) {
        let extracted = decompress_entry(&bytes[data_start..data_end], method)?;
        if extracted.len() >= 14 {
            return Ok(extracted);
        }
    }

    Err("ZIP archive did not contain a valid FIT payload".to_string())
}

/// Extracts a `.fit` payload from a ZIP archive (handling both standard and Garmin bit-3
/// streaming data-descriptor ZIPs) under strict ZIP-bomb bounds, falling back to `bytes` when
/// decoding fails on non-archive payloads.
pub fn unwrap_fit_zip_bytes(bytes: &[u8]) -> Vec<u8> {
    if !is_zip_bytes(bytes) {
        if bytes.len() > MAX_FIT_UNCOMPRESSED_BYTES {
            return Vec::new();
        }
        return bytes.to_vec();
    }
    unwrap_fit_zip_bytes_checked(bytes).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::DeflateEncoder};
    use std::io::Write;

    #[test]
    fn rejects_zip_decompression_bomb() -> Result<(), Box<dyn std::error::Error>> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        let zeros = vec![0u8; 2 * 1024 * 1024];
        encoder.write_all(&zeros)?;
        let deflated = encoder.finish()?;
        assert!(deflated.len() < 8 * 1024);

        let name = b"bomb.fit";
        let mut zip = Vec::new();
        zip.extend_from_slice(&SIG_LOCAL_HEADER.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(deflated.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(zeros.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name);
        zip.extend_from_slice(&deflated);

        match unwrap_fit_zip_bytes_checked(&zip) {
            Ok(_) => panic!("ratio bomb must be rejected"),
            Err(err) => assert!(err.contains("ratio") || err.contains("limit")),
        }
        Ok(())
    }

    fn stored_zip(entries: &[(&str, &[u8])], eocd_comment: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in entries {
            let offset = out.len() as u32;
            out.extend_from_slice(&SIG_LOCAL_HEADER.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            cd.extend_from_slice(&SIG_CENTRAL_DIR.to_le_bytes());
            cd.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0u8; 12]);
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        let cd_size = cd.len() as u32;
        out.extend_from_slice(&cd);
        out.extend_from_slice(&SIG_EOCD.to_le_bytes());
        out.extend_from_slice(&[0u8; 4]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&(eocd_comment.len() as u16).to_le_bytes());
        out.extend_from_slice(eocd_comment);
        out
    }

    #[test]
    fn eocd_comment_length_must_match_trailing_bytes() {
        let fit = vec![7u8; 32];
        let ok = stored_zip(&[("a.fit", &fit)], b"hi");
        assert!(find_eocd(&ok).is_some());
        assert_eq!(unwrap_fit_zip_bytes_checked(&ok).as_deref(), Ok(&fit[..]));

        let mut trailing = ok.clone();
        trailing.extend_from_slice(b"junk");
        assert!(find_eocd(&trailing).is_none());

        // A fake EOCD signature embedded in a comment must not be accepted.
        let fake = stored_zip(&[("a.fit", &fit)], &stored_zip(&[], b"abcd")[..22]);
        let real = find_eocd(&fake);
        assert_eq!(real, Some(fake.len() - 22 - 22));
    }

    #[test]
    fn local_header_fallback_prefers_fit_over_first_entry() {
        let fit = vec![9u8; 40];
        let mut zip = stored_zip(&[("notes.txt", &[1u8; 40]), ("ride.FIT", &fit)], b"");
        // Corrupt the EOCD signature so only the local-header scan can succeed.
        let eocd = find_eocd(&zip).unwrap_or(0);
        zip[eocd] = 0;
        assert_eq!(unwrap_fit_zip_bytes_checked(&zip).as_deref(), Ok(&fit[..]));
    }

    #[test]
    fn highly_compressible_fit_below_ratio_floor_is_accepted()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
        let data = vec![0u8; 400 * 1024];
        encoder.write_all(&data)?;
        let deflated = encoder.finish()?;
        assert_eq!(
            decompress_entry(&deflated, 8).map(|v| v.len()),
            Ok(data.len())
        );
        Ok(())
    }
}
