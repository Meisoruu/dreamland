// Проброс порта на роутере через UPnP (IGD) без сторонних библиотек:
//  1. SSDP: ищем роутер широковещательным запросом в локальной сети;
//  2. читаем его описание (XML) и находим службу WANIPConnection / WANPPPConnection;
//  3. SOAP-запросы: AddPortMapping, GetExternalIPAddress, DeletePortMapping.

import dgram from 'node:dgram';
import os from 'node:os';

const SSDP_ADDR = '239.255.255.250';
const SSDP_PORT = 1900;
const TARGETS = [
  'urn:schemas-upnp-org:device:InternetGatewayDevice:1',
  'urn:schemas-upnp-org:device:InternetGatewayDevice:2',
  'urn:schemas-upnp-org:service:WANIPConnection:1',
  'urn:schemas-upnp-org:service:WANPPPConnection:1',
];
const SERVICES = ['WANIPConnection:2', 'WANIPConnection:1', 'WANPPPConnection:1'];

// Ищем роутер: адреса описаний (LOCATION) из ответов SSDP
export function discover(timeoutMs = 2500) {
  return new Promise((resolve) => {
    const sock = dgram.createSocket({ type: 'udp4', reuseAddr: true });
    const found = new Set();
    const finish = () => {
      try { sock.close(); } catch { /* уже закрыт */ }
      resolve([...found]);
    };
    sock.on('message', (msg) => {
      const loc = /^location:\s*(\S+)/im.exec(msg.toString());
      if (loc && /^https?:\/\//i.test(loc[1])) found.add(loc[1]);
    });
    sock.on('error', finish);
    sock.bind(0, () => {
      for (const st of TARGETS) {
        const req = Buffer.from(`M-SEARCH * HTTP/1.1\r\nHOST: ${SSDP_ADDR}:${SSDP_PORT}\r\nMAN: "ssdp:discover"\r\nMX: 2\r\nST: ${st}\r\n\r\n`);
        sock.send(req, SSDP_PORT, SSDP_ADDR, () => {});
      }
      setTimeout(finish, timeoutMs);
    });
  });
}

// Описание роутера → адрес управления нужной службой
async function findService(location) {
  const res = await fetch(location, { signal: AbortSignal.timeout(4000) });
  const xml = await res.text();
  for (const name of SERVICES) {
    const type = `urn:schemas-upnp-org:service:${name}`;
    const re = new RegExp(`<service>(?:(?!</service>)[\\s\\S])*?<serviceType>\\s*${type.replace(/[.:]/g, '\\$&')}\\s*</serviceType>(?:(?!</service>)[\\s\\S])*?<controlURL>\\s*([^<\\s]+)\\s*</controlURL>`, 'i');
    const m = re.exec(xml);
    if (m) {
      const base = /<URLBase>\s*([^<\s]+)\s*<\/URLBase>/i.exec(xml)?.[1] ?? location;
      return { type, control: new URL(m[1], base).href };
    }
  }
  return null;
}

async function soap(service, action, args = '') {
  const body = '<?xml version="1.0"?>'
    + '<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">'
    + `<s:Body><u:${action} xmlns:u="${service.type}">${args}</u:${action}></s:Body></s:Envelope>`;
  const res = await fetch(service.control, {
    method: 'POST',
    headers: { 'Content-Type': 'text/xml; charset="utf-8"', SOAPAction: `"${service.type}#${action}"` },
    body,
    signal: AbortSignal.timeout(5000),
  });
  const text = await res.text();
  if (!res.ok) {
    const code = /<errorCode>(\d+)<\/errorCode>/i.exec(text)?.[1];
    const desc = /<errorDescription>([^<]*)<\/errorDescription>/i.exec(text)?.[1];
    const err = new Error(code ? `роутер ответил ошибкой ${code}${desc ? ` (${desc})` : ''}` : `роутер ответил HTTP ${res.status}`);
    err.upnpCode = code;
    throw err;
  }
  return text;
}

const tag = (xml, name) => new RegExp(`<${name}>([^<]*)</${name}>`, 'i').exec(xml)?.[1] ?? '';

// Локальный IP в той же сети, что и роутер
function localIpFor(gatewayHost) {
  const gw = gatewayHost.split('.');
  let fallback = null;
  for (const list of Object.values(os.networkInterfaces())) {
    for (const a of list ?? []) {
      if (a.family !== 'IPv4' || a.internal) continue;
      fallback ??= a.address;
      const p = a.address.split('.');
      if (p[0] === gw[0] && p[1] === gw[1] && p[2] === gw[2]) return a.address;
    }
  }
  return fallback;
}

// Открывает TCP-порт на роутере. Возвращает { ok, externalIp, gateway, mapping } или { ok: false, error }
export async function mapPort(port, description = 'Kubomir server') {
  const locations = await discover();
  if (!locations.length) return { ok: false, error: 'роутер не ответил по UPnP (в роутере UPnP выключен или не поддерживается)' };
  let lastError = 'роутер не поддерживает проброс портов по UPnP';
  for (const location of locations) {
    try {
      const service = await findService(location);
      if (!service) continue;
      const gateway = new URL(location).hostname;
      const internal = localIpFor(gateway);
      if (!internal) {
        lastError = 'не нашёл локальный адрес этого компьютера';
        continue;
      }
      const args = '<NewRemoteHost></NewRemoteHost>'
        + `<NewExternalPort>${port}</NewExternalPort><NewProtocol>TCP</NewProtocol>`
        + `<NewInternalPort>${port}</NewInternalPort><NewInternalClient>${internal}</NewInternalClient>`
        + `<NewEnabled>1</NewEnabled><NewPortMappingDescription>${description}</NewPortMappingDescription>`
        + '<NewLeaseDuration>0</NewLeaseDuration>';
      try {
        await soap(service, 'AddPortMapping', args);
      } catch (err) {
        // Некоторые роутеры не принимают бессрочную аренду (725) — просим на сутки
        if (err.upnpCode !== '725') throw err;
        await soap(service, 'AddPortMapping', args.replace('<NewLeaseDuration>0<', '<NewLeaseDuration>86400<'));
      }
      let externalIp = null;
      try {
        externalIp = tag(await soap(service, 'GetExternalIPAddress'), 'NewExternalIPAddress') || null;
      } catch { /* не страшно */ }
      return { ok: true, gateway, internal, externalIp, mapping: { service, port } };
    } catch (err) {
      lastError = err.message;
    }
  }
  return { ok: false, error: lastError };
}

export async function unmapPort(mapping) {
  if (!mapping) return;
  try {
    await soap(mapping.service, 'DeletePortMapping',
      `<NewRemoteHost></NewRemoteHost><NewExternalPort>${mapping.port}</NewExternalPort><NewProtocol>TCP</NewProtocol>`);
  } catch { /* роутер мог перезагрузиться — не важно */ }
}
