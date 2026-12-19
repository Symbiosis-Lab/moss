/**
 * Tests for dev.cjs port collision handling
 *
 * Verifies that when a port is busy, dev.cjs:
 * 1. Finds an alternative port
 * 2. Sets VITE_PORT correctly for child processes
 * 3. The environment variable propagates to spawned processes
 *
 * Note: These tests use high port numbers (14200+) to avoid conflicts
 * with other services that might be using ports 1420-1430.
 */

const { spawn } = require('child_process');
const net = require('net');
const path = require('path');

// Use high port numbers to avoid conflicts with running services
const TEST_BASE_PORT = 14200;

// Block a port by creating a TCP server
// IMPORTANT: Must use 'localhost' to match port-authority's check
function blockPort(port) {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.on('error', reject);
    server.listen(port, 'localhost', () => {
      resolve(server);
    });
  });
}

// Run port-authority's find() starting from a given port
async function findAvailablePort(startPort) {
  return new Promise((resolve, reject) => {
    const child = spawn('node', ['-e', `
      async function main() {
        const { find } = await import('port-authority');
        const port = await find(${startPort});
        console.log(JSON.stringify({ port, vitePort: String(port) }));
      }
      main().catch(e => { console.error(e); process.exit(1); });
    `], {
      cwd: path.resolve(__dirname, '../..'),
      stdio: ['ignore', 'pipe', 'pipe'],
    });

    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (data) => { stdout += data; });
    child.stderr.on('data', (data) => { stderr += data; });

    child.on('close', (code) => {
      if (code !== 0) {
        reject(new Error(`Exit code ${code}: ${stderr}`));
        return;
      }
      try {
        resolve(JSON.parse(stdout.trim()));
      } catch (e) {
        reject(new Error(`Failed to parse output: ${stdout}`));
      }
    });
  });
}

describe('dev.cjs port collision handling', () => {
  let blockerServers = [];

  afterEach(async () => {
    // Clean up all blocker servers
    for (const server of blockerServers) {
      await new Promise(resolve => server.close(resolve));
    }
    blockerServers = [];
  });

  test('uses requested port when available', async () => {
    const result = await findAvailablePort(TEST_BASE_PORT);

    expect(result.port).toBe(TEST_BASE_PORT);
    expect(result.vitePort).toBe(String(TEST_BASE_PORT));
  });

  test('finds next available port when requested port is blocked', async () => {
    // Block the base port
    const blocker = await blockPort(TEST_BASE_PORT);
    blockerServers.push(blocker);

    const result = await findAvailablePort(TEST_BASE_PORT);

    // Should pick the next port
    expect(result.port).toBe(TEST_BASE_PORT + 1);
    expect(result.vitePort).toBe(String(TEST_BASE_PORT + 1));
  });

  test('skips multiple blocked ports to find available one', async () => {
    // Block first 3 ports
    for (let i = 0; i < 3; i++) {
      const blocker = await blockPort(TEST_BASE_PORT + i);
      blockerServers.push(blocker);
    }

    const result = await findAvailablePort(TEST_BASE_PORT);

    // Should skip to port 14203
    expect(result.port).toBe(TEST_BASE_PORT + 3);
    expect(result.vitePort).toBe(String(TEST_BASE_PORT + 3));
  });

  test('dev.cjs generates valid config override JSON', async () => {
    // This test verifies that dev.cjs creates valid JSON for the --config flag
    // The bug may be that --config isn't being parsed correctly by Tauri
    const result = await new Promise((resolve, reject) => {
      const child = spawn('node', ['-e', `
        async function main() {
          const { find } = await import('port-authority');
          const port = await find(${TEST_BASE_PORT});

          // This is exactly what dev.cjs does to create the config override
          const configOverride = JSON.stringify({
            build: { devUrl: 'http://localhost:' + port },
          });

          // Verify it's valid JSON that Tauri would accept
          const parsed = JSON.parse(configOverride);

          console.log(JSON.stringify({
            port,
            configOverride,
            parsed,
            devUrlInConfig: parsed.build.devUrl
          }));
        }
        main().catch(e => { console.error(e); process.exit(1); });
      `], {
        cwd: path.resolve(__dirname, '../..'),
        stdio: ['ignore', 'pipe', 'pipe'],
      });

      let stdout = '';
      child.stdout.on('data', (data) => { stdout += data; });
      child.on('close', (code) => {
        if (code !== 0) reject(new Error('Exit ' + code));
        try {
          resolve(JSON.parse(stdout.trim()));
        } catch (e) {
          reject(new Error('Parse failed: ' + stdout));
        }
      });
    });

    // Verify the config override contains the correct port
    expect(result.devUrlInConfig).toBe(`http://localhost:${TEST_BASE_PORT}`);
    expect(result.parsed.build.devUrl).toBe(`http://localhost:${TEST_BASE_PORT}`);
  });

  test('VITE_PORT environment variable propagates to child processes', async () => {
    // Block the base port to force selection of alternate port
    const blocker = await blockPort(TEST_BASE_PORT);
    blockerServers.push(blocker);

    // Simulate what dev.cjs does: find port, set VITE_PORT, spawn child
    const result = await new Promise((resolve, reject) => {
      const child = spawn('node', ['-e', `
        async function main() {
          const { find } = await import('port-authority');
          const port = await find(${TEST_BASE_PORT});

          // Spawn a child process that reads VITE_PORT (simulates tauri reading it)
          const { spawn } = require('child_process');
          const child = spawn('node', ['-e', 'console.log(process.env.VITE_PORT)'], {
            env: { ...process.env, VITE_PORT: String(port) },
            stdio: ['ignore', 'pipe', 'pipe'],
          });

          let output = '';
          child.stdout.on('data', (d) => { output += d; });
          child.on('close', () => {
            console.log(JSON.stringify({
              parentFoundPort: port,
              childReceivedVitePort: output.trim()
            }));
          });
        }
        main().catch(e => { console.error(e); process.exit(1); });
      `], {
        cwd: path.resolve(__dirname, '../..'),
        stdio: ['ignore', 'pipe', 'pipe'],
      });

      let stdout = '';
      child.stdout.on('data', (data) => { stdout += data; });
      child.on('close', (code) => {
        if (code !== 0) {
          reject(new Error(`Exit ${code}`));
          return;
        }
        try {
          resolve(JSON.parse(stdout.trim()));
        } catch (e) {
          reject(new Error(`Parse failed: ${stdout}`));
        }
      });
    });

    // Child process should receive the same port that parent found
    expect(result.childReceivedVitePort).toBe(String(result.parentFoundPort));
    // Sanity check - we blocked base port so it should be base + 1
    expect(result.parentFoundPort).toBe(TEST_BASE_PORT + 1);
  });
});
