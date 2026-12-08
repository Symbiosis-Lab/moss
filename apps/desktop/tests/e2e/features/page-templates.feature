Feature: Page templates
  # Templates live in the titlebar create (＋▾) menu. A page is saved as a template from its
  # right-click menu; a new page or folder is created from one by picking its
  # row in the create menu, and "Manage Templates…" drills into a level per
  # template holding Rename / Delete. Instantiation clears `title` and keeps
  # every other frontmatter field and the body verbatim. `date` is stamped with
  # today only when the template carries one: copying an undated
  # page must not date it. Both arms are covered below — the page scenario's
  # template has a date, the folder scenario's does not.
  # Menu composition is jsdom-visible and lives in
  # app/editor/tree/__tests__/menu.test.ts (the tree menus) and
  # app/editor/__tests__/create-flow.test.ts (the create menu); only
  # the click-through is here.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully
    And the editor panel is open
    And the file tree is parked at minimum height
    When I drag the file-tree divider down by 200 pixels
    And I release the file-tree divider

  @file-tree @templates
  Scenario: Save a page as a template and create a new page from it
    Given the about page carries frontmatter and a body
    When I right-click the tree row "about.md"
    And I choose "Save as Template…" and name it "Essay"
    Then one template named "Essay" should exist
    When I open the create menu
    Then the context menu should offer "Essay"
    When I choose "Essay"
    Then a new page "untitled.md" should exist with the template's fields, no title and today's date

  @file-tree @templates
  Scenario: A folder home file saved as a template creates a whole folder
    Given a folder "news" with a home file exists in the site
    When I open the tree folder "news"
    And I right-click the tree row "news/news.md"
    And I choose "Save as Template…" and name it "Section"
    And I open the create menu
    Then the context menu should offer "Section (folder)"
    When I choose "Section (folder)" and name the new folder "updates"
    Then a new folder "updates" with home file "updates/updates.md" should exist with the template's fields, no title and no date

  @file-tree @templates
  Scenario: Rename a template from the create menu's manage level
    Given a template named "Draft" exists
    When I open the create menu
    And I choose "Manage Templates…"
    And I choose "Draft"
    And I choose "Rename" and name it "Draft v2"
    Then one template named "Draft v2" should exist
    When I open the create menu
    Then the context menu should offer "Draft v2"
    And the context menu should not offer "Draft"

  # The template's row says where it goes; the file lands there although the tree
  # is anchored at the site root.
  @file-tree @templates
  Scenario: A template made from a page in a folder creates its pages in that folder
    Given a folder "work" with a home and a page "lanterns.md" exists in the site
    When I open the tree folder "work"
    And I right-click the tree row "work/lanterns.md"
    And I choose "Save as Template…" and name it "Production"
    And I select the tree row "about.md"
    And I open the create menu
    Then the context menu should offer "Production — in work"
    When I choose "Production — in work"
    Then a new page "work/untitled.md" should exist
    And no untitled page should be at the site root

  @file-tree @templates
  Scenario: Make a page's version in the site's other language
    Given a two-language site with the page "work/glass-harbors.md"
    When I open the tree folder "work"
    And I select the tree row "work/glass-harbors.md"
    And I open the create menu
    Then the context menu should offer "简体中文 version of this page"
    When I choose "简体中文 version of this page"
    Then the page "zh-hans/work/glass-harbors.md" should exist and share a translation key with "work/glass-harbors.md"
    And "work/glass-harbors.md" should differ from its seeded text only by its translation key
