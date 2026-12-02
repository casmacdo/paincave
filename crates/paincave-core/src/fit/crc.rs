const CRC_TABLE: [u16; 16] = [
    0x0000, 0xcc01, 0xd801, 0x1400, 0xf001, 0x3c00, 0x2800, 0xe401, 0xa001, 0x6c00, 0x7800, 0xb401,
    0x5000, 0x9c01, 0x8801, 0x4400,
];

/// Computes the 16-bit FIT CRC over `bytes[start..end]`.
pub fn compute_fit_crc16(bytes: &[u8], start: usize, end: usize) -> u16 {
    let start = start.min(bytes.len());
    let end = end.min(bytes.len());
    if start >= end {
        return 0;
    }
    let mut crc: u16 = 0;
    for &byte in &bytes[start..end] {
        let mut tmp = CRC_TABLE[usize::from(crc & 0x0f)];
        crc = (crc >> 4) & 0x0fff;
        crc ^= tmp ^ CRC_TABLE[usize::from(byte & 0x0f)];

        tmp = CRC_TABLE[usize::from(crc & 0x0f)];
        crc = (crc >> 4) & 0x0fff;
        crc ^= tmp ^ CRC_TABLE[usize::from((byte >> 4) & 0x0f)];
    }
    crc
}
