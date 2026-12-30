//! Поле ввода: текст, курсор, выделение, буфер обмена. Считает в знаках Юникода, предел длины — как у прежней игры,
//! в единицах UTF-16.

use dreamland_core::protocol::cut;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    text: String,
    /// Место курсора и другой конец выделения, байты
    at: usize,
    from: usize,
    max: usize,
}

/// Что делает клавиша
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
}

impl Field {
    pub fn new(text: &str, max: usize) -> Self {
        let text = cut(text, max).to_owned();
        Self { at: text.len(), from: text.len(), text, max }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set(&mut self, text: &str) {
        *self = Self::new(text, self.max);
    }

    pub fn cursor(&self) -> usize {
        self.at
    }

    /// Выделенные байты
    pub fn selection(&self) -> std::ops::Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn select_all(&mut self) {
        (self.from, self.at) = (0, self.text.len());
    }

    /// Вставить вместо выделенного; управляющие знаки и лишнее отбрасываются
    pub fn insert(&mut self, s: &str) {
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        let range = self.selection();
        let rest = self.text.encode_utf16().count() - self.selected().encode_utf16().count();
        let clean = cut(&clean, self.max.saturating_sub(rest));
        self.text.replace_range(range.clone(), clean);
        self.at = range.start + clean.len();
        self.from = self.at;
    }

    pub fn cut(&mut self) -> String {
        let out = self.selected().to_owned();
        self.insert("");
        out
    }

    fn before(&self, i: usize, word: bool) -> usize {
        let mut it = self.text[..i].char_indices().rev();
        if !word {
            return it.next().map_or(0, |c| c.0);
        }
        let start = it.by_ref().skip_while(|c| c.1 == ' ').take_while(|c| c.1 != ' ').last();
        start.map_or(0, |c| c.0)
    }

    fn after(&self, i: usize, word: bool) -> usize {
        let rest = &self.text[i..];
        if !word {
            return i + rest.chars().next().map_or(0, char::len_utf8);
        }
        let skip = rest.len() - rest.trim_start_matches(|c| c != ' ').trim_start_matches(' ').len();
        i + skip
    }

    /// `keep` — с Shift выделение растёт, `word` — с Ctrl по словам
    pub fn edit(&mut self, e: Edit, keep: bool, word: bool) {
        let range = self.selection();
        let to = match e {
            Edit::Backspace | Edit::Delete => {
                if range.is_empty() {
                    self.from = if e == Edit::Backspace { self.before(self.at, word) } else { self.after(self.at, word) };
                }
                return self.insert("");
            }
            Edit::Left if !keep && !range.is_empty() => range.start,
            Edit::Right if !keep && !range.is_empty() => range.end,
            Edit::Left => self.before(self.at, word),
            Edit::Right => self.after(self.at, word),
            Edit::Home => 0,
            Edit::End => self.text.len(),
        };
        self.go(to, keep);
    }

    /// Поставить курсор (щелчок мыши); место — байт на границе знака
    pub fn go(&mut self, to: usize, keep: bool) {
        self.at = to.min(self.text.len());
        while !self.text.is_char_boundary(self.at) {
            self.at -= 1;
        }
        if !keep {
            self.from = self.at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_russian_text() {
        let mut f = Field::new("Привет", 12);
        f.insert(", мир и все");
        assert_eq!(f.text(), "Привет, мир ");
        f.edit(Edit::Backspace, false, false);
        f.edit(Edit::Left, true, true);
        assert_eq!(f.selected(), "мир");
        f.insert("дом\n");
        assert_eq!(f.text(), "Привет, дом");
        f.edit(Edit::Home, false, false);
        f.edit(Edit::Right, true, true);
        assert_eq!(f.cut(), "Привет, ");
        f.edit(Edit::Delete, false, false);
        assert_eq!((f.text(), f.cursor()), ("ом", 0));
        f.select_all();
        f.edit(Edit::Right, false, false);
        assert_eq!(f.cursor(), 4);
    }
}
