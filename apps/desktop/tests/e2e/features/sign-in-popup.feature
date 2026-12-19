Feature: Sign-in pop-ups in the browser panel
  A platform's sign-in page opens a pop-up for "Continue with Google" or
  "Sign in with Apple", and the provider answers it through window.opener.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @browser-panel @sign-in-popup
  Scenario: A pop-up opened from the panel answers its opener and closes with the panel
    Given the browser panel shows a sign-in page that opens a pop-up
    When the person presses the page's pop-up sign-in button
    Then the page in the panel receives the pop-up's answer
    And closing the panel closes the pop-up
