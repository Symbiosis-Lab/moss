Feature: The preview's right-click menu can be dismissed
  moss draws its own menu when you right-click the previewed page. Clicking
  back into that page must make the menu go away.

  It did not, and no cheaper layer could have caught it. The previewed page is
  a separate document inside the shell webview: its mousedown never bubbles
  into the shell, and the window blur that covers a click in another webview
  cannot fire either, because the right-click that opened the menu had already
  moved focus into the iframe. Both halves need two real documents and real
  focus, which is this suite and nothing below it.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @preview @context-menu @critical
  Scenario: Clicking back into the preview closes the menu
    When I right-click inside the preview
    Then the preview context menu should be visible
    When I click inside the preview
    Then the preview context menu should be gone

  @preview @context-menu
  Scenario: Escape typed into the preview closes the menu
    When I right-click inside the preview
    Then the preview context menu should be visible
    When I press Escape inside the preview
    Then the preview context menu should be gone
