// Systèmes de coordonnées. Rust fait les calculs et connaît la table EPSG : ici, les noms courants.
import { invoke } from '@tauri-apps/api/core';
import { m } from './paraglide/messages.js';

export type CrsInfo = { code: number; name: string };
/** Entrée d'une liste, avec une précision facultative. */
export type CrsChoice = CrsInfo & { detail?: string };
export type CrsHints = { current: CrsInfo | null; suggested: CrsInfo[] };

/** Système d'une couche ou d'un fichier en attente, et ceux qui lui vont sans doute. */
export function crsHints(id: number): Promise<CrsHints> {
  return invoke('crs_hints', { id });
}

export function setMapCrs(code: number) {
  void invoke('set_map_crs', { code });
}

export function setLayerCrs(id: number, code: number) {
  void invoke('set_layer_crs', { id, code });
}

/** Sans code, le fichier est abandonné. */
export function placeFile(id: number, code: number | null) {
  void invoke('place_file', { id, code });
}

/** Projections proposées pour la carte. Mêmes codes que `Projection`, dans gisele-core. */
export function mapSystems(): CrsChoice[] {
  return [
    { code: 3857, name: m.crs_web_mercator(), detail: m.map_crs_web_mercator() },
    { code: 2154, name: m.crs_lambert_93(), detail: m.map_crs_lambert_93() },
    { code: 4326, name: m.crs_wgs_84(), detail: m.map_crs_wgs_84() },
  ];
}

/** Systèmes les plus utilisés en France, avec leur nom d'usage. */
export function usualSystems(): CrsChoice[] {
  const zone = (latitude: number) => ({
    code: 3900 + latitude,
    name: `CC${latitude}`,
    detail: m.crs_cc({ latitude }),
  });
  return [
    { code: 2154, name: m.crs_lambert_93(), detail: m.crs_mainland() },
    { code: 4326, name: m.crs_wgs_84(), detail: m.crs_degrees() },
    { code: 3857, name: m.crs_web_mercator(), detail: m.crs_online() },
    ...[42, 43, 44, 45, 46, 47, 48, 49, 50].map(zone),
    { code: 27572, name: m.crs_lambert_2(), detail: m.crs_old_french() },
    { code: 5490, name: 'UTM 20N', detail: m.crs_antilles() },
    { code: 2972, name: 'UTM 22N', detail: m.crs_guiana() },
    { code: 2975, name: 'UTM 40S', detail: m.crs_reunion() },
    { code: 4471, name: 'UTM 38S', detail: m.crs_mayotte() },
  ];
}

/** Reprend le nom d'usage d'un système quand il en a un. */
export function withUsualName(crs: CrsInfo): CrsChoice {
  return usualSystems().find(({ code }) => code === crs.code) ?? crs;
}

function simplify(text: string) {
  return text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

/** Cherche dans les noms d'usage, puis dans toute la table. */
export async function searchCrs(text: string): Promise<CrsChoice[]> {
  const words = simplify(text).split(' ');
  const usual = usualSystems().filter(({ code, name, detail }) => {
    const whole = simplify(`${name} ${detail} ${code}`);
    return words.every((word) => whole.includes(word));
  });
  const others = await invoke<CrsInfo[]>('search_crs', { text });
  return [...usual, ...others.filter(({ code }) => !usual.some((u) => u.code === code))];
}
