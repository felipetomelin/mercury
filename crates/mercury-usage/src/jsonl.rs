//! Incremental reader for append-only JSONL files that are still being written.

use std::io::{self, BufRead, Read, Seek, SeekFrom};

/// Longest line handed to the parser; longer ones are discarded whole.
pub const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;
/// Most bytes consumed from a file in one `read_new` call; the rest is read by
/// the following calls.
const MAX_READ_BYTES: u64 = 32 * 1024 * 1024;

/// Remembers how far a JSONL file has been consumed so a file watcher can
/// re-read only what was appended. A trailing line without `\n` is held back
/// until it is complete (the agent may be mid-write), up to `max_line` bytes:
/// past that the line is dropped up to its next newline.
#[derive(Debug, Clone)]
pub struct JsonlTail {
    offset: u64,
    pending: Vec<u8>,
    skipping: bool,
    max_line: usize,
    max_read: u64,
}

impl Default for JsonlTail {
    fn default() -> Self {
        Self::with_limits(MAX_LINE_BYTES, MAX_READ_BYTES)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TailRead {
    /// Complete, non-empty lines delivered in this call.
    pub lines: usize,
    /// The file was shorter than what was already read (truncated or replaced):
    /// reading restarted from the beginning and callers must drop derived state.
    pub reset: bool,
}

impl JsonlTail {
    pub fn new() -> Self {
        Self::default()
    }

    fn with_limits(max_line: usize, max_read: u64) -> Self {
        Self {
            offset: 0,
            pending: Vec::new(),
            skipping: false,
            max_line,
            max_read,
        }
    }

    /// Bytes read so far, including a held-back partial line.
    pub fn offset(&self) -> u64 {
        self.offset
    }

    #[cfg(test)]
    fn retained_bytes(&self) -> usize {
        self.pending.len()
    }

    pub fn read_new<R: Read + Seek>(
        &mut self,
        reader: &mut R,
        mut on_line: impl FnMut(&str),
    ) -> io::Result<TailRead> {
        let len = reader.seek(SeekFrom::End(0))?;
        let mut result = TailRead::default();
        if len < self.offset {
            self.offset = 0;
            self.pending.clear();
            self.skipping = false;
            result.reset = true;
        }
        if len == self.offset {
            return Ok(result);
        }
        reader.seek(SeekFrom::Start(self.offset))?;
        let mut appended = Vec::new();
        reader.take(self.max_read).read_to_end(&mut appended)?;
        self.offset = self.offset.saturating_add(appended.len() as u64);

        let mut rest = appended.as_slice();
        loop {
            let Some(newline) = rest.iter().position(|byte| *byte == b'\n') else {
                if !self.skipping {
                    if self.pending.len() + rest.len() > self.max_line {
                        self.pending.clear();
                        self.skipping = true;
                    } else {
                        self.pending.extend_from_slice(rest);
                    }
                }
                break;
            };
            let piece = &rest[..newline];
            rest = &rest[newline + 1..];
            if std::mem::take(&mut self.skipping) {
                continue;
            }
            if self.pending.len() + piece.len() > self.max_line {
                self.pending.clear();
                continue;
            }
            self.pending.extend_from_slice(piece);
            let raw = self.pending.strip_suffix(b"\r").unwrap_or(&self.pending);
            if !raw.iter().all(u8::is_ascii_whitespace) {
                on_line(&String::from_utf8_lossy(raw));
                result.lines += 1;
            }
            self.pending.clear();
        }
        Ok(result)
    }
}

/// Most bytes a full-file scan reads from one file.
pub const MAX_SCAN_BYTES: u64 = 256 * 1024 * 1024;

/// Calls `on_line` for every line of `reader` (lossy UTF-8), skipping lines
/// over `MAX_LINE_BYTES` and stopping after `MAX_SCAN_BYTES` of input.
pub fn for_each_bounded_line<R: Read>(reader: R, mut on_line: impl FnMut(&str)) -> io::Result<()> {
    let mut reader = io::BufReader::new(reader.take(MAX_SCAN_BYTES));
    let mut buf = Vec::new();
    while let Some(complete) = read_bounded_line(&mut reader, &mut buf, MAX_LINE_BYTES)? {
        if complete {
            on_line(&String::from_utf8_lossy(&buf));
        }
    }
    Ok(())
}

/// Reads one line (without its `\n`/`\r\n`) into `buf`, never holding more than
/// `max` bytes. `Some(true)`: line in `buf`; `Some(false)`: line longer than
/// `max`, discarded; `None`: end of input.
pub fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    max: usize,
) -> io::Result<Option<bool>> {
    buf.clear();
    let mut seen_any = false;
    let mut too_long = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(seen_any.then_some(!too_long));
        }
        seen_any = true;
        let (take, found) = match available.iter().position(|byte| *byte == b'\n') {
            Some(index) => (index + 1, true),
            None => (available.len(), false),
        };
        if !too_long {
            let content = &available[..if found { take - 1 } else { take }];
            if buf.len() + content.len() > max {
                too_long = true;
                buf.clear();
            } else {
                buf.extend_from_slice(content);
            }
        }
        reader.consume(take);
        if found {
            if !too_long && buf.last() == Some(&b'\r') {
                buf.pop();
            }
            return Ok(Some(!too_long));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn read(tail: &mut JsonlTail, data: &[u8]) -> (Vec<String>, TailRead) {
        let mut lines = Vec::new();
        let result = tail
            .read_new(&mut Cursor::new(data.to_vec()), |line| {
                lines.push(line.to_string())
            })
            .unwrap();
        (lines, result)
    }

    #[test]
    fn holds_back_partial_lines_until_complete() {
        let mut tail = JsonlTail::new();
        let (lines, result) = read(&mut tail, b"{\"a\":1}\n{\"b\":");
        assert_eq!(lines, vec!["{\"a\":1}"]);
        assert_eq!(result.lines, 1);
        assert!(!result.reset);

        let (lines, _) = read(&mut tail, b"{\"a\":1}\n{\"b\":2}\r\n\n{\"c\":3}\n");
        assert_eq!(lines, vec!["{\"b\":2}", "{\"c\":3}"]);

        let (lines, result) = read(&mut tail, b"{\"a\":1}\n{\"b\":2}\r\n\n{\"c\":3}\n");
        assert!(lines.is_empty());
        assert_eq!(result, TailRead::default());
    }

    #[test]
    fn drops_oversized_line_and_keeps_following_lines() {
        let mut tail = JsonlTail::new();
        let mut data = vec![b'x'; MAX_LINE_BYTES + 1024];
        data.extend_from_slice(b"\n{\"ok\":1}\n");
        let (lines, _) = read(&mut tail, &data);
        assert_eq!(lines, vec!["{\"ok\":1}"]);
    }

    #[test]
    fn oversized_partial_line_is_not_retained_across_polls() {
        let mut tail = JsonlTail::with_limits(64, 1024);
        let mut data = vec![b'x'; 100];
        let (lines, _) = read(&mut tail, &data);
        assert!(lines.is_empty());
        assert!(tail.retained_bytes() <= 64);
        data.extend_from_slice(&[b'y'; 100]);
        read(&mut tail, &data);
        assert!(tail.retained_bytes() <= 64);
        data.extend_from_slice(b"\n{\"ok\":1}\n");
        let (lines, _) = read(&mut tail, &data);
        assert_eq!(lines, vec!["{\"ok\":1}"]);
    }

    #[test]
    fn read_budget_spreads_a_large_append_over_several_calls() {
        let mut tail = JsonlTail::with_limits(64, 8);
        let data = b"{\"a\":1}\n{\"b\":2}\n{\"c\":3}\n";
        let mut seen = Vec::new();
        for _ in 0..8 {
            let (lines, _) = read(&mut tail, data);
            seen.extend(lines);
        }
        assert_eq!(seen, vec!["{\"a\":1}", "{\"b\":2}", "{\"c\":3}"]);
    }

    #[test]
    fn bounded_line_reader_skips_oversized_lines() {
        let mut data = vec![b'x'; 100];
        data.extend_from_slice(b"\nshort\n");
        let mut reader = Cursor::new(data);
        let mut buf = Vec::new();
        assert_eq!(
            read_bounded_line(&mut reader, &mut buf, 16).unwrap(),
            Some(false)
        );
        assert_eq!(
            read_bounded_line(&mut reader, &mut buf, 16).unwrap(),
            Some(true)
        );
        assert_eq!(buf, b"short");
        assert_eq!(read_bounded_line(&mut reader, &mut buf, 16).unwrap(), None);
    }

    #[test]
    fn for_each_bounded_line_skips_oversized_lines() {
        let mut data = vec![b'x'; MAX_LINE_BYTES + 10];
        data.extend_from_slice(b"\n{\"a\":1}\r\n{\"b\":2}");
        let mut seen = Vec::new();
        for_each_bounded_line(Cursor::new(data), |line| seen.push(line.to_owned())).unwrap();
        assert_eq!(seen, vec!["{\"a\":1}", "{\"b\":2}"]);
    }

    #[test]
    fn restarts_when_file_shrinks() {
        let mut tail = JsonlTail::new();
        read(&mut tail, b"{\"a\":1}\n{\"b\":2}\n");
        let (lines, result) = read(&mut tail, b"{\"z\":9}\n");
        assert!(result.reset);
        assert_eq!(lines, vec!["{\"z\":9}"]);
        assert_eq!(tail.offset(), 8);
    }
}
