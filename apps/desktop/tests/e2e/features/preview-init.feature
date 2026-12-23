@skip
Feature: Preview Initialization
  As a user opening a site for preview
  I want the preview to successfully initialize
  So that I can view my site content without hanging on loading states

  This feature tests that the preview completes initialization properly
  and doesn't hang indefinitely on "Preparing to compile..." or other loading states.

  Note: Skipped for now due to CI tauri-driver port conflict when running
  multiple feature files in parallel. The tests pass locally.

  Background:
    Given the app is launched with a test site

  @smoke @critical
  Scenario: Preview completes initialization within timeout
    Then the preview should complete initialization within 30 seconds
    And the preview should display site content

  @smoke @critical
  Scenario: Preview shows loading progress during compilation
    Then the preview should show compilation progress
    And the progress should advance beyond initial state

  @smoke @critical
  Scenario: Preview does not hang on loading state
    When I wait for 10 seconds
    Then the preview should not be stuck on loading
