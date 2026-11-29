//! Text editing for one cell: a single line with a cursor and a selection.
//! Positions are counted in characters, not bytes.

#[derive(Clone, Debug, PartialEq)]
pub struct LineEdit {
    pub text: String,
    /// Where the cursor is.
    pub cursor: usize,
    /// The other end of the selection; equal to `cursor` when nothing is selected.
    pub anchor: usize,
}

impl LineEdit {
    /// Starts editing `text` with the cursor at the end.
    pub fn new(text: &str) -> Self {
        let end = text.chars().count();
        LineEdit { text: text.to_string(), cursor: end, anchor: end }
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte(&self, char_index: usize) -> usize {
        self.text.char_indices().nth(char_index).map_or(self.text.len(), |(b, _)| b)
    }

    /// The selection as (start, end), in characters.
    pub fn selection(&self) -> (usize, usize) {
        (self.cursor.min(self.anchor), self.cursor.max(self.anchor))
    }

    pub fn has_selection(&self) -> bool {
        self.cursor != self.anchor
    }

    pub fn selected_text(&self) -> &str {
        let (a, b) = self.selection();
        &self.text[self.byte(a)..self.byte(b)]
    }

    fn delete_selection(&mut self) {
        let (a, b) = self.selection();
        let (ba, bb) = (self.byte(a), self.byte(b));
        self.text.replace_range(ba..bb, "");
        self.cursor = a;
        self.anchor = a;
    }

    /// Types `s` at the cursor, replacing any selection. Tabs and line
    /// breaks become spaces: a cell holds one line.
    pub fn insert(&mut self, s: &str) {
        let clean: String = s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
        if clean.is_empty() {
            return;
        }
        self.delete_selection();
        let at = self.byte(self.cursor);
        self.text.insert_str(at, &clean);
        self.cursor += clean.chars().count();
        self.anchor = self.cursor;
    }

    pub fn backspace(&mut self) {
        if self.has_selection() {
            self.delete_selection();
        } else if self.cursor > 0 {
            self.anchor = self.cursor - 1;
            self.delete_selection();
        }
    }

    pub fn delete(&mut self) {
        if self.has_selection() {
            self.delete_selection();
        } else if self.cursor < self.len() {
            self.anchor = self.cursor + 1;
            self.delete_selection();
        }
    }

    fn move_to(&mut self, to: usize, extend: bool) {
        self.cursor = to.min(self.len());
        if !extend {
            self.anchor = self.cursor;
        }
    }

    pub fn left(&mut self, extend: bool) {
        let to = if self.has_selection() && !extend { self.selection().0 } else { self.cursor.saturating_sub(1) };
        self.move_to(to, extend);
    }

    pub fn right(&mut self, extend: bool) {
        let to = if self.has_selection() && !extend { self.selection().1 } else { self.cursor + 1 };
        self.move_to(to, extend);
    }

    pub fn home(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    pub fn end(&mut self, extend: bool) {
        self.move_to(self.len(), extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.len();
    }

    /// Puts the cursor at character `i` (e.g. where the user clicked).
    pub fn place(&mut self, i: usize) {
        self.move_to(i, false);
    }

    /// The text before character `i`, for measuring where it is drawn.
    pub fn prefix(&self, i: usize) -> &str {
        &self.text[..self.byte(i)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_and_deleting() {
        let mut e = LineEdit::new("cust");
        e.insert("omer");
        assert_eq!(e.text, "customer");
        e.backspace();
        e.backspace();
        assert_eq!(e.text, "custom");
        e.home(false);
        e.delete();
        assert_eq!(e.text, "ustom");
        e.insert("c");
        assert_eq!((e.text.as_str(), e.cursor), ("custom", 1));
    }

    #[test]
    fn selection_is_replaced_by_typing() {
        let mut e = LineEdit::new("user_id");
        e.home(false);
        e.right(true);
        e.right(true);
        e.right(true);
        e.right(true);
        assert_eq!(e.selected_text(), "user");
        e.insert("order");
        assert_eq!(e.text, "order_id");
        e.select_all();
        e.insert("x");
        assert_eq!(e.text, "x");
    }

    #[test]
    fn arrows_collapse_a_selection_to_its_side() {
        let mut e = LineEdit::new("abcdef");
        e.left(true);
        e.left(true);
        e.left(false);
        assert_eq!((e.cursor, e.anchor), (4, 4));
        e.right(true);
        e.right(false);
        assert_eq!((e.cursor, e.anchor), (5, 5));
    }

    #[test]
    fn works_in_characters_not_bytes() {
        let mut e = LineEdit::new("café");
        e.backspace();
        assert_eq!(e.text, "caf");
        e.insert("é ✓");
        assert_eq!(e.text, "café ✓");
        e.left(false);
        assert_eq!(e.prefix(e.cursor), "café ");
    }

    #[test]
    fn line_breaks_and_tabs_become_spaces() {
        let mut e = LineEdit::new("");
        e.insert("a\tb\nc\r\n");
        assert_eq!(e.text, "a b c  ");
    }
}
