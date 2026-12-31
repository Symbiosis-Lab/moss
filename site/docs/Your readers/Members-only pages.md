---
title: Members-only pages
url: members
translationKey: docs-members
uid: "16544c3b"
order: 19
description: "Pages and forms for subscribers or people on a list."
builds_on:
  - "[[Subscribers]]"
  - "[[The editor]]"
---

On [[Hosting|moss hosting]], you can reserve a page for [[Subscribers|subscribers]] or for people on a list of email addresses. Other readers see a public preview.

## Make a page members-only

Above the page in the editor, open **Who can read**. If it’s hidden, press the **+** with a number beside it. Choose **Subscribers** or a list name and publish.

To open the whole page to everyone, choose **Everyone** and publish again. moss asks you to confirm before lifting an existing restriction online.

## A form for invited readers

1. Put the [[Forms|form]] on its own page. If you include a [[Members-only pages#Leave a public opening|public invitation]], put the form below the line that ends it.
2. Open **Who can read** and choose **New list…**. Type a name such as `spring-guests` and press **Return**. moss selects the new list and opens it.
3. Paste one address per row under `email`. Press the back arrow beside the page title.
4. Check **Who can read**. Select the list by name if needed. Use the pencil beside its name to edit the addresses.
5. Publish only on a host that can check the list. If moss refuses the publish, keep the restriction in place. Publish again after changing the list.

Before sending invitations, open the published page in a private window. Check that the form stays hidden when signed out and with an address outside the list. Sign in with a listed address using the link in the email and send a test entry. Check it in [[Forms#Read the answers|your answers]].

Invited readers don’t need to subscribe. The form uses the page’s list without a separate sign-up setting.

For automation, run `moss guide authoring "A form only the people on a list can send"`.

## Leave a public opening

By default, visitors see only the title, description and cover. To show the opening paragraphs, put `<!--members-only-->` on its own line where the private part begins.

Pictures, audio and video are still public to anyone with their links.

## How readers get in

Readers enter their email address on the page and follow the link in the email. On a subscribers-only page, they can subscribe there. Unsubscribing ends access to subscribers-only pages.

## On a different host

Hosts that publish only the public preview leave out the private part, including any form in it. A custom domain on moss hosting supports the full page.
