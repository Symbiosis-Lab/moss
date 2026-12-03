/**
 * A throwaway plugin registry for the registry-client spec.
 *
 * Serves what the live registry serves — `index.json`, `revoked.json` and the
 * artifacts the index points at — from memory, on the port the binary was
 * built to look at (`MOSS_REGISTRY_ORIGIN`, set at compile time by
 * `scripts/e2e-local.sh` and pr.yml's `build-app`). The spec mutates it
 * between steps: publish a newer version, withdraw one. Nothing here touches
 * the network.
 *
 * Serials start at the current Unix time so every run outranks whatever the
 * box's app-data cache remembers from the last one; the client refuses a
 * serial that went backwards, and a fixture that replayed a fixed serial
 * would be refused on the second run and pass on the first.
 */

import * as fs from "node:fs";
import * as http from "node:http";
import * as path from "node:path";
import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { fileURLToPath } from "node:url";

const FIXTURES = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../fixtures/registry");

/** Must match the origin baked into the binary. */
export const PORT = 4478;
export const ORIGIN = `http://127.0.0.1:${PORT}/moss-registry`;

/**
 * The fixture's signing key. moss accepts a catalog only with a minisign
 * signature beside it; a binary built with `MOSS_REGISTRY_PUBKEY` (honoured only
 * beside `MOSS_REGISTRY_ORIGIN`) verifies with this key instead of the
 * registry's. The seed is public on purpose: the key signs nothing but this
 * fixture, and no shipped binary trusts it.
 */
const SEED = createHash("sha256").update("moss e2e registry fixture").digest();
const SECRET = createPrivateKey({ key: Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), SEED]), format: "der", type: "pkcs8" });
const PUBLIC = createPublicKey(SECRET).export({ format: "der", type: "spki" }).subarray(-32);
const KEY_ID = createHash("sha256").update(PUBLIC).digest().subarray(0, 8);
/** The `MOSS_REGISTRY_PUBKEY` line `scripts/e2e-local.sh` builds with. */
export const FIXTURE_PUBKEY = Buffer.concat([Buffer.from("Ed"), KEY_ID, PUBLIC]).toString("base64");

/** A minisign signature of `body`, in its prehashed (`ED`) form. */
function minisig(body: string): string {
  const signature = sign(null, createHash("blake2b512").update(body).digest(), SECRET);
  const trusted = "moss e2e registry fixture";
  const global = sign(null, Buffer.concat([signature, Buffer.from(trusted)]), SECRET);
  return [
    "untrusted comment: moss e2e registry fixture",
    Buffer.concat([Buffer.from("ED"), KEY_ID, signature]).toString("base64"),
    `trusted comment: ${trusted}`,
    global.toString("base64"),
    "",
  ].join("\n");
}

/** A build that pins keys installs nothing while the index or the kill list carries no expiry. */
const expiry = () => new Date(Date.now() + 86_400_000).toISOString();

export const PLUGIN_ID = "e2e-hook-plugin";
/** The fixture plugins, each an archive per version under `tests/fixtures/registry`. */
const PLUGINS: Record<string, { display_name: string; capabilities: string[] }> = {
  [PLUGIN_ID]: { display_name: "E2E Hook Plugin", capabilities: ["process"] },
  "e2e-settings-plugin": { display_name: "E2E Settings Plugin", capabilities: [] },
};

interface Published {
  version: string;
  bytes: Buffer;
  sha256: string;
}

export class RegistryFixture {
  private server: http.Server | null = null;
  private serial = Math.floor(Date.now() / 1000);
  private published = new Map<string, Published>();
  private revocations: Array<{ id: string; versions: string[]; reason: string }> = [];
  /** How many times each document has been served, for "the app has re-read it" waits. */
  readonly served = { index: 0, revoked: 0 };
  private lastIndex: string | null = null;
  private lastRevoked: string | null = null;

  async start(): Promise<void> {
    if (this.server) return;
    this.server = http.createServer((req, res) => this.handle(req, res));
    await new Promise<void>((resolve, reject) => {
      this.server!.once("error", reject);
      this.server!.listen(PORT, "127.0.0.1", resolve);
    });
  }

  async stop(): Promise<void> {
    const server = this.server;
    this.server = null;
    if (server) await new Promise<void>((resolve) => server.close(() => resolve()));
  }

  /** Make `version` the one entry for plugin `id`. Bumps the serial. */
  publish(version: string, id: string = PLUGIN_ID): void {
    if (!PLUGINS[id]) throw new Error(`the fixture knows ${Object.keys(PLUGINS).join(", ")}, not ${id}`);
    const bytes = fs.readFileSync(path.join(FIXTURES, `${id}-${version}.zip`));
    this.published.set(id, { version, bytes, sha256: createHash("sha256").update(bytes).digest("hex") });
    this.serial += 1;
  }

  /** Withdraw `version`. Bumps the serial; the index is unchanged. */
  revoke(version: string, reason: string): void {
    this.revocations.push({ id: PLUGIN_ID, versions: [version], reason });
    this.serial += 1;
  }

  private index(): string {
    const entries: object[] = [...this.published].map(([id, p]) => ({
      type: "plugin",
      id,
      display_name: PLUGINS[id]!.display_name,
      version: p.version,
      description: "Registry e2e fixture",
      capabilities: PLUGINS[id]!.capabilities,
      download_url: `${ORIGIN}/${id}-${p.version}.zip`,
      sha256: p.sha256,
      size_bytes: p.bytes.length,
    }));
    // A theme entry, so the run pins that an entry type this client does not
    // know is skipped rather than fatal (forward compat).
    entries.push({
      type: "theme",
      id: "e2e-theme",
      display_name: "E2E Theme",
      version: "1.0.0",
      download_url: `${ORIGIN}/e2e-theme-1.0.0.zip`,
      sha256: "00",
    });
    return JSON.stringify({ schema_version: 1, serial: this.serial, expires: expiry(), entries });
  }

  private revoked(): string {
    return JSON.stringify({ schema_version: 1, serial: this.serial, expires: expiry(), revocations: this.revocations });
  }

  private handle(req: http.IncomingMessage, res: http.ServerResponse): void {
    const url = req.url ?? "";
    const json = (body: string) => {
      res.writeHead(200, { "content-type": "application/json", "cache-control": "no-store" });
      res.end(body);
    };
    if (url === "/moss-registry/index.json") {
      this.served.index += 1;
      this.lastIndex = this.index();
      return json(this.lastIndex);
    }
    if (url === "/moss-registry/revoked.json") {
      this.served.revoked += 1;
      this.lastRevoked = this.revoked();
      return json(this.lastRevoked);
    }
    // The signature is of the bytes just served: the index's expiry moves with the clock.
    if (url === "/moss-registry/index.json.minisig") return void res.end(minisig(this.lastIndex ?? this.index()));
    if (url === "/moss-registry/revoked.json.minisig") return void res.end(minisig(this.lastRevoked ?? this.revoked()));
    const artifact = url.match(/^\/moss-registry\/([a-z0-9-]+)-([\d.]+)\.zip$/);
    const served = artifact && this.published.get(artifact[1]!);
    if (served && served.version === artifact[2]) {
      res.writeHead(200, { "content-type": "application/zip", "content-length": served.bytes.length });
      return void res.end(served.bytes);
    }
    res.writeHead(404);
    res.end();
  }
}
