//! Pure-Rust RFC-7578 `multipart/form-data` parser and serializer.
//!
//! Shared across both Cloudflare Workers (`wasm32`) and native `rusqlite` tests
//! so incoming uploads (`POST /api/rides`, `POST /api/routes/gpx`) and outbound
//! Strava uploads (`POST /api/v3/uploads`) execute identical byte logic.

const MAX_MULTIPART_PARTS: usize = 32;
const MAX_PART_HEADER_BYTES: usize = 16 * 1024;
const MAX_BOUNDARY_LEN: usize = 70;

/// A decoded field or file part from a `multipart/form-data` request body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultipartPart {
    /// Form field `name` attribute.
    pub name: String,
    /// Optional uploaded `filename` attribute.
    pub filename: Option<String>,
    /// Optional `Content-Type` header of this part.
    pub content_type: Option<String>,
    /// Raw payload bytes of this part.
    pub data: Vec<u8>,
}

fn is_valid_boundary(boundary: &str) -> bool {
    let len = boundary.len();
    if len == 0 || len > MAX_BOUNDARY_LEN {
        return false;
    }
    if boundary.starts_with(' ') || boundary.ends_with(' ') {
        return false;
    }
    boundary.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Extract the `boundary=...` parameter from a `Content-Type: multipart/form-data` header.
pub fn extract_boundary(content_type: &str) -> Option<String> {
    let lower = content_type.to_ascii_lowercase();
    if !lower.contains("multipart/form-data") {
        return None;
    }
    for segment in split_header_params(content_type) {
        let trimmed = segment.trim();
        if let Some((key, raw_val)) = trimmed.split_once('=')
            && key.trim().eq_ignore_ascii_case("boundary")
        {
            let unquoted = raw_val.trim().trim_matches('"');
            if is_valid_boundary(unquoted) {
                return Some(unquoted.to_owned());
            }
            return None;
        }
    }
    None
}

/// Parse a `multipart/form-data` body given the request's `Content-Type` header.
pub fn parse_multipart(content_type: &str, body: &[u8]) -> Result<Vec<MultipartPart>, String> {
    let boundary = extract_boundary(content_type)
        .ok_or_else(|| "Missing or invalid multipart boundary".to_owned())?;
    let delimiter = format!("--{boundary}").into_bytes();
    let lps = build_kmp_lps(&delimiter);
    let mut parts = Vec::new();

    let mut pos = kmp_find(body, &delimiter, &lps)
        .ok_or_else(|| "Invalid multipart body: boundary not found".to_owned())?;
    pos += delimiter.len();

    let mut saw_closing_delim = false;
    while pos < body.len() {
        if body[pos..].starts_with(b"--") {
            saw_closing_delim = true;
            break;
        }
        if parts.len() >= MAX_MULTIPART_PARTS {
            return Err(format!(
                "Multipart body exceeds maximum part count ({MAX_MULTIPART_PARTS})"
            ));
        }
        if body[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else if body[pos..].starts_with(b"\n") {
            pos += 1;
        } else {
            return Err("Malformed multipart boundary line ending".to_owned());
        }

        let header_search_end = (pos + MAX_PART_HEADER_BYTES + 4).min(body.len());
        let (header_end, sep_len) =
            find_header_end(&body[pos..header_search_end]).ok_or_else(|| {
                "Malformed multipart part: missing header terminator or headers exceed size limit"
                    .to_owned()
            })?;
        if header_end > MAX_PART_HEADER_BYTES {
            return Err("Malformed multipart part: headers exceed size limit".to_owned());
        }
        let header_bytes = &body[pos..pos + header_end];
        let header_text = String::from_utf8_lossy(header_bytes);
        pos += header_end + sep_len;

        let next_delim = find_next_boundary(&body[pos..], &delimiter, &lps)
            .ok_or_else(|| "Malformed multipart part: missing closing boundary".to_owned())?;
        let data = trim_trailing_line_break(&body[pos..pos + next_delim.content_end]).to_vec();
        pos += next_delim.next_after_delim;

        let (name, filename, part_ct) = parse_part_headers(&header_text)?;
        parts.push(MultipartPart {
            name,
            filename,
            content_type: part_ct,
            data,
        });
    }

    if !saw_closing_delim {
        return Err("Malformed multipart body: missing closing delimiter".to_owned());
    }

    Ok(parts)
}

struct NextBoundary {
    content_end: usize,
    next_after_delim: usize,
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < buf.len() {
        if buf[i..].starts_with(b"\r\n\r\n") {
            return Some((i, 4));
        }
        if buf[i..].starts_with(b"\n\n") {
            return Some((i, 2));
        }
        i += 1;
    }
    None
}

fn build_kmp_lps(needle: &[u8]) -> Vec<usize> {
    let mut lps = vec![0usize; needle.len()];
    let mut len = 0usize;
    let mut i = 1usize;
    while i < needle.len() {
        if needle[i] == needle[len] {
            len += 1;
            lps[i] = len;
            i += 1;
        } else if len != 0 {
            len = lps[len - 1];
        } else {
            lps[i] = 0;
            i += 1;
        }
    }
    lps
}

fn kmp_find(haystack: &[u8], needle: &[u8], lps: &[usize]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    let mut i = 0usize;
    let mut j = 0usize;
    while i < haystack.len() {
        if haystack[i] == needle[j] {
            i += 1;
            j += 1;
            if j == needle.len() {
                return Some(i - j);
            }
        } else if j != 0 {
            j = lps[j - 1];
        } else {
            i += 1;
        }
    }
    None
}

fn find_next_boundary(rest: &[u8], delimiter: &[u8], lps: &[usize]) -> Option<NextBoundary> {
    let mut search_from = 0;
    while let Some(rel) = kmp_find(&rest[search_from..], delimiter, lps) {
        let idx = search_from + rel;
        let at_line_start =
            idx == 0 || rest[..idx].ends_with(b"\r\n") || rest[..idx].ends_with(b"\n");
        let after = idx + delimiter.len();
        let followed_by_eol_or_end = after >= rest.len()
            || rest[after..].starts_with(b"\r\n")
            || rest[after..].starts_with(b"\n")
            || rest[after..].starts_with(b"--");
        if at_line_start && followed_by_eol_or_end {
            return Some(NextBoundary {
                content_end: idx,
                next_after_delim: after,
            });
        }
        search_from = idx + 1;
    }
    None
}

fn split_header_params(input: &str) -> Vec<&str> {
    let mut params = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == ';' && !in_quotes {
            params.push(&input[start..idx]);
            start = idx + 1;
        }
    }
    params.push(&input[start..]);
    params
}

fn unquote_param_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        trimmed.to_owned()
    }
}

