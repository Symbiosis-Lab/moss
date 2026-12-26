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

A form asks readers questions on one of your pages: a registration, an enquiry, an entry. For a plain email sign-up, use a subscribe box ([[Subscribers]]).

## Add a form

In moss
: \+ on an empty line › Form

The form has one question per line, for you to reword. A question can ask for text, an email address, a date or a choice, and can be required: [[Writing syntax]] shows how each is written.

## Read the answers

**seta** has a built-in form receiver. It emails you each answer as it arrives. Each publish brings the answers into your folder ([[Your records|your data]]).[^tab] To get a page for each new entry, list the answers it may show in [[Configuration#Redirects, terms, forms and readers|`publish_fields`]]; the other answers stay in the private archive. The pages go to an `Inbox` folder that is never published, and moving one into your site publishes it. Entries held as spam go to `On hold` inside it, and a page you move to `Rejected` stays unpublished. Name the fields that identify an entry with `[forms.<name>] key` in `.moss/config.toml`, and a second entry with the same values gets no page; write the field that holds the source with a `*`, so it is always filled.

**Without seta**, choose a service that accepts the form’s answers. You can [[Configuration#Forms|set the address of a compatible receiver]] yourself. Without one, the form appears in preview but not on the published site. There’s no built-in connection to another form service yet.

Details: [[Writing syntax]], [[Configuration]], [[Data files]]

[^tab]: The **Forms** tab in Settings is for another kind: the questions a subscribe box asks.
