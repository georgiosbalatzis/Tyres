import { type APIRequestContext, expect } from '@playwright/test';

export const BASE = '/Tyres/';
export const SEPANG = `${BASE}2026/sepang/`;

export interface ManifestRace {
  id: string;
  slug: string;
  season: number;
  round: number | null;
  name: string;
}

export interface Manifest {
  schemaVersion: number;
  latest: string | null;
  years: { year: number; races: ManifestRace[] }[];
}

export interface RaceRecord {
  schemaVersion: number;
  id: string;
  season: number;
  round: number | null;
  slug: string;
  race: { name: string };
  circuit: { lengthKm: number | null };
  compounds: { raceLabel: string; compound: string }[] | null;
  validation: { status: 'verified' | 'transcribed' | 'needs-review' | 'fixture' };
}

/** Read the served dataset, so latest-race checks survive new preview publications. */
export async function publishedLatest(request: APIRequestContext) {
  const response = await request.get(`${BASE}data/manifest.json`);
  expect(response.ok()).toBe(true);
  const manifest = (await response.json()) as Manifest;
  expect(manifest.schemaVersion).toBe(1);
  expect(manifest.latest).not.toBeNull();
  const summary = manifest.years.flatMap((y) => y.races).find((r) => r.id === manifest.latest);
  expect(summary).toBeDefined();
  const recordResponse = await request.get(`${BASE}data/races/${manifest.latest}.json`);
  expect(recordResponse.ok()).toBe(true);
  const record = (await recordResponse.json()) as RaceRecord;
  expect(record.id).toBe(manifest.latest);
  return { manifest, record };
}
