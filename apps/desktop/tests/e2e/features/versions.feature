Feature: Versions in the editor body
  # Versions is a mode of the editor body, entered from a tree row's context
  # menu inside the editor webview. The list takes the
  # place of the document under the heading; "‹ Editor" puts the document
  # back. An earlier route asked the main window's panel manager to switch
  # views, and from the tree — a different webview — that call found nothing
  # registered and did nothing, which no jsdom test could see: the
  # composition across the two webviews is what only this layer sees. Screen
  # composition itself is pinned in
  # app/editor/__tests__/editor-main-versions.test.ts; only the
  # click-through is here.
  #
  # Versions mode
  # replaces the breadcrumb with its own title bar, while the tree itself hides.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully
    And the editor panel is open
    And the file tree is parked at minimum height
    When I drag the file-tree divider down by 200 pixels
    And I release the file-tree divider

  @file-tree @versions
  Scenario: "Versions…" on a page lists its versions, hides the tree, and "‹ Editor" returns
    When I right-click the tree row "about.md"
    And I choose "Versions…"
    Then the editor body should show the Versions list headed "about.md"
    And the tree row "about.md" should be hidden by Versions mode
    When I go back to the editor from Versions
    Then the editor body should show the document again

  @file-tree @versions
  Scenario: "Versions…" on the root lists the site's versions
    When I right-click the tree row ""
    And I choose "Versions…"
    Then the editor body should show the Site versions list

  @file-tree @versions @screenshots
  Scenario: Screenshots of the three screens at the panel floor and wider
    # Self-skips unless MOSS_E2E_SHOTS names a directory to write into; the
    # PNGs are for a human to react to, never an assertion.
    Given screenshots are wanted
    When I set the action panel width to 390 pixels
    And I right-click the tree row "about.md"
    And I choose "Versions…"
    Then the editor body should show the Versions list headed "about.md"
    When I save a screenshot of the editor as "page-list-390"
    And I save a version named "Before the e2e run"
    And I open the first version in the list
    And I save a screenshot of the editor as "page-version-390"
    When I go back to the editor from Versions
    And I right-click the tree row ""
    And I choose "Versions…"
    Then the editor body should show the Site versions list
    When I save a screenshot of the editor as "site-list-390"
    And I go back to the editor from Versions
    And I set the action panel width to 560 pixels
    And I right-click the tree row "about.md"
    And I choose "Versions…"
    And I save a screenshot of the editor as "page-list-560"
    And I open the first version in the list
    And I save a screenshot of the editor as "page-version-560"
    When I go back to the editor from Versions
    And I right-click the tree row ""
    And I choose "Versions…"
    And I save a screenshot of the editor as "site-list-560"
