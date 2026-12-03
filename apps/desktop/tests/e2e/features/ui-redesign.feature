Feature: UI Redesign - Publication Panel
  The publication panel should display the website button as primary.
  Right-clicking a channel button opens a centered settings modal at that
  channel's section; the pill's persistent gear is the primary settings entry.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @ui-redesign @critical
  Scenario: Website button is marked as primary
    Then the website button should have the "primary" class

  @ui-redesign
  Scenario: Website button is an honest toggle
    # The old sole-channel special case (click = settings shortcut, neutral
    # visuals) was removed with the corner 3-dot: the pill's persistent gear
    # owns the settings entry, so clicking the website button always toggles.
    Then the website button should have the "enabled" class
    When I click the website button main area
    Then the website button should not have the "enabled" class
    When I click the website button main area
    Then the website button should have the "enabled" class

  @ui-redesign
  Scenario: Right-clicking the website button opens settings modal
    When I right-click the website button
    Then the settings panel should be visible
    And the website button should have the "settings-active" class

  @ui-redesign @critical
  Scenario: Settings modal opens and can be closed
    When I right-click the website button
    Then the settings panel should be visible
    When I click the settings panel close button
    Then the settings modal should not be visible

  @ui-redesign @critical
  Scenario: Website settings opens to Domain section
    When I right-click the website button
    Then the settings panel should contain "Domain"

  @ui-redesign
  Scenario: Syndicator buttons are disabled when not on article
    Given I navigate to a non-article page
    Then syndicator buttons should have the "syndicator-disabled" class
    And syndicator buttons should be disabled
    But the website button should not be disabled
