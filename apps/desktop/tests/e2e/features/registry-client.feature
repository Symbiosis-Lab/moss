@registry
Feature: Plugins from the registry
  The catalog offers what the registry publishes, an install brings the
  reviewed bytes and runs them, an update is offered and taken by the user
  and runs the next time the site is opened, and a withdrawal reaches the
  tile. The plugin is a tool, so on the Channels segment the Tools segment
  says that an update or a withdrawal waits there.
  All against a local static fixture, never the live registry.

  Scenario: catalog, install, run, update, revoke
    Given the app is launched with a test site
    And the registry fixture publishes "e2e-hook-plugin" 1.0.0
    And the registry scratch site is open in the preview
    When I open the channels catalog
    And I show its tools
    Then the catalog offers "e2e-hook-plugin" from the registry
    When I click the "e2e-hook-plugin" tile
    Then "e2e-hook-plugin" 1.0.0 is installed in the scratch site
    And the last process hook to run was "e2e-hook-plugin" 1.0.0
    When the registry fixture publishes "e2e-hook-plugin" 1.1.0
    And I open the channels catalog
    And I show its channels
    Then the Tools segment offers an update
    When I show its tools
    Then the "e2e-hook-plugin" tile offers an update
    When I take the update on the "e2e-hook-plugin" settings page
    Then "e2e-hook-plugin" 1.1.0 is installed in the scratch site
    And the last process hook to run was "e2e-hook-plugin" 1.0.0
    When the scratch site is opened again
    Then the last process hook to run was "e2e-hook-plugin" 1.1.0
    When the registry fixture withdraws "e2e-hook-plugin" 1.1.0 because "leaked reader addresses"
    And I open the channels catalog
    And I show its channels
    Then the Tools segment says one was withdrawn because "leaked reader addresses"
    When I show its tools
    Then the "e2e-hook-plugin" tile says it was withdrawn because "leaked reader addresses"
