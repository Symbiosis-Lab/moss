#!/bin/bash
# Start a local HTTP server for testing auto-updates
#
# Usage:
#   ./serve.sh
#
# Then in another terminal:
#   MOSS_UPDATE_ENDPOINT=http://localhost:8080/latest.json npm run tauri dev
#
# Test scenarios:
#   1. Click "Check for Updates" → should show "Update available (v99.0.0)"
#   2. Edit latest.json version to "0.0.1" → should show "You're up to date"
#   3. Stop this server → should show "Failed to check for updates"

echo "Starting local update server on http://localhost:8080"
echo ""
echo "To test updates, run in another terminal:"
echo "  MOSS_UPDATE_ENDPOINT=http://localhost:8080/latest.json npm run tauri dev"
echo ""
echo "Press Ctrl+C to stop the server"
echo ""

python3 -m http.server 8080
