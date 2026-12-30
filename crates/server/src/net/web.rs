//! Страница игры для телефона: файлы прежней игры на JavaScript, вшитые в программу.

use axum::body::{Body, Bytes};
use axum::http::{Method, StatusCode, header};
use axum::response::Response;

include!(concat!(env!("OUT_DIR"), "/files.rs"));

pub fn file(name: &str) -> Option<&'static [u8]> {
    let i = FILES.binary_search_by(|f| f.0.cmp(name)).ok()?;
    Some(FILES[i].1)
}

fn mime(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("mp3") => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

/// `%D0%9C` → `М`; None — адрес испорчен
fn decode(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(b) = rest.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let mut digit = || rest.next().and_then(|b| char::from(b).to_digit(16));
        out.push((digit()? * 16 + digit()?) as u8);
    }
    String::from_utf8(out).ok().filter(|s| !s.contains('\0'))
}

/// Имя файла по адресу страницы; Err — чем ответить
fn name_of(path: &str) -> Result<String, StatusCode> {
    let path = decode(path).ok_or(StatusCode::BAD_REQUEST)?.replace('\\', "/");
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or(StatusCode::NOT_FOUND)?; // выше папки игры ходить нельзя
            }
            _ => parts.push(part),
        }
    }
    if path.ends_with('/') {
        parts.push("index.html");
    }
    Ok(parts.join("/"))
}

fn plain(code: StatusCode, text: &'static str) -> Response {
    let mut r = Response::new(Body::from(text));
    *r.status_mut() = code;
    if !text.is_empty() {
        r.headers_mut().insert(header::CONTENT_TYPE, header::HeaderValue::from_static("text/plain; charset=utf-8"));
    }
    r
}

pub fn answer(method: &Method, path: &str) -> Response {
    if method != Method::GET && method != Method::HEAD {
        let mut r = plain(StatusCode::METHOD_NOT_ALLOWED, "");
        r.headers_mut().insert(header::ALLOW, header::HeaderValue::from_static("GET, HEAD"));
        return r;
    }
    let name = match name_of(path) {
        Ok(name) => name,
        Err(code) => return plain(code, ""),
    };
    let Some(data) = file(&name) else { return plain(StatusCode::NOT_FOUND, "Не найдено") };
    let body = if method == Method::HEAD { Body::empty() } else { Body::from(Bytes::from_static(data)) };
    let mut r = Response::new(body);
    let set = r.headers_mut();
    set.insert(header::CONTENT_TYPE, header::HeaderValue::from_static(mime(&name)));
    set.insert(header::CONTENT_LENGTH, data.len().into());
    set.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-cache"));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(name_of("/").as_deref(), Ok("index.html"));
        assert_eq!(name_of("/js/").as_deref(), Ok("js/index.html"));
        assert_eq!(name_of("/js/../js/%67ame.js").as_deref(), Ok("js/game.js"));
        assert_eq!(name_of("/..%2f..%2fserver/server.mjs"), Err(StatusCode::NOT_FOUND));
        assert_eq!(name_of("/%zz"), Err(StatusCode::BAD_REQUEST));
        assert_eq!(name_of("/a%00"), Err(StatusCode::BAD_REQUEST));
        assert!(["index.html", "js/game.js", "vendor/three.module.js"].iter().all(|f| file(f).is_some()));
        assert!(file("../server/server.mjs").is_none());
    }
}
