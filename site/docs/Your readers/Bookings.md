---
title: Bookings
url: bookings
translationKey: docs-bookings
uid: "318b271b"
order: 20
description: "Readers choose a time on your site, and move or cancel it themselves."
builds_on:
  - "[[Page blocks]]"
goes_on_to:
  - "[[Your records]]"
---

Readers choose a service and a time on your site and get an email with a link to move or cancel.

## Install the Booking plugin

Press the gear, open **App Settings** and turn on **Preview features**. Then open **Tools** and click **Booking**. Its tab appears. [▶](#scene=install-booking)

## Set what you offer

In the **Booking** tab, press **Add service** and fill in its name, price and hours. Below it are your opening hours and cancellation terms. [▶](#scene=booking-offer)

Setting up your calendar and payments: [Booking setup](https://www.symbiosis-lab.org/services/booking/).

## Put booking on a page

Booking takes four pages: one to book, one readers return to after they book, one their email link opens to move or cancel, and one the desk opens from its email. In the editor, add a booking block to each: type `:::booking {page=book}`, a line of text for readers whose booking can't load, and `:::`. Use `done`, `manage` and `desk` for the others.

Then name the four pages in `.moss/config.toml`:

```toml
[services.booking.pages]
book = "/book/"
done = "/book/done/"
manage = "/book/manage/"
desk = "/book/desk/"
```

## Publish

Press **Publish**. The offer and the four pages go onto your site.

## Your bookings

After you publish, your bookings come into your folder ([[Your records]]). The ones already there stay.

Details: [[Configuration]], [[Data files]]
