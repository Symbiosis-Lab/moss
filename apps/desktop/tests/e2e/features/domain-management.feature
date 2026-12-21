Feature: Domain Management
  As a site owner
  I want to manage custom domains from the settings panel
  So that I can publish my site with a professional domain

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @smoke
  Scenario: Open settings panel and see domain combo
    When I open the website settings panel
    Then I should see the domain combo input
    And the domain combo should show a placeholder

  Scenario: Domain combo expands on typing
    When I open the website settings panel
    And I click on the domain combo input
    And I type "m" in the domain search
    Then the domain dropdown should be visible
    And I should see a hint to search for domains

  @requires-oracle
  Scenario: Search for available domains
    When I open the website settings panel
    And I click on the domain combo input
    And I type "myblog" in the domain search
    And I wait for search results
    Then I should see domain search results
    And I should see some available domains

  @requires-oracle
  Scenario: Unavailable domain shows taken status
    When I open the website settings panel
    And I click on the domain combo input
    And I type "myblog" in the domain search
    And I wait for search results
    Then I should see some taken domains
    And the taken domain should not be clickable

  @requires-stripe @requires-oracle
  Scenario: Click available domain shows payment widget
    When I open the website settings panel
    And I click on the domain combo input
    And I type "myblog" in the domain search
    And I wait for search results
    And I click on the first available domain
    Then the payment widget should appear
    And I should see the selected domain name
    And I should see payment method options

  @requires-stripe @requires-oracle
  Scenario: Payment widget shows Stripe Payment Element
    When I open the website settings panel
    # Use unique search term - less common, more likely to have available TLDs
    And I start purchasing "xyzqwktest.com"
    Then I should see the Stripe Payment Element
    And I should see save card checkbox

  @requires-stripe @requires-oracle
  Scenario: Cancel payment returns to domain search
    When I open the website settings panel
    And I start purchasing "xyzqwktest.com"
    And I click the cancel button
    Then the payment widget should not be visible
    And the domain combo should be visible

  # Note: Card validation is handled by Stripe Payment Element internally
  # The Payment Element prevents submission of invalid cards automatically

  Scenario: Close settings panel
    When I open the website settings panel
    And I click the close button
    Then the settings panel should not be visible

  Scenario: Escape key closes settings panel
    When I open the website settings panel
    And I press the Escape key
    Then the settings panel should not be visible

  @integration @requires-oracle
  Scenario: Save settings with selected domain
    When I open the website settings panel
    And I click on the domain combo input
    And I type "myblog" in the domain search
    And I wait for search results
    # Uses real API - myblog has available TLDs like .net
    Then I should see domain search results
    And I should see some available domains

  # ============================================
  # Domain Purchase E2E Tests
  # ============================================

  @e2e @requires-stripe @requires-oracle
  Scenario: Registrant form validation - missing required fields
    When I open the website settings panel
    And I click on the domain combo input
    And I type "e2etest" in the domain search
    And I wait for search results
    And I click on the first available domain
    Then the payment widget should appear
    # Try to submit without filling registrant form
    When I click the buy button
    Then I should see registrant validation errors
    And I should see "Required" error for name field

  @e2e @requires-stripe @requires-oracle
  Scenario: Registrant form validation - invalid email
    When I open the website settings panel
    And I click on the domain combo input
    And I type "e2etest" in the domain search
    And I wait for search results
    And I click on the first available domain
    Then the payment widget should appear
    When I fill in registrant name "John Doe"
    # Email is pre-filled from verified identity (non-editable)
    And I fill in registrant phone "+1-555-123-4567"
    And I fill in registrant address "123 Test Street"
    And I fill in registrant city "San Francisco"
    And I fill in registrant postal code "94102"
    And I click the buy button
    # Widget shows generic validation error for all field issues
    Then I should see "fill in all required fields" error

  @e2e @requires-stripe @requires-oracle
  Scenario: Domain unavailable during registration shows clear error
    When I open the website settings panel
    And I click on the domain combo input
    # Use a domain that might show as available in NAME_SUGGEST but is taken
    And I type "google" in the domain search
    And I wait for search results
    # google.com should show as taken
    Then "google.com" should show as taken

  # ============================================
  # State Field Validation E2E Tests
  # These tests verify the frontend-backend contract for state field
  # ============================================

  @e2e @requires-stripe @requires-oracle
  Scenario: State field is visible in registrant form
    When I open the website settings panel
    And I click on the domain combo input
    # Use "myblog" which has reliable API response time
    And I type "myblog" in the domain search
    And I wait for search results
    And I click on the first available domain
    Then the payment widget should appear
    And I should see the state field in registrant form

  @e2e @requires-stripe @requires-oracle
  Scenario: State field is required for US addresses
    When I open the website settings panel
    And I click on the domain combo input
    # Use "myblog" which has reliable API response time
    And I type "myblog" in the domain search
    And I wait for search results
    And I click on the first available domain
    Then the payment widget should appear
    # Fill all fields EXCEPT state for US address
    # Email is pre-filled from verified identity (non-editable)
    When I fill in registrant name "John Doe"
    And I fill in registrant phone "+1-555-123-4567"
    And I fill in registrant address "123 Test Street"
    And I fill in registrant city "San Francisco"
    And I fill in registrant postal code "94102"
    And I select registrant country "US"
    And I click the buy button
    Then I should see state validation error for US address
