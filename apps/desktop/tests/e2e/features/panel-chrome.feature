Feature: The browser panel's toolbar
  The toolbar over the browser panel shows the address the page is at and
  reloads it.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @browser-panel @panel-chrome
  Scenario: Reload after a failed load shows the page again
    Given the browser panel's page failed to load
    When the person presses the toolbar's Reload
    Then the reloaded page is shown in the panel

  @browser-panel @panel-chrome
  Scenario: The address follows the page's own history changes
    Given the browser panel shows a page
    When the page changes its address with history.pushState
    Then the toolbar's address names the new path
