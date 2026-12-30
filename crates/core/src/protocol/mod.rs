//! Общие правила сети: очистка текста, ники, адреса, разбор JSON. Через них проходит всё, что пришло извне.

mod check;
pub mod from_client;
pub mod from_server;
mod letters;

use serde_json::Value;

use crate::config::{CHAT_MAX, DEFAULT_PORT, NICK_MAX};
use crate::js;

/// Клетка мира
pub type Cell = [i32; 3];

/// Управляющие и невидимые знаки: переводы строк, нулевой ширины, смена направления текста
fn junk(c: char) -> bool {
    matches!(
        c,
        '\0'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
    )
}

fn letter(c: char) -> bool {
    let c = u32::from(c);
    let i = letters::LETTERS.partition_point(|r| r.1 < c);
    letters::LETTERS.get(i).is_some_and(|r| r.0 <= c)
}

/// Первые n единиц UTF-16: так считает длину прежняя игра. Знак не разрывается
pub fn cut(s: &str, n: usize) -> &str {
    let mut left = n;
    for (i, c) in s.char_indices() {
        match left.checked_sub(c.len_utf16()) {
            Some(rest) => left = rest,
            None => return &s[..i],
        }
    }
    s
}

/// Подряд идущие пробелы — в один, по краям — убрать
pub fn squeeze(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split(js::is_space).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

pub fn clean_text(text: &str, max: usize) -> String {
    let kept: String = cut(text, max * 4).chars().filter(|&c| !junk(c)).collect();
    cut(&squeeze(&kept), max).to_owned()
}

pub fn clean_chat(text: &str) -> String {
    clean_text(text, CHAT_MAX)
}

/// Ник: буквы, цифры, пробел, _ - . (до 16 знаков). Пустая строка — ник негодный
pub fn clean_nick(nick: &str) -> String {
    let text = clean_text(nick, NICK_MAX * 2);
    let kept: String = text.chars().filter(|&c| letter(c) || matches!(c, ' ' | '_' | '-' | '.')).collect();
    let short: String = kept.trim_matches(js::is_space).chars().take(NICK_MAX).collect();
    short.trim_matches(js::is_space).to_owned()
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Address {
    pub host: String,
    pub port: u16,
    /// Как показать
    pub label: String,
}

/// «IP:порт», «имя» или «[IPv6]:порт»
pub fn parse_address(input: &str) -> Result<Address, &'static str> {
    const WRONG: &str = "Неверный адрес. Нужно IP или имя и порт через двоеточие, например 192.168.1.5:25565.";
    let s = input.trim_matches(js::is_space);
    if s.is_empty() {
        return Err("Введите адрес сервера, например 192.168.1.5:25565.");
    }
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let v6 = s.strip_prefix('[').and_then(|s| s.split_once(']')).filter(|(host, rest)| {
        !host.is_empty()
            && host.bytes().all(|b| b.is_ascii_hexdigit() || b == b':')
            && (rest.is_empty() || rest.strip_prefix(':').is_some_and(digits))
    });
    let (host, port) = match v6 {
        Some((host, rest)) => (host, rest.strip_prefix(':')),
        None => {
            let (host, port) = s.split_once(':').map_or((s, None), |(h, p)| (h, Some(p)));
            let good = (1..=253).contains(&host.len())
                && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                && port.is_none_or(|p| digits(p) && p.len() <= 5);
            if !good {
                return Err(WRONG);
            }
            (host, port)
        }
    };
    let port = match port {
        None => DEFAULT_PORT,
        Some(p) => {
            let short = p.trim_start_matches('0');
            short.parse().ok().filter(|&p| p > 0).ok_or("Порт должен быть числом от 1 до 65535.")?
        }
    };
    let label = if v6.is_some() { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
    Ok(Address { host: host.to_owned(), port, label })
}

/// Сети игр через интернет: Radmin VPN — 26.*, Hamachi — 25.*, Tailscale — 100.64–100.127
pub fn vpn_of(host: &str) -> Option<&'static str> {
    let mut parts = host.strip_prefix("::ffff:").unwrap_or(host).split('.').map(js::parse);
    let a = parts.next()?;
    let b = parts.next().unwrap_or(f64::NAN);
    if a == 26.0 {
        Some("Radmin VPN")
    } else if a == 25.0 {
        Some("Hamachi")
    } else if a == 100.0 && (64.0..=127.0).contains(&b) {
        Some("Tailscale")
    } else {
        None
    }
}

/// Адрес локальной сети или такой VPN: с остальными игра не соединяется
pub fn is_lan_host(host: &str) -> bool {
    if host == "localhost" || host == "::1" {
        return true;
    }
    let plain = host.strip_prefix("::ffff:").unwrap_or(host);
    let byte = |p: &str| {
        let good = p == "0" || (!p.starts_with('0') && (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
        if good { p.parse::<u8>().ok() } else { None }
    };
    let parts: Option<Vec<u8>> = plain.split('.').map(byte).collect();
    match parts.as_deref() {
        Some(&[a, b, _, _]) => {
            a == 127
                || a == 10
                || (a == 192 && b == 168)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 169 && b == 254)
                || vpn_of(host).is_some()
        }
        _ => false,
    }
}

/// JSON, как его прочитала бы прежняя игра: половинка суррогатной пары (обрезанный значок) не портит сообщение
pub fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok().or_else(|| serde_json::from_str(&mend(text)?).ok())
}

/// Одинокие половинки `\ud83d` → `\ufffd`; None — чинить нечего
fn mend(text: &str) -> Option<String> {
    let unit = |i: usize| -> Option<u32> {
        let hex = text.get(i..i + 6)?.strip_prefix("\\u")?;
        hex.bytes().all(|b| b.is_ascii_hexdigit()).then(|| u32::from_str_radix(hex, 16).ok())?
    };
    let bytes = text.as_bytes();
    let (mut out, mut from, mut i) = (String::new(), 0, 0);
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        match unit(i) {
            Some(0xd800..=0xdbff) if matches!(unit(i + 6), Some(0xdc00..=0xdfff)) => i += 12,
            Some(0xd800..=0xdfff) => {
                out.push_str(&text[from..i]);
                out.push_str("\\ufffd");
                i += 6;
                from = i;
            }
            _ => i += 2,
        }
    }
    (from > 0).then(|| out + &text[from..])
}
