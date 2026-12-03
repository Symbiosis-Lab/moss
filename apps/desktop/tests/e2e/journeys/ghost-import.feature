Feature: Bring a site in through each import door, in the real window
  # The door, Ghost's own sign-in page in the panel, WebKitGTK's cookie jar,
  # the panel's navigation guard, the export, the import into a new folder,
  # the readers' handoff and the session's end, in one run of the release app
  # against a throwaway Ghost whose admin is on a second origin. The native
  # test ghost_live_journey covers the same chain with the panel replaced;
  # only this layer sees the webview. Then every door (the launcher, the file
  # tree, the onboarding card and Ghost) is held to one signal at each end of
  # an import: the progress panel's row while it runs, one result, and one
  # notice when the import's task fails. Run with ghost-import.conf.ts.

  Scenario: the door recognises Ghost, the person signs in on Ghost's page, and the site and its readers come in
    Given the test Ghost has a post whose three images its host serves slowly
    And the launcher's import door shows the test Ghost's address
    When I continue
    Then the door names the site as Ghost and the admin host where sign-in opens
    When I bring it in to a new folder
    Then Ghost's own sign-in page opens in the panel on the admin host
    And the panel refuses to leave the admin's origin
    When I sign in on Ghost's page
    Then WebKit holds Ghost's session cookie for the admin host
    And the progress panel shows the import's row while its images download, and nothing else speaks
    And the site's posts are imported into the new folder
    And the progress panel showed the import's row, which ended with no notice
    And the folder's readers are waiting, and the count is shown
    And no other toast spoke for the import
    And Ghost's session is ended

  Scenario: the launcher door: the panel's row while the import runs, and the opened folder is the result
    Given the test site holds its page "launcher-ok" until released
    When I import "launcher-ok" from the launcher into the new folder "site-ok"
    Then the progress panel shows the import running, and nothing else speaks
    When the page is released
    Then the page "launcher-ok" lands in "site-ok"
    And the import's row is gone, with no notice and no toast
    And the launcher door is closed

  Scenario: the tree door: the panel's row while the import runs, then one acknowledgement
    Given the folder "notes" exists in "site-ok"
    And the test site holds its page "tree-ok" until released
    When I import "tree-ok" from the tree into "notes"
    Then the progress panel shows the import running, and nothing else speaks
    When the page is released
    Then the page "tree-ok" lands in "site-ok/notes"
    And one toast says the page was imported, with no notice

  Scenario: the tree door: a failure the import's task reports is one notice in the panel
    Given the folder "drafts" exists in "site-ok"
    And the test site holds its page "tree-fail" until released
    When I import "tree-fail" from the tree into "drafts"
    Then the progress panel shows the import running, and nothing else speaks
    When "site-ok/drafts" is made read-only and the page is released
    Then the panel shows one notice, and no toast speaks

  Scenario: the tree door: a refusal before any task is one toast
    When I import an address with sign-in details from the tree into "notes"
    Then one toast says why, and the panel shows no row and no notice

  Scenario: the launcher door: a failure the import's task reports is the opened folder's notice
    Given the test site holds its page "launcher-fail" until released
    When I import "launcher-fail" from the launcher into the new folder "site-empty"
    Then the progress panel shows the import running, and nothing else speaks
    When "site-empty" is made read-only and the page is released
    Then the panel shows one notice, and no toast speaks
    And the launcher door is closed

  Scenario: the onboarding card: a failure is one notice in the panel, a success opens the page
    Given the onboarding card shows for the open folder
    And the test site holds its page "card-fail" until released
    When I import "card-fail" from the onboarding card
    Then the progress panel shows the import running, and nothing else speaks
    When "site-empty" is made read-only and the page is released
    Then the panel shows one notice, and no toast speaks
    Given "site-empty" is writable again
    And the test site holds its page "card-ok" until released
    When I import "card-ok" from the onboarding card
    Then the progress panel shows the import running, and nothing else speaks
    When the page is released
    Then the page "card-ok" lands in "site-empty"
    And the editor opens the imported page "card-ok"

  Scenario: the Ghost door: a failure the import's task reports is one notice in the panel
    Given the launcher's import door shows the test Ghost's address again
    When I bring the test Ghost in to the new folder "ghost-locked"
    And "ghost-locked" is made read-only and I sign in on Ghost's page
    Then the panel shows one notice, and no toast speaks
    And the launcher door is closed
    And a retry is not refused for readers
