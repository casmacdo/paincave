use std::io::Read;

use flate2::read::DeflateDecoder;

const SIG_LOCAL_HEADER: u32 = 0x0403_4b50;
const SIG_CENTRAL_DIR: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;

fn is_zip_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 30 && bytes[0..4] == [0x50, 0x4b, 0x03, 0x04]
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn decompress_entry(payload: &[u8], method: u16) -> Option<Vec<u8>> {
    match method {
        0 => Some(payload.to_vec()),
        8 => {
            let mut decoder = DeflateDecoder::new(payload);
            let mut out = Vec::new();
            decoder.read_to_end(&mut out).ok()?;
            Some(out)
        }
        _ => None,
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
        if read_u32_le(bytes, i) == Some(SIG_EOCD) {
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
    let Some(total_entries) = read_u16_le(bytes, eocd + 10) else {
        return Vec::new();
    };
    let Some(cd_size) = read_u32_le(bytes, eocd + 12) else {
        return Vec::new();
    };
    let Some(cd_offset) = read_u32_le(bytes, eocd + 16) else {
        return Vec::new();
    };
    let cd_offset = cd_offset as usize;
    let cd_size = cd_size as usize;
    if cd_offset >= bytes.len() || cd_offset.saturating_add(cd_size) > bytes.len() {
        return Vec::new();
    }

    let mut entries = Vec::new();
    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        if cursor + 46 > cd_offset + cd_size {
            break;
        }
        if read_u32_le(bytes, cursor) != Some(SIG_CENTRAL_DIR) {
            break;
        }
        let method = read_u16_le(bytes, cursor + 10).unwrap_or(0);
        let comp_size = read_u32_le(bytes, cursor + 20).unwrap_or(0) as usize;
        let name_len = usize::from(read_u16_le(bytes, cursor + 28).unwrap_or(0));
        let extra_len = usize::from(read_u16_le(bytes, cursor + 30).unwrap_or(0));
        let comment_len = usize::from(read_u16_le(bytes, cursor + 32).unwrap_or(0));
        let local_header_offset = read_u32_le(bytes, cursor + 42).unwrap_or(0) as usize;
        let name_start = cursor + 46;
        if name_start + name_len > bytes.len() {
            break;
        }
        let file_name =
            String::from_utf8_lossy(&bytes[name_start..name_start + name_len]).into_owned();
        if !file_name.ends_with('/') && comp_size > 0 {
            entries.push(ZipEntryRef {
                file_name,
                method,
                comp_size,
                local_header_offset,
            });
        }
        cursor = name_start + name_len + extra_len + comment_len;
    }
    entries
}

/// Extracts a `.fit` payload from a ZIP archive (handling both standard and Garmin bit-3
/// streaming data-descriptor ZIPs), returning the input unchanged if not a ZIP.
pub fn unwrap_fit_zip_bytes(bytes: &[u8]) -> Vec<u8> {
    if !is_zip_bytes(bytes) {
        return bytes.to_vec();
    }

    let cd_entries = read_central_directory_entries(bytes);
    if !cd_entries.is_empty() {
        let chosen = cd_entries
            .iter()
            .find(|e| e.file_name.to_ascii_lowercase().ends_with(".fit"))
            .unwrap_or(&cd_entries[0]);
        if chosen.local_header_offset + 30 <= bytes.len()
            && read_u32_le(bytes, chosen.local_header_offset) == Some(SIG_LOCAL_HEADER)
        {
            let local_name_len =
                usize::from(read_u16_le(bytes, chosen.local_header_offset + 26).unwrap_or(0));
            let local_extra_len =
                usize::from(read_u16_le(bytes, chosen.local_header_offset + 28).unwrap_or(0));
            let data_start = chosen.local_header_offset + 30 + local_name_len + local_extra_len;
            if data_start.saturating_add(chosen.comp_size) <= bytes.len() {
                let payload = &bytes[data_start..data_start + chosen.comp_size];
                if let Some(extracted) = decompress_entry(payload, chosen.method)
                    && extracted.len() >= 14
                {
                    return extracted;
                }
            }
        }
    }

    let mut offset = 0usize;
    while offset + 30 <= bytes.len() {
        if read_u32_le(bytes, offset) != Some(SIG_LOCAL_HEADER) {
            break;
        }
        let method = read_u16_le(bytes, offset + 8).unwrap_or(0);
        let comp_size = read_u32_le(bytes, offset + 18).unwrap_or(0) as usize;
        let name_len = usize::from(read_u16_le(bytes, offset + 26).unwrap_or(0));
        let extra_len = usize::from(read_u16_le(bytes, offset + 28).unwrap_or(0));
        let name_start = offset + 30;
        let data_start = name_start + name_len + extra_len;
        if name_start + name_len > bytes.len() {
            break;
        }
        let file_name =
            String::from_utf8_lossy(&bytes[name_start..name_start + name_len]).to_ascii_lowercase();
        if comp_size > 0 && data_start.saturating_add(comp_size) <= bytes.len() {
            let payload = &bytes[data_start..data_start + comp_size];
            if (file_name.ends_with(".fit") || offset == 0)
                && let Some(extracted) = decompress_entry(payload, method)
                && extracted.len() >= 14
            {
                return extracted;
            }
            offset = data_start + comp_size;
        } else {
            break;
        }
    }

    bytes.to_vec()
}
