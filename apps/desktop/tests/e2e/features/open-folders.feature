Feature: Opening a folder from the file manager
  The preview shows every page and the pictures, whatever the language of
  the file names.

  Background:
    Given the app is launched with a test site
    And the preview has loaded successfully

  @open-folders
  Scenario: The English folder shows its pages and both pictures
    When the folder "en-phone/My site" is opened from the file manager
    Then the preview home page shows 2 pictures
    And the preview shows the page "/untitled/" with the text "Hello"

  @open-folders
  Scenario: The folder with Chinese file names shows its pages and the picture
    When the folder "zh-hans-desktop/我的网站" is opened from the file manager
    Then the preview home page shows 1 pictures
    And the preview shows the page "/a-walk/" with the text "A walk"
    And the preview shows the page "/未命名/" with the text "Hello"
