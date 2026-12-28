---
title: Forms
url: forms
translationKey: docs-forms
uid: "e3ecbb2f"
order: 18
description: "Sign-ups, enquiries, entries."
builds_on:
  - "[[Hosting]]"
  - "[[Page blocks]]"
goes_on_to:
  - "[[Your records]]"
---

Collect enquiries or sign-ups on a page. For newsletter sign-ups, use [[Subscribers]].

## Add a form

In moss
: \+ on an empty line › Form

Write one question per line. Choose text, email, date or a list of options. Mark required fields with `*` ([[Writing syntax#Form|example]]).

To accept entries only from invited readers, [[Members-only pages#A form for invited readers|limit the page to a list of email addresses]].

## Read the answers

**moss hosting** emails you each entry. Publish to download new entries to your folder.[^tab] To get a page for each one in your private `Inbox`, [[Configuration#Forms|list the answers it may show]]. Moving a page onto your site makes it public. Suspected spam goes to `On hold`. Entries in `Rejected` stay private.

**Other hosts** need a [[Configuration#Forms|form endpoint]]. Until you set one, the form appears only in preview.

Details: [[Writing syntax]], [[Configuration]], [[Data files]]

[^tab]: Settings › **Forms** controls questions in the subscribe box.
