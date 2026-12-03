Feature: Multi-Webview Action Panel
  As a user syndicating content
  I want the action panel to appear alongside the preview
  So that I can interact with both simultaneously

  This feature tests the multi-webview behavior when plugins call Tauri commands
  to open/close the browser window. The action panel should appear on the LEFT
  side of the main window, with the preview iframe positioned to the RIGHT.

  IMPORTANT: Opening action panel should NOT change preview mode (desktop/mobile).
  The preview stays in whatever mode it was already in.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  # ========================================
  # Layout Verification Tests (NEW)
  # ========================================

  @multi-webview @layout
  Scenario: Action panel opens - preview mode is preserved
    # Opening action panel should NOT change preview mode
    When a plugin opens the browser with url "https://example.com"
    Then the action panel webview should exist
    And the preview should have action-panel-open class
    And the preview should NOT have mobile-mode class forced

  @multi-webview @layout
  Scenario: Action panel opens - preview iframe positioned correctly
    # Non-overlapping webview layout: native Rust layer positions webviews.
    # CSS --action-panel-width stays at 0px; positioning verified by divider visibility.
    When a plugin opens the browser with url "https://example.com"
    Then the preview iframe should be visible
    And the action panel webview should exist
    And the divider should be visible

  @multi-webview @layout
  Scenario: Action panel closes - preview iframe returns to full width
    Given the action panel is open with url "https://example.com"
    When the action panel is closed
    # Note: action-panel webview still exists after close — prewarm_editor_panel
    # recreates it immediately on the main thread for the next editor open.
    # Verify closure via CSS class and layout instead.
    And the preview should NOT have action-panel-open class
    And the preview iframe left position should be 0

  # ========================================
  # Basic Action Panel Tests
  # ========================================

  @multi-webview @plugin-simulation
  Scenario: Action panel and preview coexist
    # Tests that both webviews are functional and visible
    When a plugin opens the browser with url "https://example.com"
    Then the action panel webview should exist
    And the preview webview should exist
    And both webviews should be visible

  @multi-webview @layout
  Scenario: The open panel follows the window when the window manager resizes it
    Given the action panel is open with url "https://example.com"
    When the window manager resizes the window
    Then the preview fills the content height and the panel spans it below the title bar

  # Draggable Divider Tests

  @multi-webview @divider
  Scenario: Divider appears when action panel opens
    When a plugin opens the browser with url "https://example.com"
    Then the divider should be visible
    # Non-overlapping layout: divider is at left:0 in preview webview,
    # native layer handles positioning. Boundary check removed.

  @multi-webview @divider
  Scenario: Divider hides when action panel closes
    Given the action panel is open with url "https://example.com"
    And the divider should be visible
    When the action panel is closed
    Then the divider should not be visible

  @multi-webview @divider @drag @skip
  Scenario: Dragging divider resizes webviews
    # Skip: Non-overlapping layout — native layer handles positioning,
    # CSS --action-panel-width stays 0px, divider.style.left stays 0.
    # Drag behavior verified by unit tests in divider-snap.test.ts.
    Given the action panel is open with url "https://example.com"
    When I drag the divider to the right by 100 pixels
    Then the action panel should be wider than default

  @multi-webview @divider @drag @skip
  Scenario: Divider respects minimum width constraint
    # Skip: Non-overlapping layout — see above
    Given the action panel is open with url "https://example.com"
    When I drag the divider to position 100
    Then the action panel should have minimum width

  @multi-webview @divider @drag @skip
  Scenario: Divider respects maximum width constraint
    # Skip: Non-overlapping layout — see above
    Given the action panel is open with url "https://example.com"
    When I drag the divider to position 1100
    Then the action panel width should be clamped at or below maximum

  @multi-webview @divider @drag
  Scenario: Drag completes when mouse released over preview area
    # Tests that mouseup over iframe doesn't leave divider stuck in dragging state
    Given the action panel is open with url "https://example.com"
    When I start dragging the divider
    And I move the mouse over the preview iframe area
    And I release the mouse button
    Then the divider should not be in dragging state

  # ========================================
  # Mobile Preview Centering Tests
  # ========================================

  @multi-webview @layout @mobile
  Scenario: Mobile preview is centered when action panel is NOT open
    # When only in mobile mode (no action panel), iframe should be centered
    Given the preview is in mobile mode
    And the action panel is NOT open
    Then the mobile preview iframe should be horizontally centered

  @multi-webview @layout @mobile
  Scenario: Mobile preview is centered in remaining space when action panel IS open
    # Must not sit too far right when the action panel is open
    Given the preview is in mobile mode
    When a plugin opens the browser with url "https://example.com"
    Then the mobile preview iframe should be visible within the viewport
    And the mobile preview iframe should be centered in the remaining space

  @multi-webview @layout @mobile
  Scenario: Mobile preview has iPhone dimensions
    # Height must match the device
    Given the preview is in mobile mode
    Then the mobile preview iframe should have iPhone dimensions

  # ========================================
  # Action Panel Height Tests
  # ========================================

  @multi-webview @layout @plugin-height
  Scenario: Action panel is full height below titlebar
    # No gap between panel top and title bar
    When a plugin opens the browser with url "https://example.com"
    Then the action panel should start at the titlebar height
    And the action panel should extend to the window bottom
    And the divider should align with the action panel right edge

  # ========================================
  # Titlebar Height Tests
  # ========================================

  @multi-webview @layout @titlebar
  Scenario: Titlebar has correct height
    # Titlebar height should be 48px (matches --moss-titlebar-height in tokens.css
    # and TITLEBAR_HEIGHT in ../../crates/moss-desktop/src/system/utils.rs)
    Then the titlebar height CSS variable should be 48

  @multi-webview @layout @titlebar @divider-alignment
  Scenario: Titlebar divider aligns with webview divider
    # The titlebar divider (between plugin title and navigation) should align
    # vertically with the webview divider below it
    When a plugin opens the browser with url "https://example.com"
    Then the titlebar divider should align with the webview divider
    And the titlebar divider should have full titlebar height

  # ========================================
  # Fullscreen Mode Tests
  # Note: Uses simulated fullscreen (CSS class) for CI compatibility
  # ========================================

  @multi-webview @layout @fullscreen
  Scenario: Fullscreen mode preserves titlebar
    # Titlebar should still be visible in fullscreen mode (48px height preserved)
    When the window enters fullscreen mode
    Then the titlebar height CSS variable should be 48
    And the divider should start at the titlebar height

  @multi-webview @layout @fullscreen
  Scenario: Action panel positioned below titlebar in fullscreen
    Given the window is in fullscreen mode
    When a plugin opens the browser with url "https://example.com"
    Then the action panel should start at the titlebar height
