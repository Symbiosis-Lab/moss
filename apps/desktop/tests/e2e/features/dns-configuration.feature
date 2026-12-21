Feature: Domain Configuration
  As a site owner
  I want to configure a custom domain in my website settings
  So that my site uses my domain when deployed

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @smoke @domain
  Scenario: Domain combo opens dropdown on typing
    When I open the website settings panel
    And I click on the domain combo input
    And I type "m" in the domain search
    Then the domain dropdown should be visible

  @domain @requires-oracle
  Scenario: Search for domain in domain combo
    When I open the website settings panel
    And I click on the domain combo input
    And I type "myblog" in the domain search
    And I wait for search results
    Then I should see domain search results
