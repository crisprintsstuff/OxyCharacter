//! Read-only header probe for Character Creator native import research.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

use crate::{IoError, Result};

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct HeaderProbe {
    pub extension: &'static str,
    pub size_bytes: u64,
    pub header_hex: String,
    /// Identifies only a standard container signature at the start of the file.
    pub outer_signature: &'static str,
}

pub fn inspect(path: &Path) -> Result<HeaderProbe> {
    let extension = path.extension().and_then(|ext| ext.to_str());
    let extension = match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("ccavatar") => "ccAvatar",
        Some("ccproject") => "ccProject",
        _ => {
            return Err(IoError::Invalid(
                "Expected a .ccAvatar or .ccProject file".into(),
            ))
        }
    };
    let metadata = path.metadata()?;
    if !metadata.is_file() {
        return Err(IoError::Invalid("Expected a regular file".into()));
    }
    let mut header = Vec::new();
    File::open(path)?.take(64).read_to_end(&mut header)?;
    let outer_signature = match header.as_slice() {
        [] => "empty",
        [b'P', b'K', 3, 4, ..] | [b'P', b'K', 5, 6, ..] => "zip",
        [0x1f, 0x8b, 8, ..] => "gzip",
        [0x28, 0xb5, 0x2f, 0xfd, ..] => "zstd",
        _ => "unknown",
    };
    let mut header_hex = String::with_capacity(header.len() * 2);
    for byte in header {
        write!(&mut header_hex, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(HeaderProbe {
        extension,
        size_bytes: metadata.len(),
        header_hex,
        outer_signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_only_a_bounded_header_and_recognizes_public_signatures() {
        let path =
            std::env::temp_dir().join(format!("oxy-cc-probe-{}.CCAvatar", std::process::id()));
        let bytes = [b"PK\x03\x04".as_slice(), &[0xff; 150]].concat();
        std::fs::write(&path, &bytes).unwrap();
        let info = inspect(&path).unwrap();
        assert_eq!(info.extension, "ccAvatar");
        assert_eq!(info.outer_signature, "zip");
        assert_eq!(info.size_bytes, 154);
        assert_eq!(info.header_hex.len(), 128);
        assert!(info.header_hex.starts_with("504b0304"));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);

        std::fs::write(&path, [1, 2, 3]).unwrap();
        let info = inspect(&path).unwrap();
        assert_eq!(info.outer_signature, "unknown");
        assert_eq!(info.header_hex, "010203");
        std::fs::remove_file(path).unwrap();
    }
}
