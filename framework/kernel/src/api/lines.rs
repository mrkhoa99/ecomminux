//! The lines of a file, however it arrives.

use std::collections::VecDeque;

use super::Line;

const LARGEST_LINE: usize = 1024 * 1024;

/// How many lines are read before they run.
const LINES_AT_ONCE: usize = 100;
const BYTES_AT_ONCE: usize = 1024 * 1024;

/// Makes lines out of bytes.
#[derive(Debug, Default)]
pub struct Split {
    /// The line that is not complete yet.
    line: Vec<u8>,
    too_large: bool,
    /// How many lines there were before it.
    number: u32,
    ready: VecDeque<Line>,
    ready_bytes: usize,
}

impl Split {
    pub fn add(&mut self, mut bytes: &[u8]) {
        while let Some(end) = bytes.iter().position(|byte| *byte == b'\n') {
            self.add_to_line(&bytes[..end]);
            self.end_of_line();
            bytes = &bytes[end + 1..];
        }
        self.add_to_line(bytes);
    }

    fn add_to_line(&mut self, bytes: &[u8]) {
        self.too_large |= self.line.len() + bytes.len() > LARGEST_LINE;
        if self.too_large {
            // The rest is read, but not kept.
            self.line = Vec::new();
        } else {
            self.line.extend_from_slice(bytes);
        }
    }

    /// Also call it at the end of the file.
    pub fn end_of_line(&mut self) {
        self.number = self.number.saturating_add(1);
        let mut text = std::mem::take(&mut self.line);
        let too_large = std::mem::take(&mut self.too_large);
        // Some programs on Windows begin a file with this mark.
        if self.number == 1 && text.starts_with(b"\xef\xbb\xbf") {
            text.drain(..3);
        }
        if !too_large && text.iter().all(u8::is_ascii_whitespace) {
            return;
        }
        self.ready_bytes += text.len();
        self.ready.push_back(Line {
            number: self.number,
            text: (!too_large).then_some(text),
        });
    }

    /// Is there enough for the next step? Then do not read more.
    pub fn is_full(&self) -> bool {
        self.ready.len() >= LINES_AT_ONCE || self.ready_bytes >= BYTES_AT_ONCE
    }

    /// Is there no complete line?
    pub fn is_empty(&self) -> bool {
        self.ready.is_empty()
    }

    /// The next lines to run, at most 100.
    pub fn take(&mut self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut bytes = 0;
        while lines.len() < LINES_AT_ONCE && bytes < BYTES_AT_ONCE {
            let Some(line) = self.ready.pop_front() else {
                break;
            };
            bytes += line.text.as_ref().map_or(0, Vec::len);
            lines.push(line);
        }
        self.ready_bytes -= bytes;
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(parts: &[&[u8]]) -> Vec<(u32, Option<String>)> {
        let mut split = Split::default();
        parts.iter().for_each(|part| split.add(part));
        split.end_of_line();
        let mut lines = Vec::new();
        while !split.ready.is_empty() {
            let next = split.take();
            assert!(next.len() <= LINES_AT_ONCE);
            lines.extend(next);
        }
        assert_eq!(split.ready_bytes, 0);
        let text = |text: Vec<u8>| String::from_utf8_lossy(&text).into_owned();
        let lines = lines.into_iter();
        lines
            .map(|line| (line.number, line.text.map(text)))
            .collect()
    }

    #[test]
    fn a_file_becomes_lines_wherever_it_is_cut() {
        let file = b"\xef\xbb\xbfa\n\n  \r\nbc\r\nd\n\ne";
        let line = |number, text: &str| (number, Some(text.to_owned()));
        let expected = [line(1, "a"), line(4, "bc\r"), line(5, "d"), line(7, "e")];
        for first in 0..file.len() {
            for second in first..file.len() {
                let parts = [&file[..first], &file[first..second], &file[second..]];
                assert_eq!(split(&parts), expected);
            }
        }
        assert_eq!(split(&[]), []);
        assert_eq!(split(&[b"a\n"]), [line(1, "a")]);
    }

    #[test]
    fn a_line_can_have_one_megabyte() {
        let line = "x".repeat(LARGEST_LINE);
        let file = format!(
            "{line}\n{line}x\nshort\n{line}{line}{line}\n{}",
            "\n".repeat(3)
        );
        for size in [1000, file.len()] {
            let parts: Vec<_> = file.as_bytes().chunks(size).collect();
            let lines = split(&parts);
            let sizes = lines
                .iter()
                .map(|(number, text)| (*number, text.as_ref().map(String::len)));
            let sizes: Vec<_> = sizes.collect();
            assert_eq!(
                sizes,
                [(1, Some(LARGEST_LINE)), (2, None), (3, Some(5)), (4, None)]
            );
        }
    }
}
