# Testing Auto-Updates Locally

This directory contains mock files for testing the auto-update functionality during development.

## Quick Start

1. **Temporarily update the endpoint** in `crates/moss-desktop/tauri.conf.json`:
   ```json
   "updater": {
     "endpoints": [
       "http://localhost:8080/latest.json"
     ],
     ...
   }
   ```

2. **Start the local update server:**
   ```bash
   cd tests/updates
   ./serve.sh
   # Or: python3 -m http.server 8080
   ```

3. **Run the app:**
   ```bash
   npm run tauri dev
   ```

4. **Test the update flow:**
   - Click "Check for Updates" in the moss menu
   - Should show "Update available (v99.0.0)"

5. **Revert the endpoint change** when done testing:
   ```json
   "updater": {
     "endpoints": [
       "https://github.com/Symbiosis-Lab/moss/releases/latest/download/latest-v2.json"
     ],
     ...
   }
   ```

## Test Scenarios

| Scenario | Setup | Expected Result |
|----------|-------|-----------------|
| Update available | `latest.json` version = "99.0.0" | Toast: "Update available (v99.0.0)" |
| No update | Edit `latest.json` version to "0.0.1" | Toast: "You're up to date" |
| Network error | Stop the local server | Toast: "Failed to check for updates" |
| Malformed JSON | Break the JSON syntax | Toast: "Failed to check for updates" |

## Files

- `latest.json` - Mock update manifest (edit version to test different scenarios)
- `serve.sh` - Convenience script to start the local HTTP server
- `mock-bundle.app.tar.gz` - Placeholder (download will fail, which is expected for testing)

## Notes

- The signature in `latest.json` is invalid, so actual installation will fail
- This is intentional - we're testing the check and notification flow, not actual installation
- Remember to revert the endpoint change in tauri.conf.json before committing!