fn trim_trailing_line_break(bytes: &[u8]) -> &[u8] {
    if let Some(stripped) = bytes.strip_suffix(b"\r\n") {
        stripped
    } else if let Some(stripped) = bytes.strip_suffix(b"\n") {
        stripped
    } else {
        bytes
    }
}

fn parse_part_headers(
    header_text: &str,
) -> Result<(String, Option<String>, Option<String>), String> {
    let mut name: Option<String> = None;
    let mut filename: Option<String> = None;
    let mut content_type: Option<String> = None;

    for raw_line in header_text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let Some((hdr_name, hdr_val)) = line.split_once(':') else {
            continue;
        };
        let hdr_name_lc = hdr_name.trim().to_ascii_lowercase();
        let hdr_val = hdr_val.trim();
        if hdr_name_lc == "content-disposition" {
            for param in split_header_params(hdr_val) {
                let p = param.trim();
                if let Some((k, v)) = p.split_once('=') {
                    let k_lc = k.trim().to_ascii_lowercase();
                    let v_clean = unquote_param_value(v);
                    if k_lc == "name" {
                        name = Some(v_clean);
                    } else if k_lc == "filename" {
                        filename = Some(v_clean);
                    }
                }
            }
        } else if hdr_name_lc == "content-type" && !hdr_val.is_empty() {
            content_type = Some(hdr_val.to_owned());
        }
    }

    let field_name = name
        .filter(|n| !n.is_empty())
        .ok_or_else(|| "Multipart part missing Content-Disposition name".to_owned())?;
    Ok((field_name, filename, content_type))
}

