Feature: Starting moss again brings its window back
  A second start reaches the running app through the single-instance plugin.
  With nothing to open, it shows the window that is already there, as it
  would be if moss had been started for the first time.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  Scenario: A bare second start restores a minimized window and focuses it
    When the window is minimized
    And moss is started again with nothing to open
    Then the window is shown and focused

  # Runs last: it closes the site.
  Scenario: A bare second start restores a minimized launcher and focuses it
    When the site is closed and the launcher is minimized
    And moss is started again with nothing to open
    Then the launcher is shown and focused
