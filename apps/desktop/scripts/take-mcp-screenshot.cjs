#!/usr/bin/env node
/**
 * Take a screenshot using the moss MCP socket
 *
 * Usage: node scripts/take-mcp-screenshot.js [output-file] [window-label]
 *
 * Examples:
 *   node scripts/take-mcp-screenshot.js /tmp/screenshot.jpg main
 *   node scripts/take-mcp-screenshot.js ./screenshots/globe-spinner.jpg main
 *
 * Environment variables:
 *   MOSS_MCP_SOCKET - Path to the moss MCP socket (default: auto-detect from /tmp/moss-mcp-*.sock)
 */

const net = require('net');
const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

// Parse command line arguments
const outputFile = process.argv[2] || '/tmp/moss-screenshot.jpg';
const windowLabel = process.argv[3] || 'main';

// Find the moss MCP socket
let socketPath = process.env.MOSS_MCP_SOCKET;

if (!socketPath) {
  // Auto-detect socket from /tmp
  const sockets = execSync('ls /tmp/moss-mcp-*.sock 2>/dev/null || true')
    .toString()
    .trim()
    .split('\n')
    .filter(Boolean);

  if (sockets.length === 0) {
    console.error('Error: No moss MCP socket found. Is moss running with MCP enabled?');
    console.error('Start moss with: ./scripts/moss-test.sh <folder>');
    process.exit(1);
  }

  if (sockets.length > 1) {
    console.error('Warning: Multiple moss sockets found:', sockets);
    console.error('Using the first one. Set MOSS_MCP_SOCKET to specify which to use.');
  }

  socketPath = sockets[0];
}

console.log(`Using socket: ${socketPath}`);
console.log(`Window label: ${windowLabel}`);
console.log(`Output file: ${outputFile}`);

// Ensure output directory exists
const outputDir = path.dirname(outputFile);
if (!fs.existsSync(outputDir)) {
  fs.mkdirSync(outputDir, { recursive: true });
}

// Connect to the socket
const client = net.createConnection(socketPath, () => {
  console.log('Connected to moss MCP socket');

  // Send take_screenshot command
  const command = {
    command: 'take_screenshot',
    payload: { window_label: windowLabel }
  };

  client.write(JSON.stringify(command) + '\n');
});

let buffer = '';

client.on('data', (data) => {
  buffer += data.toString();

  // Check if we have a complete JSON response
  try {
    const response = JSON.parse(buffer);

    if (response.success && response.data) {
      // Extract base64 data from data URL
      const dataStr = typeof response.data === 'string' ? response.data : response.data.data || response.data;
      const base64Data = dataStr.replace(/^data:image\/jpeg;base64,/, '');

      // Save to file
      fs.writeFileSync(outputFile, base64Data, 'base64');

      const stats = fs.statSync(outputFile);
      console.log(`✅ Screenshot saved: ${outputFile} (${(stats.size / 1024).toFixed(1)} KB)`);

      client.end();
      process.exit(0);
    } else {
      console.error('❌ Screenshot failed:', response.error || 'Unknown error');
      console.error('Full response:', JSON.stringify(response));
      client.end();
      process.exit(1);
    }
  } catch (e) {
    // Not a complete JSON yet, wait for more data
  }
});

client.on('error', (err) => {
  console.error('Socket error:', err.message);
  process.exit(1);
});

client.on('end', () => {
  console.log('Disconnected from socket');
});

// Timeout after 10 seconds
setTimeout(() => {
  console.error('Timeout waiting for screenshot');
  client.end();
  process.exit(1);
}, 10000);
