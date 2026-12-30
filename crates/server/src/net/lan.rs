//! Игры в локальной сети находятся сами. Кто ищет — рассылает по сети вопрос, каждый открытый мир отвечает тому,
//! кто спросил: название, порт, сколько игроков, версия игры. Адрес берётся из самого пакета. Так разрешение
//! брандмауэра нужно только хозяину мира — оно же нужно и для подключения друзей. Наружу из локальной сети вопросы
//! не уходят, чужим адресам ответа нет.

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use dreamland_core::config::{MAX_PLAYERS, PROTOCOL, VERSION};
use dreamland_core::protocol::{clean_text, is_lan_host, vpn_of};
use serde_json::{Value, json};

pub const PORT: u16 = 25564;
const ASK: &[u8] = b"dreamland?";
const GAME: &str = "dreamland";
/// Сколько ждать ответов
pub const WAIT: Duration = Duration::from_millis(900);

/// Что отвечать тем, кто ищет игры
#[derive(Clone)]
pub struct Card {
    pub name: String,
    pub port: u16,
    pub players: Arc<AtomicUsize>,
}

/// Отвечать на вопросы, пока мир открыт. Порт занят или сети нет — игра работает и без этого
pub async fn announce(card: Card, host: Ipv4Addr, port: u16) {
    let socket = match listen(host, port) {
        Ok(socket) => socket,
        Err(e) => return log::warn!("Мир не будет виден в списке игр сети: {e}"),
    };
    let mut id = [0; 8];
    if getrandom::fill(&mut id).is_err() {
        return;
    }
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let mut buf = [0; 65];
    loop {
        // Ошибка здесь — «спросивший уже ушёл», слушаем дальше
        let Ok((n, from)) = socket.recv_from(&mut buf).await else {
            tokio::time::sleep(Duration::from_millis(1)).await;
            continue;
        };
        if &buf[..n] != ASK || !is_lan_host(&from.ip().to_string()) {
            continue;
        }
        let reply = json!({
            "game": GAME, "id": id, "v": PROTOCOL, "version": VERSION, "max": MAX_PLAYERS,
            "name": card.name, "port": card.port, "players": card.players.load(Ordering::Relaxed),
        });
        let _ = socket.send_to(reply.to_string().as_bytes(), from).await;
    }
}

/// Порт поиска делят все открытые миры этого компьютера
fn listen(host: Ipv4Addr, port: u16) -> io::Result<tokio::net::UdpSocket> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None)?;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&SocketAddr::from((host, port)).into())?;
    tokio::net::UdpSocket::from_std(socket.into())
}

/// Найденная в сети игра
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    pub id: String,
    pub address: IpAddr,
    pub port: u16,
    pub name: String,
    pub players: u32,
    pub max: u32,
    pub version: String,
    /// Та же версия сообщений: к ней можно подключиться
    pub same: bool,
}

/// Ответ мира или None, если это мусор
pub fn parse_reply(data: &[u8], address: IpAddr) -> Option<Found> {
    if data.len() > 1024 || !is_lan_host(&address.to_string()) {
        return None;
    }
    let m: Value = serde_json::from_slice(data).ok()?;
    let id = m["id"].as_str().filter(|s| s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))?;
    let port = m["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|&p| p > 0 && m["game"] == GAME)?;
    let count = |v: &Value| v.as_u64().filter(|&n| n < 1000).unwrap_or(0) as u32;
    let text = |v: &Value, max| clean_text(v.as_str().unwrap_or_default(), max);
    let name = text(&m["name"], 40);
    Some(Found {
        id: id.into(),
        address,
        port,
        name: if name.is_empty() { "Мир".into() } else { name },
        players: count(&m["players"]),
        max: count(&m["max"]),
        version: text(&m["version"], 12),
        same: m["v"] == PROTOCOL,
    })
}

/// Спросить сеть и подождать ответов. Один мир — одна строка, даже если ответил с нескольких адресов
pub fn find(wait: Duration, port: u16, targets: &[Ipv4Addr]) -> io::Result<Vec<Found>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let _ = socket.set_broadcast(true); // нельзя — останется свой компьютер
    for &t in targets {
        let _ = socket.send_to(ASK, (t, port)); // адаптер без сети — ошибка, остальным не мешает
    }
    let until = Instant::now() + wait;
    let mut found: Vec<Found> = Vec::new();
    let mut buf = [0; 1025];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(left))?;
        let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
        let Some(game) = parse_reply(&buf[..n], from.ip()) else { continue };
        match found.iter().position(|g| g.id == game.id) {
            Some(i) if found[i].address.is_loopback() => found[i] = game,
            None if found.len() < 50 => found.push(game),
            _ => {}
        }
    }
    found.sort_by_key(|g| g.name.to_lowercase());
    Ok(found)
}

/// Адреса, по которым слышат все компьютеры сети: у каждого адаптера свой
pub fn targets() -> Vec<Ipv4Addr> {
    let mut out = vec![Ipv4Addr::LOCALHOST];
    for (_, ip, mask) in adapters() {
        let all = Ipv4Addr::from(u32::from(ip) | !u32::from(mask));
        if !out.contains(&all) {
            out.push(all);
        }
    }
    out
}

/// Адаптеры локальной сети: название, адрес, маска
fn adapters() -> Vec<(String, Ipv4Addr, Ipv4Addr)> {
    let list = if_addrs::get_if_addrs().unwrap_or_default();
    let lan = |i: &if_addrs::Interface| !i.is_loopback() && is_lan_host(&i.ip().to_string());
    let v4 = |i: if_addrs::Interface| match i.addr {
        if_addrs::IfAddr::V4(a) => Some((i.name, a.ip, a.netmask)),
        if_addrs::IfAddr::V6(_) => None,
    };
    list.into_iter().filter(lan).filter_map(v4).collect()
}

/// Адрес этого компьютера, который говорят друзьям
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Address {
    pub adapter: String,
    pub address: Ipv4Addr,
    /// Программа общей сети (Radmin VPN и подобные) или «локальная сеть»
    pub kind: &'static str,
}

pub fn addresses() -> Vec<Address> {
    let fake = |name: &str| {
        let name = name.to_lowercase();
        ["virtual", "vethernet", "wsl", "vmware", "vpn"].iter().any(|w| name.contains(w))
    };
    let pick = |(adapter, address, _): (String, Ipv4Addr, Ipv4Addr)| {
        let vpn = vpn_of(&address.to_string());
        let kind = vpn.unwrap_or("локальная сеть");
        (vpn.is_some() || !fake(&adapter)).then_some(Address { adapter, address, kind })
    };
    adapters().into_iter().filter_map(pick).collect()
}
