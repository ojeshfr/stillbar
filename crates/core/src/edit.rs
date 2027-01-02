//! A single-line text field without the drawing. Positions count characters, not bytes.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBox {
    pub text: String,
    pub caret: usize,
    /// The other end of the selection.
    pub anchor: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
}

impl TextBox {
    pub fn new(text: &str) -> Self {
        let n = text.chars().count();
        Self { text: text.into(), caret: n, anchor: n }
    }
    pub fn len(&self) -> usize {
        self.text.chars().count()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn set(&mut self, text: &str) {
        *self = Self::new(text);
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.selection();
        self.text.chars().skip(a).take(b - a).collect()
    }
    /// The text before a position, for measuring.
    pub fn before(&self, at: usize) -> String {
        self.text.chars().take(at).collect()
    }
    fn replace(&mut self, a: usize, b: usize, with: &str) {
        let tail: String = self.text.chars().skip(b).collect();
        self.text = self.before(a) + with + &tail;
        self.caret = a + with.chars().count();
        self.anchor = self.caret;
    }
    pub fn insert(&mut self, s: &str) {
        // One line only: pasted line breaks become spaces.
        let clean: String = s.trim_end_matches(['\r', '\n']).replace("\r\n", " ").chars().map(|c| if c.is_control() || c == '\u{2028}' || c == '\u{2029}' { ' ' } else { c }).collect();
        let (a, b) = self.selection();
        // Nothing that is typed here is longer; a whole log pasted by mistake is.
        const MOST: usize = 2000;
        let clean: String = clean.chars().take(MOST.saturating_sub(self.len() - (b - a))).collect();
        self.replace(a, b, &clean);
    }
    fn to(&self, m: Move) -> usize {
        let c: Vec<char> = self.text.chars().collect();
        let mut i = self.caret;
        match m {
            Move::Left => i.saturating_sub(1),
            Move::Right => (i + 1).min(c.len()),
            Move::Start => 0,
            Move::End => c.len(),
            Move::WordLeft => {
                while i > 0 && c[i - 1].is_whitespace() {
                    i -= 1;
                }
                while i > 0 && !c[i - 1].is_whitespace() {
                    i -= 1;
                }
                i
            }
            Move::WordRight => {
                while i < c.len() && !c[i].is_whitespace() {
                    i += 1;
                }
                while i < c.len() && c[i].is_whitespace() {
                    i += 1;
                }
                i
            }
        }
    }
    pub fn go(&mut self, m: Move, select: bool) {
        let (a, b) = self.selection();
        self.caret = match m {
            // Arrow keys drop a selection at its edge.
            Move::Left if !select && a != b => a,
            Move::Right if !select && a != b => b,
            _ => self.to(m),
        };
        if !select {
            self.anchor = self.caret;
        }
    }
    pub fn place(&mut self, at: usize, select: bool) {
        self.caret = at.min(self.len());
        if !select {
            self.anchor = self.caret;
        }
    }
    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.len());
    }
    /// Delete the selection, or what `m` jumps over.
    pub fn delete(&mut self, m: Move) {
        let (a, b) = self.selection();
        if a != b {
            return self.replace(a, b, "");
        }
        let t = self.to(m);
        self.replace(t.min(self.caret), t.max(self.caret), "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_and_deleting_polish() {
        let mut t = TextBox::default();
        for s in ["ż", "ó", "ł", "w", "\n"] {
            t.insert(s);
        }
        assert_eq!((t.text.as_str(), t.caret), ("żółw", 4));
        t.delete(Move::Left);
        t.go(Move::Start, false);
        t.delete(Move::Right);
        assert_eq!((t.text.as_str(), t.caret), ("ół", 0));
    }
    #[test]
    fn selections() {
        let mut t = TextBox::new("one two three");
        t.go(Move::WordLeft, true);
        assert_eq!(t.selected(), "three");
        t.insert("3");
        assert_eq!(t.text, "one two 3");
        t.select_all();
        t.go(Move::Left, false);
        assert_eq!((t.caret, t.selected().as_str()), (0, ""));
        t.go(Move::WordRight, false);
        assert_eq!(t.caret, 4);
        t.delete(Move::WordRight);
        assert_eq!(t.text, "one 3");
        t.insert("a\r\nb");
        assert_eq!(t.text, "one a b3");
    }
    #[test]
    fn unicode_line_and_paragraph_separators() {
        let mut t = TextBox::default();
        t.insert("a\u{2028}b\u{2029}c");
        assert_eq!((t.text.as_str(), t.caret, t.anchor), ("a b c", 5, 5));
        assert!(!t.text.contains(['\u{2028}', '\u{2029}']));
    }
    #[test]
    fn trailing_unicode_separators_keep_ascii_trim_rule() {
        let mut t = TextBox::new("x");
        t.insert("\r\n");
        assert_eq!((t.text.as_str(), t.caret, t.anchor), ("x", 1, 1));
        t.insert("\u{2028}\u{2029}\r\n");
        assert_eq!((t.text.as_str(), t.caret, t.anchor), ("x  ", 3, 3));
    }
    #[test]
    fn mixed_crlf_controls_and_unicode_separators() {
        let mut t = TextBox::default();
        t.insert("a\r\nb\tc\u{0085}d\u{2028}\r\ne\u{2029}f\n\r");
        assert_eq!((t.text.as_str(), t.caret, t.anchor), ("a b c d  e f", 12, 12));
    }
    #[test]
    fn unicode_separators_selection_and_max_len() {
        let mut t = TextBox::new("\u{017c}\u{00f3}\u{0142}w");
        t.place(1, false);
        t.place(3, true);
        t.insert("x\u{2028}y\u{2029}z");
        assert_eq!((t.text.as_str(), t.caret, t.anchor, t.len()), ("\u{017c}x y zw", 6, 6, 7));
        let mut cap = TextBox::new(&"a".repeat(1997));
        cap.insert("b\u{2028}c\u{2029}d");
        assert_eq!((cap.len(), cap.caret, cap.anchor), (2000, 2000, 2000));
        assert!(cap.text.ends_with("b c"));
        let mut full = TextBox::new(&"a".repeat(1999));
        full.insert("\u{2028}z");
        assert_eq!((full.len(), full.caret, full.anchor), (2000, 2000, 2000));
        assert!(full.text.ends_with(' '));
        full.place(1998, true);
        full.insert("x\u{2028}y");
        assert_eq!((full.len(), full.caret, full.anchor), (2000, 2000, 2000));
        assert!(full.text.ends_with("x "));
    }
}
