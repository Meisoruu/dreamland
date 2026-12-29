// Чистые представления для сетевой отладки и меню списка игроков.
export function debugLine({ x, y, z, biome, hour, playerCount, rtt, local = false, fps = null }) {
  const parts = [`${x} ${y} ${z}`, biome, `${String(hour).padStart(2, '0')}:00`, `игроков: ${playerCount}`];
  if (!local) parts.push(`пинг ${rtt} мс`);
  if (fps !== null) parts.push(`${fps} FPS`);
  return parts.filter(Boolean).join(' · ');
}

export function pausePlayerList(players, myId, local = false) {
  if (local) return [];
  return players.filter((p) => p.id !== myId);
}
