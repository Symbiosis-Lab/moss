Feature: File tree sash-model drag interactions
  # The divider is a sash: height follows the cursor 1:1, drag-down reveals
  # then fills open levels, drag-up only clips (never closes), and release
  # commits nothing but the height (no snap-back).

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully
    And the editor panel is open

  @file-tree @sash
  Scenario: Drag-down from breadcrumb-only opens the root level and stays open after release
    Given the file tree is parked at minimum height
    When I drag the file-tree divider down by 40 pixels
    Then the file tree should show at least one open row
    When I release the file-tree divider
    Then the file tree should still show at least one open row

  @file-tree @sash
  Scenario: Release commits nothing but the height
    Given the file tree is parked at minimum height
    When I drag the file-tree divider down by 40 pixels
    Then the file tree should show at least one open row
    When I release the file-tree divider
    Then the file tree open folders should be unchanged by the release

  @file-tree @sash
  Scenario: Drag-up clips rows without closing any folder
    Given the file tree is parked at minimum height
    When I drag the file-tree divider down by 200 pixels
    And I release the file-tree divider
    Then the file tree should show at least one open row
    When I drag the file-tree divider up by 60 pixels
    Then the file tree wrapper height should have shrunk
    And the file tree open folders should be unchanged by the drag

  @file-tree @sash @generated-home
  Scenario: Drag-down on a generated home still opens root's children
    Given the site's root index file is temporarily removed
    And the editor panel is reopened at the site root
    And the file tree is parked at minimum height
    When I drag the file-tree divider down by 40 pixels
    Then the file tree should show at least one open row
