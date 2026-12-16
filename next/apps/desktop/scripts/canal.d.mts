// Tipos de scripts/canal.mjs (para las pruebas).
export interface Platform {
  url: string;
  signature: string;
}
export interface ChannelFile {
  version: string;
  notes: string;
  pub_date: string;
  platforms: Record<string, Platform>;
  kero: { critical: boolean; page: string };
}
export function versionOf(tag: string): string;
export function compare(a: string, b: string): number;
export function keyId(b64: string): string;
export function channelsFor(version: string): string[];
export function replaces(current: string | null, next: string): boolean;
export function notesOf(body: string | null | undefined): string;
export function buildChannel(
  release: { tagName: string; body: string | null; assets: { name: string }[] },
  sigs: Record<string, string>,
  options?: { critical?: boolean; now?: Date },
): ChannelFile;
