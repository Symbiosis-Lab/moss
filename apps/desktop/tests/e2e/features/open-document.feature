Feature: Opening a Markdown file while a site is open
  A file opened from the file manager reaches the running app through the
  single-instance plugin, and goes where a drop on the launcher would send
  it: a page of the open site opens in its editor, any other file replaces
  the site, and the site opened again does not keep that file's editor.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  # Runs first: the next scenario closes the site.
  @document
  Scenario: A page of the open site opens in the site's editor
    When a page of the open site is opened from the file manager
    Then the editor shows that file
    And the site's preview is still open

  # Ends in document mode, then opens the site again.
  @document
  Scenario: A file outside the site replaces the open site, which reopens without that file's editor
    When a Markdown file outside the site is opened from the file manager
    Then the editor shows that file
    And the site's preview is closed
    When the site is opened from the file manager
    Then the site's preview is still open
    And no editor still holds that file
    And no editor draws the window's caption buttons
