Feature: Site Search
  As a reader of a Chinese-language site
  I want to search the site from the nav bar
  So that results read naturally and land on real pages

  # Browser-level gate for two search bugs:
  # result URLs prefixed with /_moss/ by Pagefind's
  # baseUrl derivation, and jieba segmentation spaces leaking into
  # displayed titles/excerpts. Uses the dedicated search-site fixture,
  # opened mid-session via the single-instance `preview <path>` forward
  # (basic-site is a CLI snapshot fixture and must not enable search:
  # its output would diverge between boxes with preview_features on/off).

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully
    And the search fixture site is open in the preview

  @search
  Scenario: Chinese search results link to real pages and read naturally
    When I open the site search palette
    And I search the site for "備忘"
    Then every search result links to a site page, not under "/_moss/"
    And no search result text contains segmentation spaces between Han characters
    When I follow the search result for the memo page
    Then the preview shows the memo page
