---
title: Bookings
url: bookings
translationKey: docs-bookings
uid: "318b271b"
order: 20
description: "Readers choose a time, pay, and move or cancel it themselves."
builds_on:
  - "[[Services]]"
  - "[[Page blocks]]"
goes_on_to:
  - "[[Your records]]"
---

Readers choose a service and a time on your site, pay, and get an email with a link to move or cancel. Your site describes what you offer; a booking service keeps the times, takes the payment and sends the emails. It is one of your site's [[Services|services]]: your offer stays in your folder, whichever provider runs it, and your bookings come into it from Symbiosis Lab's booking service.

## Choose a booking service

Booking is in preview. [Setup](https://www.symbiosis-lab.org/services/booking/) is on Symbiosis Lab's page. In moss, turn on **Preview features** in **App Settings**, then:

In moss
: Settings (the gear) › + Install plugin

<!-- providers:booking -->
<ul class="providers">
<li data-state="preview"><span class="mark" aria-hidden="true">B</span><a href="https://www.symbiosis-lab.org/services/booking/">Booking by Symbiosis Lab</a><span class="state">In preview</span></li>
</ul>
<!-- /providers -->

Yours isn't here? [Ask for it](https://www.symbiosis-lab.org/services/help/).

## Make the pages

Booking takes four pages: the booking page, the page a reader returns to after paying, the page their email link opens to move or cancel, and the page the desk opens from its email. Put a booking block on each, with `page` set to `book`, `done`, `manage` or `desk`:

```markdown
:::booking {page=book desk=desk@example.com}
[Email us to book](mailto:desk@example.com)
:::
```

What you write inside the block shows wherever the booking can't load, so make it a plain way to reach you. `desk` is the address readers are shown when they need to write to you. Then name the four pages in `.moss/config.toml`:

```toml
[services.booking.pages]
book = "/book/"
done = "/book/done/"
manage = "/book/manage/"
desk = "/book/desk/"
```

## Describe what you offer

What you offer lives in your folder, in `[services.booking]` in `.moss/config.toml`: the services and their prices, opening hours, deposits, the questions you ask and your cancellation terms. The booking service's tab in Settings edits the same table ([[Configuration]]). Publishing puts the offer on your site for the booking page and the service to read.

## Your bookings

Each time you publish, moss brings your bookings into your folder, in `.moss/data/booking/bookings.jsonl` ([[Your records]]). Bookings come in from Symbiosis Lab's booking service, and the ones already in the folder stay.

## What a booking service supplies

- Open times, from your opening hours and your calendar.
- Holding a time while a reader pays, and taking the payment.
- The emails: a confirmation to the reader, and the booking with a calendar invitation to the desk.
- Moving, cancelling and declining from the emailed links, with refunds by your terms.
- Your bookings, sent to your folder each time you publish.

Details: [[Configuration]], [[Data files]]
