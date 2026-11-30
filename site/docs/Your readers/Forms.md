---
title: Forms
url: forms
uid: "e3ecbb2f"
weight: 18
description: "Sign-ups, enquiries, entries."
builds_on:
  - "[[Hosting]]"
  - "[[Page blocks]]"
goes_on_to:
  - "[[Your records]]"
---

A form is a set of questions on one of your pages, such as a sign-up, an enquiry or an entry. Readers' answers come back to your folder. It's similar to a Google Form, except the answers are yours. For a plain email sign-up, use a subscribe box instead ([[Subscribers]]).

## Add a form

Type `/` and choose **Form**: it adds a form with one question per line, which you then reword (see [[Page blocks]]). A question can be marked required, and can take text, an email address, a choice, a date and more. You can also set the page readers land on after sending and the button's words. To work out those options, ask your AI agent.

## Read the answers

On a site published with moss[^host], a form needs no setting. Open **Forms** in settings: each form is listed with its **Page** and **Responses**, and you can open one answer whole, use **Edit questions**, or **Export all** as a spreadsheet. Each publish also copies the answers into your folder, one row per answer (see [[Your records|your data]]).

If answers are sent on to another service, the **Delivery** view shows what was **Sent**, what's **Waiting for confirmation** and what's **Not sent**, with **Retry**.

## Another service

To collect answers somewhere else, ask your AI agent to give each form that service's address. On a site on another host, a form only shows once it has one. Answers stay where they were sent: those already in your folder stay when you change the address, and those sent to another service stay with it.

[^host]: From moss 0.15.30. Before that, every form needs an address of its own.

Details: [[Writing syntax]], [[Configuration]], [[Data files]]
