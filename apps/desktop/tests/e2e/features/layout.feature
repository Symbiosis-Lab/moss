Feature: Preview Window Layout
  The preview webview should fill the window correctly on initial load.
  This test catches layout bugs where the webview is offset from position (0,0)
  or doesn't fill the full window size.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @layout @critical
  Scenario: Preview webview starts at correct position
    Then the preview webview should be at position 0,0
    And the preview webview size should be positive
    And the content should start at the left edge of the window

  @layout @critical
  Scenario: Opening the editor tiles it beside the preview
    # Each webview reports its own size, so this sees what the native layer
    # actually did. A Linux child webview packed into a GtkBox takes the whole
    # window width whatever bounds moss gives it.
    When I open the editor
    Then the editor webview should leave the preview room beside it
    And the preview webview should be as tall as the editor
    And the preview is drawn beside the editor
    And the editor stays beside the preview once the open morph settles

  @layout @navigation
  Scenario: Navigation pill is centered on the preview midpoint
    # The nav-pill-center change (see
    # apps/desktop/app/style.css)
    # absolutely-positions the nav pill at --moss-safe-center-x:
    # the horizontal center of the preview area (window width
    # minus the right control-column reservation). The pill must
    # align with the preview midpoint, not the window midpoint,
    # so that it reads as chrome for the content, not for the
    # channel column.
    Then the navigation pill should be centered on the preview midpoint

  @layout @navigation
  Scenario: Mobile preview frame shares the nav pill's center
    # Invariant I1 applies to every preview-centered element:
    # nav pill and mobile phone frame both resolve to the same
    # horizontal center. They must agree to within 1 pixel so
    # the pill reads as chrome for the phone in mobile mode.
    When the user toggles to mobile preview mode
    Then the nav pill and the mobile preview frame should share a horizontal center
