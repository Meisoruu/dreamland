import os from 'node:os';
import { isLanHost, vpnOf } from '../game/js/protocol.js';

export function localAddresses() {
  const list = [];
  for (const [adapter, entries] of Object.entries(os.networkInterfaces())) {
    for (const a of entries ?? []) {
      const vpn = vpnOf(a.address);
      if ((vpn || !/virtual|vethernet|wsl|vmware|vpn/i.test(adapter)) && a.family === 'IPv4' && !a.internal && isLanHost(a.address)) {
        list.push({ adapter, address: a.address, kind: vpn ?? 'локальная сеть' });
      }
    }
  }
  return list;
}
