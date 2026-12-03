# E2E Testing

## Overview

Tauri E2E tests use [WebDriverIO](https://webdriver.io/) with [tauri-driver](https://crates.io/crates/tauri-driver). These tests require a Linux environment with GTK/WebKit libraries.

> **Reference**: [Tauri WebDriver Testing](https://tauri.app/develop/tests/webdriver/)

## Platform Support

Per the [Tauri WebDriver documentation](https://tauri.app/develop/tests/webdriver/):

| Platform | Supported | Notes                                                            |
| -------- | --------- | ---------------------------------------------------------------- |
| Linux    | Yes       | Requires `WebKitWebDriver` (Debian: `webkit2gtk-driver` package) |
| Windows  | Yes       | Requires Microsoft Edge Driver matching Windows Edge version     |
| macOS    | **No**    | No WKWebView driver tool available                               |

Since our team uses macOS for development, we rely on GitHub CI for E2E testing.

## Running E2E Tests

### Option 1: GitHub CI (Recommended)

E2E tests run automatically on pull requests via GitHub Actions.

- Workflow: `.github/workflows/pr.yml` (jobs `build-app`, `e2e-cli`, `e2e-wdio`)
- Uses Ubuntu runner with native Xvfb
- No local setup required

Just push your changes and the tests will run automatically.

### Option 2: Local Docker (Intel Linux only)

The Docker image is built for `linux/amd64` architecture and is primarily used by CI.

**Not recommended for:**
- **Apple Silicon Macs** - Rosetta emulation causes WebKit/GUI instability
- **Windows** - WSL2 may work but is untested

**May work on:**
- Intel Linux machines
- Intel Macs (untested)

```bash
# Only if you're on Intel Linux:
docker pull ghcr.io/symbiosis-lab/moss-e2e:latest
npm run test:e2e:docker
```

## Why CI for E2E Testing?

Tauri's WebDriver testing supports Windows and Linux, but **NOT macOS** (no WKWebView driver). The Docker image requires `linux/amd64` architecture because WebKit2GTK is only available for x86_64.

**For macOS developers**: Push your changes and let GitHub CI run the tests. This is the recommended workflow.

## CI Workflows

### 1. E2E Tests (`.github/workflows/pr.yml` (jobs `build-app`, `e2e-cli`, `e2e-wdio`))

Runs E2E tests on every pull request.

- **Platform**: Ubuntu with Xvfb virtual display
- **Command**: `npm run test:e2e:ci`
- **Trigger**: Pull requests

### 2. E2E Docker Image (`.github/workflows/e2e-image.yml`)

Builds and pushes the E2E Docker image to GitHub Container Registry.

- **Image**: `ghcr.io/symbiosis-lab/moss-e2e:latest`
- **Trigger**: Changes to `crates/moss-desktop/`, `src/`, `tests/e2e/`, or `package*.json`
- **Branch**: `develop`

## Test Structure

```
tests/e2e/
├── features/           # Cucumber feature files (.feature)
├── step-definitions/   # Step implementations (.ts)
├── helpers/            # Test utilities
├── wdio.conf.ts        # WebDriverIO configuration
└── README.md           # This file
```

## Writing Tests

Tests use Cucumber (Gherkin) syntax:

```gherkin
Feature: Preview functionality

  Scenario: User sees preview content
    Given the app is running
    When I open the preview
    Then I should see the rendered content
```

Step definitions in TypeScript:

```typescript
Given("the app is running", async function () {
  // Switch to the main app window
  await browser.switchToWindow(mainWindowHandle);
});
```

## Troubleshooting

### "invalid session id" errors

If tests fail with "invalid session id" after the first scenario, this indicates a stale WebDriver session. The test hooks should handle this automatically, but if issues persist:

1. Ensure `mainWindowHandle` is reset in the `After` hook
2. Check that `Before` hook has try-catch for stale handle recovery

### Tests timing out

The preview iframe may take time to load. Tests include polling with configurable timeouts:

```typescript
await browser.waitUntil(async () => (await getPreviewFrame()) !== null, {
  timeout: 30000,
  interval: 1000,
});
```

### Docker image not found

If `npm run test:e2e:local` fails because the image doesn't exist:

1. Ensure you're authenticated to GitHub Container Registry
2. Pull the image manually: `docker pull ghcr.io/symbiosis-lab/moss-e2e:latest`
3. If the image doesn't exist yet, trigger the CI workflow or wait for a merge to develop

### Docker issues on Apple Silicon

Docker E2E tests **do not work** on Apple Silicon Macs. Use GitHub CI instead. See "Option 2" above for details.
