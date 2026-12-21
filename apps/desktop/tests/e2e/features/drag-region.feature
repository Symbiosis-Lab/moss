Feature: Window drag regions (allowlist)
  Only bare titlebar chrome should move the OS window. The interactive chrome —
  the nav pill (address bar) and the advisory / progress surface that lives in
  the pill cluster — must NEVER drag the window. That was a bug which regressed
  repeatedly under the old -webkit-app-region denylist + JS startDragging handler;
  the allowlist model (data-tauri-drag-region on the exact bare surfaces only)
  makes it impossible by construction, and this scenario guards it in the real app.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @drag-region @critical
  Scenario: The titlebar moves the window but the nav pill and advisory cluster do not
    Then the "#moss-titlebar" element should be a window drag region
    And the ".moss-nav-pill" element should not be a window drag region
    And the ".moss-pill-cluster" element should not be a window drag region

  @drag-region
  Scenario: The bare structural titlebar strips stay draggable
    Then the ".moss-titlebar-traffic-light-space" element should be a window drag region
    And the "#moss-titlebar-plugin-section" element should be a window drag region
