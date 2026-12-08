//! Where each value of a JSON text starts, by JSON pointer, so theme errors name a line and a column.

/// Every member key and value of `json` with its pointer and its one-based line and column, in text order.
/// Stops quietly at the first syntax error; what was found before it is kept.
pub(crate) fn positions(json: &str) -> Vec<(String, u32, u32)> {
    let mut s = Scan {
        bytes: json.as_bytes(),
        at: 0,
        out: Vec::new(),
    };
    s.value(String::new());
    s.out
}

/// The line and column of the value at `pointer`, or of its nearest ancestor that exists.
pub(crate) fn locate(json: &str, pointer: &str) -> (Option<u32>, Option<u32>) {
    let all = positions(json);
    let mut p = pointer.to_string();
    loop {
        if let Some((_, line, column)) = all.iter().find(|(q, ..)| *q == p) {
            return (Some(*line), Some(*column));
        }
        match p.rfind('/') {
            Some(i) => p.truncate(i),
            None => return (None, None),
        }
    }
}

/// The pointer of the last key or value that starts at or before `line` and `column`.
pub(crate) fn pointer_at(json: &str, line: u32, column: u32) -> String {
    let all = positions(json);
    let mut before = all.iter().filter(|(_, l, c)| (*l, *c) <= (line, column));
    before
        .next_back()
        .map(|(p, ..)| p.clone())
        .unwrap_or_default()
}

struct Scan<'a> {
    bytes: &'a [u8],
    at: usize,
    out: Vec<(String, u32, u32)>,
}

impl Scan<'_> {
    fn spaces(&mut self) {
        while self
            .bytes
            .get(self.at)
            .is_some_and(|b| b.is_ascii_whitespace())
        {
            self.at += 1;
        }
    }

    fn mark(&mut self, pointer: String) {
        let before = &self.bytes[..self.at];
        let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
        let start = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let column = std::str::from_utf8(&before[start..]).map_or(0, |s| s.chars().count()) + 1;
        let (line, column) = (u32::try_from(line), u32::try_from(column));
        self.out.push((
            pointer,
            line.unwrap_or(u32::MAX),
            column.unwrap_or(u32::MAX),
        ));
    }

    /// Skips a string at the cursor and returns its raw contents.
    fn string(&mut self) -> Option<String> {
        let start = self.at + 1;
        self.at = start;
        while let Some(&b) = self.bytes.get(self.at) {
            self.at += 1;
            match b {
                b'\\' => self.at += 1,
                b'"' => return String::from_utf8(self.bytes[start..self.at - 1].to_vec()).ok(),
                _ => {}
            }
        }
        None
    }

    fn value(&mut self, pointer: String) -> Option<()> {
        self.spaces();
        self.mark(pointer.clone());
        match *self.bytes.get(self.at)? {
            b'{' => {
                self.at += 1;
                loop {
                    self.spaces();
                    match *self.bytes.get(self.at)? {
                        b'}' => break,
                        b',' => self.at += 1,
                        b'"' => {
                            let at = self.at;
                            let key = self.string()?;
                            let child =
                                format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"));
                            let end = self.at;
                            self.at = at;
                            self.mark(child.clone());
                            self.at = end;
                            self.spaces();
                            (self.bytes.get(self.at) == Some(&b':')).then_some(())?;
                            self.at += 1;
                            self.value(child)?;
                        }
                        _ => return None,
                    }
                }
                self.at += 1;
            }
            b'[' => {
                self.at += 1;
                let mut i = 0;
                loop {
                    self.spaces();
                    match *self.bytes.get(self.at)? {
                        b']' => break,
                        b',' => self.at += 1,
                        _ => {
                            self.value(format!("{pointer}/{i}"))?;
                            i += 1;
                        }
                    }
                }
                self.at += 1;
            }
            b'"' => {
                self.string()?;
            }
            _ => {
                let end = self.bytes[self.at..]
                    .iter()
                    .position(|b| b",]} \t\r\n".contains(b));
                self.at += end.unwrap_or(self.bytes.len() - self.at).max(1);
            }
        }
        Some(())
    }
}
