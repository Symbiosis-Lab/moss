---
title: Subscribers
url: subscribers
uid: "4e2bbe15"
order: 15
description: "Your email list, and a newsletter from the same folder."
translationKey: docs-start-newsletter
builds_on:
  - "[[Hosting]]"
goes_on_to:
  - "[[Members-only pages]]"
  - "[[Your records]]"
cover: false
---

Readers sign up on your site, and you email them posts.

## Start a list

Press **+** at the foot of the channel bar, on the right of the window, then **Email Newsletter**.

<figure class="app-shot">
<video class="app-clip on-light" src="/assets/app/add-newsletter.en.light.mp4" poster="/assets/app/add-newsletter.en.light.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses + in the channel bar, then Email Newsletter, and an envelope joins the bar."></video>
<video class="app-clip on-dark" src="/assets/app/add-newsletter.en.dark.mp4" poster="/assets/app/add-newsletter.en.dark.png" width="1152" height="864" controls muted loop playsinline preload="none" aria-label="The pointer presses + in the channel bar, then Email Newsletter, and an envelope joins the bar."></video>
</figure>

Once you publish, every page has a subscribe box at its foot, and everyone who signs up gets an email with a link to confirm. This works on sites published with moss ([[Hosting]]).

## Add readers you already have

Press the gear <img class="app-ico on-light" src="/assets/app/ico-settings.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-settings.dark.png" alt="" width="26" height="26">, then **Subscribers**, then **+ Add**. Paste the addresses of people who asked to hear from you, up to 500 a week.

<figure class="app-shot">
<img class="on-light" src="/assets/app/subscribers-add.en.light.png" width="1144" height="512" loading="lazy" alt="The box that + Add opens: Emails, one per line, with three addresses in it, and the buttons Cancel and Add.">
<img class="on-dark" src="/assets/app/subscribers-add.en.dark.png" width="1144" height="512" loading="lazy" alt="The box that + Add opens: Emails, one per line, with three addresses in it, and the buttons Cancel and Add.">
</figure>

## Write a welcome email

In the editor, open the site’s home page. Click the page with a plus <img class="app-ico on-light" src="/assets/app/ico-newpage.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-newpage.dark.png" alt="" width="26" height="26">, at the top right, and title the new page `welcome-email`. Press **+** at the end of its properties, type `subject`, and choose **New setting “subject”**. Add it as text, fill in the subject, and write the letter on the page.

After your next publish, everyone who confirms gets it, once. Without it, they get one line that says they're subscribed. Readers you add yourself don't get it, and it's never a page on your site.

On a site in [[Sites in several languages|several languages]], write one in each language's folder too.

## Send a post

Open the post in the preview, press the envelope <img class="app-ico on-light" src="/assets/app/ico-email.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-email.dark.png" alt="" width="26" height="26"> in the channel bar, then **Publish** <img class="app-ico on-light" src="/assets/app/ico-publish.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-publish.dark.png" alt="" width="26" height="26">.

When the post is online, press **Review email** and write a **Subject**. **Send test** sends the letter to you. **Send →** shows who will get it, and **Send now →** sends it. [▶](#scene=composer-send) [▶](#scene=composer-send)

Replies come to the email you sign in with. To change that, set **Reply-to**: press the gear, then **Subscribers**.

## Change the newsletter service

Your list is kept in your folder. The service only sends the mail, so you can change it and keep the list.

<!-- providers:newsletter -->
<ul class="providers">
<li data-state="ready"><img class="on-light" src="/assets/providers/moss.svg" alt="" width="20" height="20"><img class="on-dark" src="/assets/providers/moss-dark.svg" alt="" width="20" height="20"><span>moss</span><span class="state">Ready</span></li>
<li data-state="preview"><img src="/assets/providers/sendgrid.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss-registry/tree/main/plugins/sendgrid">SendGrid</a><span class="state">In preview</span></li>
</ul>

### On the way

<ul class="providers">
<li data-state="planned"><span class="mark" aria-hidden="true">B</span><span>Buttondown</span><span class="state">Planned</span></li>
</ul>
<!-- /providers -->

Yours isn't here? [Ask for it](https://github.com/Symbiosis-Lab/moss-registry/issues/new?template=service_request.yml&use=Newsletter).

Press the gear, then **Subscribers**, and pick one under **Newsletter service**. Services in preview are listed when **Preview features** is on in **App Settings**.

## Take your list with you

Press the gear, then **Subscribers**, then **Export CSV**. The file opens as a spreadsheet, with everyone's address and status.

## Readers without email

Press the gear, then **Site**, and turn on **RSS feed**. A link at the foot of your pages lets people follow your site in a feed reader.

Details: [[Data files]], [[Configuration]]
