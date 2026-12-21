#!/usr/bin/env node
// Generates app/settings/sections/geo-paths.ts from world-atlas
// TopoJSON. Run via `pnpm run build-geo-paths`. Output is committed to git so
// runtime has no dep on d3-geo / topojson-client / world-atlas.
//
// Projection: Natural Earth II, fit into 360x180 viewBox.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { feature } from 'topojson-client';
import { geoNaturalEarth1, geoPath, geoGraticule10 } from 'd3-geo';
import countries from 'i18n-iso-countries';
import enLocale from 'i18n-iso-countries/langs/en.json' with { type: 'json' };

countries.registerLocale(enLocale);

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, '..');

const WIDTH = 360;
const HEIGHT = 180;

// Pick the best display name: alias if available, else the standard name.
// The first argument may be a numeric code or an ISO-2 code.
function displayName(codeOrNumeric) {
  const alias = countries.getName(codeOrNumeric, 'en', { select: 'alias' });
  if (alias) return alias;
  return countries.getName(codeOrNumeric, 'en') ?? '';
}

const topoPath = path.join(REPO_ROOT, 'node_modules/world-atlas/countries-110m.json');
const topo = JSON.parse(fs.readFileSync(topoPath, 'utf-8'));
const geo = feature(topo, topo.objects.countries);

const projection = geoNaturalEarth1().fitSize([WIDTH, HEIGHT], geo);
const toPath = geoPath(projection);

const countriesOut = [];
for (const f of geo.features) {
  // world-atlas country IDs are ISO-3166-1 numeric codes (strings like "840")
  const numeric = f.id;
  const iso2 = countries.numericToAlpha2(numeric);
  const name = displayName(numeric);
  const d = toPath(f);
  if (!iso2 || !name || !d) continue;
  countriesOut.push({ iso2, name, d });
}

// Stable sort for reproducible diffs
countriesOut.sort((a, b) => a.iso2.localeCompare(b.iso2));

// Build a full-coverage name table for all ISO-2 codes (including small
// countries not present in the 1:110m topology). Used by the renderer to
// show proper names even when there is no map shape.
const namesAll = countries.getNames('en');
const COUNTRY_NAMES_OUT = {};
for (const iso2 of Object.keys(namesAll).sort()) {
  const n = displayName(iso2);
  if (n) COUNTRY_NAMES_OUT[iso2] = n;
}

const sphere = { type: 'Sphere' };
const oceanPath = toPath(sphere);
const graticulePath = toPath(geoGraticule10());

const tsOut = `/* eslint-disable */
/* THIS FILE IS GENERATED — do not edit by hand.
   Regenerate via \`pnpm run build-geo-paths\`.
   Source: node_modules/world-atlas/countries-110m.json (CC0)
   Projection: Natural Earth II, viewBox ${WIDTH}x${HEIGHT}. */

export const GEO_WIDTH = ${WIDTH};
export const GEO_HEIGHT = ${HEIGHT};

export const OCEAN_PATH = ${JSON.stringify(oceanPath)};
export const GRATICULE_PATH = ${JSON.stringify(graticulePath)};

export interface CountryPath {
  readonly iso2: string;
  readonly name: string;
  readonly d: string;
}

export const COUNTRIES: readonly CountryPath[] = ${JSON.stringify(countriesOut, null, 2)} as const;

export const COUNTRIES_BY_ISO2: Readonly<Record<string, CountryPath>> = Object.freeze(
  Object.fromEntries(COUNTRIES.map((c) => [c.iso2, c])),
);

/** All ISO-2 country codes mapped to their display names (alias-preferring).
 *  Covers ~250 entries including small countries absent from the map topology.
 *  Use this for any label that comes from a raw ISO-2 code (list rows, filter
 *  chips, aria-labels) so that "Singapore" renders instead of "SG". */
export const COUNTRY_NAMES: Readonly<Record<string, string>> = Object.freeze(${JSON.stringify(COUNTRY_NAMES_OUT, null, 2)});
`;

const outPath = path.join(REPO_ROOT, 'app/settings/sections/geo-paths.ts');
fs.writeFileSync(outPath, tsOut);
console.log(`Wrote ${countriesOut.length} countries + ${Object.keys(COUNTRY_NAMES_OUT).length} name entries → ${outPath}`);
