Feature: Publishing from the app
  # The first scenarios to drive the app's own publish. They go through a
  # deploy plugin the folder carries, which publishes nowhere: it writes the
  # home page it was handed into its own storage, where the steps read it.
  # Publish is started by invoking `deploy_site` from the main window, the
  # command the Publish button calls for a folder that publishes through a
  # plugin, with the same (empty) arguments; no screen is under test here.

  Scenario: Publishing after a build whose site could not be written sends the latest edit
    # A failed render is retried by the watcher, and a publish waits for that
    # retry. A build that rendered and then could not write its site is not
    # retried, so the publish itself has to build again.
    Given the app is launched with a test site
    And the deploy fixture site is open in the preview
    And the plugins the folder carries are allowed
    When I publish through the folder's deploy plugin
    Then the published home page says "First words"
    When the folder's built sites cannot be written
    And I change the home page to say "Second words"
    Then the build of that change fails to write its site
    When the folder's built sites can be written again
    Then no build has run since the one that failed
    When I publish through the folder's deploy plugin
    Then the published home page says "Second words"
    And the publish built the site again because the last build failed