/// Builder for outgoing `multipart/form-data` payloads (e.g., Strava FIT upload).
#[derive(Debug, Clone)]
pub struct MultipartBuilder {
    boundary: String,
    body: Vec<u8>,
}

impl MultipartBuilder {
    /// Construct a new builder with a random boundary token.
    pub fn new() -> Self {
        let rand_hex = paincave_core::crypto::generate_secure_token_hex(12);
        Self {
            boundary: format!("----paincaveBoundary{rand_hex}"),
            body: Vec::new(),
        }
    }

    /// Append a UTF-8 form field.
    pub fn text(mut self, name: &str, value: &str) -> Self {
        let safe_name = name.replace(['"', '\r', '\n'], "");
        self.body.extend_from_slice(
            format!(
                "--{}\r\nContent-Disposition: form-data; name=\"{safe_name}\"\r\n\r\n",
                self.boundary
            )
            .as_bytes(),
        );
        self.body.extend_from_slice(value.as_bytes());
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Append a binary file upload field.
    pub fn file(mut self, name: &str, filename: &str, content_type: &str, bytes: &[u8]) -> Self {
        let safe_name = name.replace(['"', '\r', '\n'], "");
        let safe_file = filename.replace(['"', '\r', '\n'], "");
        let safe_content_type = content_type.replace(['\r', '\n'], "");
        self.body.extend_from_slice(
            format!(
                "--{}\r\nContent-Disposition: form-data; name=\"{safe_name}\"; filename=\"{safe_file}\"\r\nContent-Type: {safe_content_type}\r\n\r\n",
                self.boundary
            )
            .as_bytes(),
        );
        self.body.extend_from_slice(bytes);
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Finalize the multipart payload and return `(Content-Type, body_bytes)`.
    pub fn finish(mut self) -> (String, Vec<u8>) {
        self.body
            .extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        let content_type = format!("multipart/form-data; boundary={}", self.boundary);
        (content_type, self.body)
    }
}

impl Default for MultipartBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_roundtrip_preserves_text_and_binary_parts() {
        let fit_bytes = vec![14_u8, 0x20, 0x00, 0x01, b'.', b'F', b'I', b'T', 0xFF, 0x00];
        let (ct, body) = MultipartBuilder::new()
            .text("data_type", "fit")
            .text("sport_type", "VirtualRide")
            .file("file", "ride.fit", "application/vnd.ant.fit", &fit_bytes)
            .finish();

        let parts = match parse_multipart(&ct, &body) {
            Ok(p) => p,
            Err(e) => panic!("expected valid multipart: {e}"),
        };
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].name, "data_type");
        assert_eq!(parts[0].data, b"fit");
        assert_eq!(parts[1].name, "sport_type");
        assert_eq!(parts[1].data, b"VirtualRide");
        assert_eq!(parts[2].name, "file");
        assert_eq!(parts[2].filename.as_deref(), Some("ride.fit"));
        assert_eq!(parts[2].data, fit_bytes);
    }

    #[test]
    fn multipart_file_strips_crlf_from_content_type() {
        let (_ct, body) = MultipartBuilder::new()
            .file(
                "file",
                "ride.fit",
                "application/vnd.ant.fit\r\nX-Injected: yes",
                &[1, 2, 3],
            )
            .finish();
        let body_text = String::from_utf8_lossy(&body);
        assert!(
            body_text.contains("Content-Type: application/vnd.ant.fitX-Injected: yes"),
            "{body_text}"
        );
        assert!(!body_text.contains("application/vnd.ant.fit\r\nX-Injected"));
    }
}
