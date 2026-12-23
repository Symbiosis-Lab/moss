@registry
Feature: A plugin's settings kept in the site's own config
  A plugin installed from the registry draws its settings in its tab, and
  every change is written into its own table of the folder's
  .moss/config.toml, one key at a time, keeping what the person wrote there.

  Scenario: change a price, switch a service's kind, add a service
    Given the app is launched with a test site
    And the registry fixture publishes "e2e-settings-plugin" 1.0.0
    And the registry scratch site is open in the preview
    And the scratch site's config offers a fixed-price service "intro"
    When I open the channels catalog
    And I click the "e2e-settings-plugin" tile
    Then "e2e-settings-plugin" 1.0.0 is installed in the scratch site
    When I open the "e2e-settings-plugin" settings page
    And I open the "intro" service
    Then the "intro" service shows a price of "0.00"
    When I set the "intro" service's "price" to "12.50"
    Then the plugin's config reads "services.intro.price" as "1250"
    And the scratch site's config keeps the comment written by hand
    When I switch the "intro" service to "hourly"
    Then the plugin's config reads "services.intro.charge" as "\"hourly\""
    And the plugin's config reads "services.intro.hours.min" as "1"
    And the plugin's config has no "services.intro.price"
    And the plugin's config has no "services.intro.minutes"
    When I add the service "walk"
    Then the plugin's config reads "services.walk.charge" as "\"hourly\""
