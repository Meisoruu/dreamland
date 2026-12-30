//! Чат: последние строки и строка ввода.

use std::collections::VecDeque;

use dreamland_core::config::CHAT_MAX;
use dreamland_core::protocol::clean_text;

use crate::field::Field;

/// Строк в журнале
const KEEP: usize = 60;
/// С: потом строка гаснет, пока чат закрыт
pub const FADE_AFTER: f64 = 10.0;
/// С между сообщениями
const EVERY: f64 = 1.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voice {
    /// Слова самой игры
    System,
    Mine,
    Other,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub nick: Option<String>,
    pub text: String,
    pub voice: Voice,
    /// Когда появилась, с
    pub at: f64,
}

#[derive(Debug)]
pub struct Chat {
    pub lines: VecDeque<Line>,
    /// Строка ввода; None — чат закрыт
    pub input: Option<Field>,
    sent: f64,
    pub now: f64,
}

impl Default for Chat {
    fn default() -> Self {
        Self { lines: VecDeque::new(), input: None, sent: f64::NEG_INFINITY, now: 0.0 }
    }
}

impl Chat {
    pub fn is_open(&self) -> bool {
        self.input.is_some()
    }

    pub fn open(&mut self) {
        if self.input.is_none() {
            self.input = Some(Field::new("", CHAT_MAX));
        }
    }

    pub fn close(&mut self) {
        self.input = None;
    }

    /// Слова игры
    pub fn say(&mut self, text: impl Into<String>) {
        self.add(None, text.into(), Voice::System);
    }

    pub fn add(&mut self, nick: Option<String>, text: String, voice: Voice) {
        self.lines.push_back(Line { nick, text, voice, at: self.now });
        if self.lines.len() > KEEP {
            self.lines.pop_front();
        }
    }

    /// Enter: что отправить. Слишком часто — текст остаётся в поле, можно отправить чуть позже
    pub fn send(&mut self) -> Option<String> {
        let text = clean_text(self.input.as_ref()?.text(), CHAT_MAX);
        if !text.is_empty() && self.now - self.sent < EVERY {
            self.say("Не чаще одного сообщения в секунду.");
            return None;
        }
        self.close();
        if text.is_empty() {
            return None;
        }
        self.sent = self.now;
        Some(text)
    }
}
