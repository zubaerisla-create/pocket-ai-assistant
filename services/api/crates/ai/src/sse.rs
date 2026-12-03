//! Reads server-sent events. Works on bytes, so a letter cut in half between
//! two network packets is not damaged.

use crate::ProviderError;

const MAX_EVENT_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
    data: Vec<u8>,
}

impl Decoder {
    /// Returns the data part of every event that is now complete.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, ProviderError> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = self.buffer.drain(..=end).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if line.is_empty() {
                if !self.data.is_empty() {
                    let data = std::mem::take(&mut self.data);
                    events.push(String::from_utf8(data).map_err(|_| ProviderError::Protocol)?);
                }
            } else if let Some(rest) = line.strip_prefix(b"data:") {
                if !self.data.is_empty() {
                    self.data.push(b'\n');
                }
                self.data
                    .extend_from_slice(rest.strip_prefix(b" ").unwrap_or(rest));
            }
        }
        if self.buffer.len() + self.data.len() > MAX_EVENT_BYTES {
            return Err(ProviderError::Protocol);
        }
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_any_packet_size() {
        let text = "event: x\r\ndata: আমি\r\n\r\n: note\ndata: a\ndata: b\n\n";
        for size in 1..text.len() {
            let mut decoder = Decoder::default();
            let events: Vec<String> = text
                .as_bytes()
                .chunks(size)
                .flat_map(|chunk| decoder.push(chunk).unwrap())
                .collect();
            assert_eq!(events, ["আমি", "a\nb"], "packet size {size}");
        }
    }

    #[test]
    fn refuses_endless_events() {
        let mut decoder = Decoder::default();
        assert!(decoder.push(&vec![b'a'; MAX_EVENT_BYTES + 1]).is_err());
    }
}
