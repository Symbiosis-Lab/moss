Feature: A new page in the preview
  # A new page is an empty
  # `untitled.md` until it has a title, then it is renamed. This file's session
  # runs with the file watcher blind and the sweep out of reach (wdio.conf.ts),
  # so the renamed page is built only if the rename asks for its own rebuild.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully
    And the editor panel is open

  @new-page
  Scenario: A new page given its title at once shows in the preview while it is empty
    When I create a new page and title it "Quiet Harbour Notes"
    Then the page "Quiet Harbour Notes.md" should exist with no text
    And the preview should show "Quiet Harbour Notes" at "/quiet-harbour-notes/" within 10 seconds
