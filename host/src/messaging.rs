//! Native messaging framing: a 32-bit length in native byte order, then JSON.
use std::io::{self, Read, Write};

use serde_json::Value;

/// Browsers send at most 4 GB; no passkey request comes near this.
const MAX_INCOMING: usize = 1024 * 1024;

/// Reads one message. `None` means the browser closed the connection.
pub fn read_message(reader: &mut impl Read) -> io::Result<Option<Value>> {
    let mut length = [0u8; 4];
    match reader.read_exact(&mut length) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let length = u32::from_ne_bytes(length) as usize;
    if length > MAX_INCOMING {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message is too large",
        ));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

pub fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message)?;
    let length = u32::try_from(body.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "message is too large"))?;
    writer.write_all(&length.to_ne_bytes())?;
    writer.write_all(&body)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip() {
        let mut buffer = Vec::new();
        write_message(&mut buffer, &json!({"type": "ping"})).unwrap();
        let mut reader = buffer.as_slice();
        assert_eq!(
            read_message(&mut reader).unwrap(),
            Some(json!({"type": "ping"}))
        );
        assert_eq!(read_message(&mut reader).unwrap(), None);
    }

    #[test]
    fn refuses_oversized_and_malformed_messages() {
        let huge = (MAX_INCOMING as u32 + 1).to_ne_bytes();
        assert!(read_message(&mut huge.as_slice()).is_err());

        let mut bad = 3u32.to_ne_bytes().to_vec();
        bad.extend_from_slice(b"{x}");
        assert!(read_message(&mut bad.as_slice()).is_err());
    }
}
