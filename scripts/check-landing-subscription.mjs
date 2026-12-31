// The landing's two sign-ups are moss's own subscribe form. This walks every state a
// reader can reach and checks what each looks like, not only what it says:
// idle, loading (spinner shown, label hidden, button width held), success
// (the button becomes a circle with a check, the message
// takes the field's row), error (server refusal and a failed connection, which
// is how a refusal without CORS headers reaches the page), and the host's bot
// check (passed, failed and closed; and begun early, when the field takes focus). Every request is mocked; no subscriber is
// created. In Chromium and WebKit, with reduced motion, plus one pass with
// motion on, where the spinner must actually turn.
//   node scripts/check-landing-subscription.mjs [url-or-build-dir] [--shots <dir>]
import { execFileSync } from 'node:child_process';
import { mkdir, readFile } from 'node:fs/promises';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';
import { readFocus, focusProblem, readFieldButton, fieldButtonProblem, readMarks, markProblem, hitMisses } from '../tests/support/form-marks.mjs';

const args = process.argv.slice(2);
const shotsAt = args.includes('--shots') ? args[args.indexOf('--shots') + 1] : null;
const target = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--shots');
const { baseURL, close } = await resolveBaseURL(target);
const { chromium, webkit } = await loadPlaywright();
if (shotsAt) await mkdir(shotsAt, { recursive: true });

const ENDPOINT = 'https://api.mosspub.com/api/sites/landing/subscribe';
const CAPTCHA = 'https://api.mosspub.com/captcha/';
const EMAIL = 'verification@example.invalid';
// The page offers one form under its title (on a desktop, only to a reader whose link asks for it) and one at the close, each on its own ground.
const PLACES = [
  { name: 'opening', form: '#beta-form', email: '#beta-email', around: '.opening-signup', track: 'subscribe-submit', ground: 'rgb(250, 248, 245)', button: 'rgb(44, 40, 37)', subscribed: 'rgb(93, 88, 83)', statusFont: '15px' },
  { name: 'closing', form: '#closing-form', email: '#closing-email', around: '#beta', track: 'subscribe-submit-end', ground: 'rgb(16, 17, 16)', button: 'rgb(255, 255, 255)', subscribed: 'rgba(255, 255, 255, 0.75)', statusFont: '13px' },
];
let place;
const fail = (message) => { throw new Error(place ? `${place.name} form: ${message}` : message); };
// The landing as it was before its form became moss's (the last commit with closing.js's own submit).
const OLD_HTML = execFileSync('git', ['show', '3211bf2c8:site/index.html'], { cwd: new URL('..', import.meta.url), encoding: 'utf8' });

// The messages come from moss's own copy table; read it rather than restate it.
const copySource = await readFile(new URL('../crates/moss-build/src/js-src/site/subscribe/i18n.ts', import.meta.url), 'utf8');
const COPY = Object.fromEntries(['en', 'de', 'zh-hans', 'zh-hant'].map((lang) => {
  const block = copySource.slice(copySource.indexOf(lang.includes('-') ? `  '${lang}': {` : `  ${lang}: {`)).split('\n  },')[0];
  const field = (name) => block.match(new RegExp(`${name}: (['"])(.*?)\\1,`))?.[2];
  return [lang, { 'check-email': field('checkEmail'), error: field('error'), confirm: field('confirm'), subscribed: field('subscribed') }];
}));

/** One page with the network mocked; `next` sets how the next subscribe request is answered. */
async function openForm(browser, locale, { reducedMotion = 'reduce', width = 1280, colorScheme = 'dark' } = {}) {
  const page = await browser.newPage({ reducedMotion, colorScheme, viewport: { width, height: width < 600 ? 844 : 900 } });
  const mock = { calls: [], checks: [], reports: [], tracked: [], answer: { status: 200, body: { subscribed: true, confirmationSent: true } }, challenge: false, verdict: 'passed', held: null, holdCaptcha: false, early: [], earlySays: [], earlyMs: 0, strict: false, cleared: false };
  await page.route('https://api.mosspub.com/**', async (route) => {
    const url = new URL(route.request().url());
    if (/\/beacon$/.test(url.pathname)) {
      const event = JSON.parse(route.request().postData() || '{}').event;
      if (event) mock.tracked.push(event);
      return route.fulfill({ status: 204 });
    }
    // A check that cannot finish is reported here, and the host lets the next send through.
    if (url.pathname === '/captcha/report') {
      mock.reports.push(route.request().postData() || '');
      return route.fulfill({ status: 204 });
    }
    // The check begun early: says what a test asks for, and a pass clears the visitor's next send.
    if (url.pathname === '/captcha/watch/') {
      mock.early.push(url.search);
      const says = JSON.stringify(mock.earlySays);
      return route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html><script>setTimeout(async () => { for (const s of ${says}) { if (s === 'passed') await fetch('./verify', { method: 'POST' }); parent.postMessage({ moss_captcha: s }, '*'); } }, ${mock.earlyMs})</script>` });
    }
    if (url.pathname === '/captcha/watch/verify') {
      mock.cleared = true;
      return route.fulfill({ status: 200, contentType: 'application/json', body: '{"is_pass":true}' });
    }
    if (url.pathname === '/captcha/') {
      mock.cleared = true;
      mock.checks.push(url.search);
      const report = `<script>parent.postMessage({moss_captcha:"${mock.holdCaptcha ? 'interactive' : mock.verdict}"},"*")</script>`;
      return route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html><body style="margin:0;font:14px system-ui">Verifying…${report}</body>` });
    }
    if (url.pathname.endsWith('/subscribe/confirm')) return route.fulfill({ status: 200, contentType: 'application/json', body: '{"subscribed":true}' });
    mock.calls.push({ url: route.request().url(), body: JSON.parse(route.request().postData() || '{}') });
    if (mock.challenge || (mock.strict && !mock.cleared)) {
      mock.challenge = false;
      return route.fulfill({ status: 403, contentType: 'application/json', body: JSON.stringify({ need_captcha: true, captcha_url: CAPTCHA }) });
    }
    mock.cleared = false;
    if (mock.held) await mock.held;
    if (mock.answer === 'offline') return route.abort('failed');
    return route.fulfill({ status: mock.answer.status, contentType: 'application/json', body: JSON.stringify(mock.answer.body) });
  });
  await page.goto(new URL(place.name === 'opening' && !locale.includes('#') ? `${locale}#beta-form` : locale, baseURL).href);
  if (place.name === 'closing') await page.evaluate(() => window.mossLanding?.openSignup());
  await page.waitForFunction((email) => { const e = document.querySelector(email); return !!e && !e.closest('[inert]') && document.documentElement.dataset.landingWired === 'true'; }, place.email, { timeout: 20000 });
  return { page, mock };
}

/** What the form shows now, read from the computed style the reader sees. */
const look = (page) => page.evaluate((selector) => {
  const form = document.querySelector(selector);
  const q = (s) => form.querySelector(s);
  const style = (el, pseudo) => getComputedStyle(el, pseudo);
  const button = q('.moss-btn');
  const shown = [...form.querySelectorAll('.moss-subscribe-status [data-copy]')].filter((s) => !s.hidden);
  return {
    state: form.dataset.state,
    label: Number(style(q('.moss-btn__label')).opacity),
    spinner: Number(style(q('.moss-btn__spinner')).opacity),
    spin: style(q('.moss-btn__spinner'), '::after').animationName,
    check: Number(style(q('.moss-btn__check')).opacity),
    radius: style(button).borderTopLeftRadius,
    buttonWidth: button.getBoundingClientRect().width,
    slotWidth: q('.moss-btn-slot').getBoundingClientRect().width,
    input: Number(style(q('.moss-input')).opacity),
    buttonBg: style(button).backgroundColor,
    buttonHeight: button.getBoundingClientRect().height,
    inputHeight: q('.moss-input').getBoundingClientRect().height,
    hint: (() => { const el = q('.signup-hint'), box = el.getBoundingClientRect(), row = q('.moss-btn-slot').getBoundingClientRect(); return { shown: style(el).visibility === 'visible' && box.height > 0, below: box.top >= row.bottom && box.top <= row.bottom + 16, onPage: box.left >= 0 && box.right <= innerWidth && box.bottom + scrollY <= document.documentElement.scrollHeight, text: el.textContent }; })(),
    statusFont: style(q('.moss-subscribe-status')).fontSize,
    statusInRow: (() => { const a = q('.moss-subscribe-status').getBoundingClientRect(), b = q('.moss-btn-slot').getBoundingClientRect(); return a.top < b.bottom && a.bottom > b.top; })(),
    status: Number(style(q('.moss-subscribe-status')).opacity),
    statusColor: style(q('.moss-subscribe-status')).color,
    message: shown.map((s) => s.dataset.copy + ':' + s.textContent.trim()),
    ariaDisabled: button.getAttribute('aria-disabled'),
    email: q('.moss-input').value,
    running: document.getAnimations().filter((a) => a.playState === 'running' && a.animationName === 'moss-btn-spin').length,
  };
}, place.form);

/** After a sign-up the reader sees where else to look for the mail, right under the message. */
const hinted = ({ hint }, where) => { if (!hint.shown || !hint.below || !hint.onPage || !hint.text) fail(`${where}: the spam hint is not under the message: ${JSON.stringify(hint)}`); };

/** The mark beside the message is round and one text line across; points around the circle's centre still hit the button. */
async function roundMark(page, where, kind, reach) {
  const problem = markProblem(kind, await page.evaluate(readMarks, place.form));
  if (problem) fail(`${where}: ${problem}`);
  if (reach) {
    const misses = await page.evaluate(hitMisses, { form: place.form, reach });
    if (misses) fail(`${where}: ${misses} of 8 points ${reach}px from the circle's centre miss the button`);
  }
}

/** Focus is one treatment on the field's own edge, and the field and button are one height with their text on one line. */
async function oneFocus(page, where) {
  const problem = focusProblem(await page.evaluate(readFocus, { field: place.email, ground: place.ground })) || fieldButtonProblem(await page.evaluate(readFieldButton, place.form));
  if (problem) fail(`${where}: ${problem}`);
}

/** Sends the form and returns once the request has left, so a state read after it is this send's. */
async function submit(page, mock, answer) {
  mock.answer = answer;
  const sent = mock.calls.length;
  await page.locator(place.email).fill(EMAIL);
  await page.locator(`${place.form} .moss-btn`).click();
  for (const start = Date.now(); mock.calls.length === sent; await page.waitForTimeout(20)) {
    if (Date.now() - start > 10000) fail('The form sent nothing');
  }
}

/** Waits for the state, then for its transitions to settle, so a read sees what the reader sees. */
async function waitState(page, state) {
  await page.waitForFunction(([form, s]) => document.querySelector(form).dataset.state === s, [place.form, state], { timeout: 10000 });
  await page.waitForFunction((form) => document.querySelector(form).getAnimations({ subtree: true }).every((a) => a.animationName === 'moss-btn-spin' || a.playState !== 'running'), place.form, { timeout: 5000 });
}

async function shot(page, name) {
  if (!shotsAt) return;
  // The status row hangs below the form, outside its section's box: take it in.
  await page.locator(place.around).scrollIntoViewIfNeeded();
  const box = await page.locator(place.around).boundingBox();
  const height = Math.min(box.height + 64, page.viewportSize().height - Math.max(0, box.y));
  await page.screenshot({ path: `${shotsAt}/${place.name}-${name}.png`, animations: 'allow', clip: { x: box.x, y: Math.max(0, box.y), width: box.width, height } });
}

/** After a success, back to idle the way a reader does it: tap the circle. */
async function reset(page) {
  if (await page.evaluate((form) => document.querySelector(form).dataset.state, place.form) === 'success') {
    await page.locator(`${place.form} .moss-btn`).click();
    await waitState(page, 'idle');
  }
}

try {
  for (const engine of [chromium, webkit]) {
    place = undefined;
    const browser = await engine.launch();
    try {
      // A page cached from before the sign-up became moss's form, run against
      // today's scripts: its form must stay hidden, never a form that posts the
      // address in a URL.
      {
        const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
        await page.route('https://api.mosspub.com/**', (route) => route.fulfill({ status: 204 }));
        await page.route(new URL('/', baseURL).href, (route) => route.fulfill({ contentType: 'text/html; charset=utf-8', body: OLD_HTML }));
        await page.goto(new URL('/', baseURL).href);
        const old = await page.evaluate(() => getComputedStyle(document.querySelector('#beta-form')).visibility);
        if (old !== 'hidden') fail(`${engine.name()}: a cached old page shows a form nothing submits (visibility ${old})`);
        console.log(engine.name(), 'cached old page: form stays hidden: PASS');
        await page.close();
      }
      // On a wide screen the top form fades with the title, so nothing that scrolls to it may stop where it has gone.
      {
        [place] = PLACES;
        const { page, mock } = await openForm(browser, '#beta-form', { reducedMotion: 'no-preference' });
        const reachable = () => page.evaluate(({ form }) => {
          const button = document.querySelector(`${form} .moss-btn`), r = button.getBoundingClientRect();
          return button.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)) && getComputedStyle(document.querySelector('.opening-more')).opacity === '1';
        }, place);
        await page.waitForTimeout(500);
        if (!await reachable()) fail(`${engine.name()}: a link to the form opens where it is not shown`);
        await page.locator(place.email).fill('invalid');
        await page.locator(`${place.form} .moss-btn`).click();
        await page.waitForTimeout(800);
        if (mock.calls.length || !await reachable()) fail(`${engine.name()}: a refused address scrolls the form out of sight`);
        await page.evaluate(() => scrollTo(0, innerHeight));
        await page.waitForFunction(() => getComputedStyle(document.querySelector('.opening-more')).visibility === 'hidden', null, { timeout: 5000 });
        await page.setViewportSize({ width: 390, height: 844 });
        await page.waitForFunction(() => { const s = getComputedStyle(document.querySelector('.opening-more')); return s.visibility === 'visible' && s.opacity === '1'; }, null, { timeout: 5000 }).catch(() => fail(`${engine.name()}: the form stays hidden after a window narrows`));
        console.log(engine.name(), place.name, 'shown on arrival by link, after a refused address and after narrowing: PASS');
        await page.close();
      }
      // Where moss can be installed, Download leads: the opening form is gone, for the keyboard too, unless
      // the reader's link asks for it. A touch screen or a narrow window keeps it.
      [place] = PLACES;
      const arrive = async (device, address) => {
        const page = await browser.newPage(device);
        await page.route('https://api.mosspub.com/**', (route) => route.fulfill({ status: 410, contentType: 'application/json', body: '{}' }));
        await page.goto(new URL(address, baseURL).href);
        await page.waitForFunction(() => document.documentElement.dataset.landingWired === 'true');
        return page;
      };
      for (const locale of ['', 'de/', 'zh-hans/', 'zh-hant/']) {
        const touch = { isMobile: true, hasTouch: true };
        for (const [name, device, form] of [
          ['desktop', { viewport: { width: 1440, height: 900 } }, false],
          ['the narrowest desktop', { viewport: { width: 901, height: 900 } }, false],
          ['narrow desktop window', { viewport: { width: 900, height: 900 } }, true],
          ['phone that claims a mouse', { viewport: { width: 390, height: 844 } }, true],
          ['phone', { viewport: { width: 390, height: 844 }, ...touch }, true],
          ['phone turned sideways', { viewport: { width: 932, height: 430 }, ...touch }, true],
          ['tablet', { viewport: { width: 1180, height: 820 }, ...touch }, true],
        ]) {
          const page = await arrive(device, locale);
          const sees = await page.evaluate(() => {
            const first = (e) => { const r = e.getBoundingClientRect(); return e.checkVisibility() && r.height > 0 && r.top < innerHeight; };
            const email = document.querySelector('#beta-email'); email.focus();
            return { form: first(document.querySelector('#beta-form')), focus: document.activeElement === email, close: document.querySelector('#closing-form').checkVisibility(),
              title: document.querySelector('#intro h1').getBoundingClientRect().top / innerHeight, buttons: [...document.querySelectorAll('#c1 .btns a')].filter(first).length };
          });
          if (sees.form !== form || sees.focus !== form || !sees.close) fail(`${engine.name()} ${locale || 'en'} ${name}: ${JSON.stringify(sees)}`);
          if (name === 'desktop' && (sees.buttons !== 2 || Math.abs(sees.title - .25) > .01)) fail(`${engine.name()} ${locale || 'en'} ${name}: Download and Get started do not lead: ${JSON.stringify(sees)}`);
          await page.close();
        }
        const page = await arrive({ viewport: { width: 1440, height: 900 } }, `${locale}#moss-subscribe=spent`);
        const press = page.locator(`${place.form} .moss-btn`);
        await press.click();
        await waitState(page, 'error');
        if (!await press.isVisible()) fail(`${engine.name()} ${locale || 'en'}: a spent mailed link takes the form away on a desktop`);
        await page.close();
      }
      console.log(engine.name(), 'desktop leads with Download, everything else with the form, a spent mailed link with its button: PASS');
      // The paper is light on every device, so the writing in the framed editor stays dark: on arrival, right
      // after a sign-up, and when the device changes over while the page is open. Someone who signed up
      // before gets the form like everyone else.
      for (const locale of ['', 'de/', 'zh-hans/', 'zh-hant/']) for (const colorScheme of ['dark', 'light']) {
        [place] = PLACES;
        const at = `${engine.name()} ${locale || 'en'} ${colorScheme}`;
        const { page, mock } = await openForm(browser, locale, { width: 390, colorScheme });
        const readable = async (when) => {
          await page.waitForFunction(() => document.querySelector('#ed')?.contentWindow?.__editor?.text?.length > 6, null, { timeout: 40000 });
          const seen = await page.evaluate(() => {
            const doc = document.querySelector('#ed').contentDocument;
            const light = (css) => { const [r, g, b] = css.match(/[\d.]+/g).map((v) => { const c = v / 255; return c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4; }); return .2126 * r + .7152 * g + .0722 * b; };
            const ink = getComputedStyle(doc.querySelector('.cm-line')).color, paper = getComputedStyle(doc.body).backgroundColor;
            const [a, b] = [light(ink), light(paper)];
            return { ink, paper, contrast: (Math.max(a, b) + .05) / (Math.min(a, b) + .05) };
          });
          if (!(seen.contrast >= 4.5)) fail(`${at}, ${when}: the editor's writing does not show on its paper: ${JSON.stringify(seen)}`);
        };
        await readable('on arrival');
        await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
        await waitState(page, 'success');
        await readable('after a sign-up');
        await page.emulateMedia({ colorScheme: colorScheme === 'dark' ? 'light' : 'dark' });
        await page.waitForTimeout(300);
        await readable('after the device changed over');
        await page.addInitScript(() => Object.defineProperty(document, 'cookie', { get: () => '__Host-moss_subscribed=1', set() {} }));
        await page.route('**/_moss/account/session', (route) => route.fulfill({ status: 200, contentType: 'application/json', body: '{}' }));
        await page.evaluate(() => localStorage.setItem('preview-theme', 'dark'));
        await page.reload();
        await readable('with dark saved as the theme');
        await page.waitForFunction(() => document.documentElement.dataset.landingWired === 'true');
        for (const { email } of PLACES) if (!await page.evaluate((e) => document.querySelector(e).getBoundingClientRect().height > 0, email)) fail(`${at}: coming back after a sign-up, ${email} is gone`);
        await page.close();
      }
      console.log(engine.name(), 'the editor is readable in dark and light, and a subscriber who comes back gets the form: PASS');
      // The mailed link: the top form asks for the press, and after it both forms say the reader is subscribed.
      for (const locale of ['', 'de/', 'zh-hans/', 'zh-hant/']) {
        [place] = PLACES;
        const copy = COPY[locale.replace('/', '') || 'en'];
        const { page } = await openForm(browser, `${locale}#moss-subscribe=token`);
        const words = (selector) => page.locator(selector).innerText();
        if (!(await words(`${place.form} .moss-subscribe-status`)).includes(copy.confirm)) fail(`${locale || 'en'}: the mailed link does not ask to confirm`);
        await page.locator(`${place.form} .moss-btn`).click();
        await page.waitForSelector(':root[data-moss-subscribed]', { state: 'attached', timeout: 10000 });
        for (place of PLACES) {
          if (place.name === 'closing') await page.evaluate(() => window.mossLanding.openSignup());
          const said = await words(place.form);
          if (said.trim() !== copy.subscribed) fail(`${locale || 'en'}: after confirming the form says ${JSON.stringify(said)}, not "${copy.subscribed}"`);
          const { color, height } = await page.evaluate((form) => { const e = document.querySelector(`${form} .moss-subscribe-subscribed`); return { color: getComputedStyle(e).color, height: e.getBoundingClientRect().height }; }, place.form);
          if (color !== place.subscribed || !height) fail(`${locale || 'en'}: the subscribed line is ${color}, ${height}px tall`);
          if (shotsAt) await page.screenshot({ path: `${shotsAt}/${engine.name()}-${locale.replace('/', '') || 'en'}-${place.name}-subscribed.png` });
        }
        await page.close();
      }
      console.log(engine.name(), 'the mailed link confirms and both forms say so, in four languages: PASS');
      for (place of PLACES) {
        for (const locale of ['', 'de/', 'zh-hans/', 'zh-hant/']) {
          const { page, mock } = await openForm(browser, locale);
          const idle = await look(page);
          if (idle.state !== 'idle' || idle.label !== 1 || idle.spinner !== 0) fail(`${locale || 'en'}: not idle at rest: ${JSON.stringify(idle)}`);
          // the landing's own resting look: each ground's button, controls 44px tall, its status line
          if (idle.buttonBg !== place.button || Math.round(idle.buttonHeight) !== 44 || Math.round(idle.inputHeight) !== 44 || idle.statusFont !== place.statusFont) fail(`${locale || 'en'}: the landing's resting look is lost: ${JSON.stringify(idle)}`);
          const copy = COPY[locale.replace('/', '') || 'en'];
          const says = (state, key) => state.message[0] === `${key}:${copy[key]}` || fail(`${locale || 'en'}: expected "${copy[key]}", saw ${JSON.stringify(state.message)}`);

          await oneFocus(page, `${locale || 'en'} idle`);
          await page.locator(place.email).fill('invalid');
          await page.locator(`${place.form} .moss-btn`).click();
          if (mock.calls.length) fail('An invalid address was posted');

          // loading: hold the request open and look at the button mid-send
          let release;
          mock.held = new Promise((r) => { release = r; });
          await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
          await waitState(page, 'loading');
          const loading = await look(page);
          if (loading.spinner !== 1 || loading.label !== 0) fail(`Loading shows no spinner: ${JSON.stringify(loading)}`);
          if (loading.spin !== 'moss-btn-spin') fail(`The spinner has no spin: ${loading.spin}`);
          if (Math.abs(loading.buttonWidth - idle.buttonWidth) > 0.5) fail(`The button changed width while loading: ${idle.buttonWidth} -> ${loading.buttonWidth}`);
          if (loading.ariaDisabled !== 'true' || loading.input >= 1) fail(`Loading does not hold the form: ${JSON.stringify(loading)}`);
          await shot(page, `${engine.name()}-${locale.replace('/', '') || 'en'}-loading`);
          release(); mock.held = null;

          // success: the circle with its check, the message in the field's row
          await waitState(page, 'success');
          const success = await look(page);
          if (success.check !== 1 || success.radius !== '50%' || success.label !== 0) fail(`Success is not the check circle: ${JSON.stringify(success)}`);
          if (success.status !== 1 || !success.statusInRow) fail(`The success message is not in the button's row: ${JSON.stringify(success)}`);
          says(success, 'check-email');
          hinted(success, `${locale || 'en'} success`);
          if (loading.hint.shown) fail('The spam hint shows before the sign-up is through');
          await roundMark(page, `${locale || 'en'} success`, 'circle');
          if (success.slotWidth !== loading.slotWidth) fail('The button slot moved on success');
          // tapping the circle returns to idle with an empty field, and is not counted as a sign-up
          await page.waitForTimeout(300); // the send's own beacon settles first
          const tracked = mock.tracked.length;
          await page.locator(`${place.form} .moss-btn`).click();
          await waitState(page, 'idle');
          if ((await look(page)).email !== '') fail('Tapping the circle kept the address');
          await page.waitForTimeout(300);
          if (mock.tracked.length !== tracked) fail(`Tapping the circle was counted as a sign-up: ${JSON.stringify(mock.tracked.slice(tracked))}`);
          if (!mock.tracked.includes(place.track)) fail('A sign-up was not counted');

          // errors: a refusal, and a request that never answers in a way the page can read
          // a 2xx that does not say the address is subscribed is an error too
          for (const answer of [{ status: 503, body: {} }, 'offline', { status: 200, body: {} }]) {
            await submit(page, mock, answer);
            await waitState(page, 'error');
            const error = await look(page);
            if (error.label !== 1 || error.spinner !== 0 || error.status !== 1) fail(`Error state wrong for ${JSON.stringify(answer)}: ${JSON.stringify(error)}`);
            says(error, 'error');
            await roundMark(page, `${locale || 'en'} error`, 'icon');
            if (error.statusColor === idle.statusColor) fail('The error message is not in the error colour');
            if (error.email !== EMAIL) fail('An error lost the address');
            await reset(page);
          }

          // the host's bot check: passed posts again, failed is reported and posts again, closed leaves the form as it was
          const after = { passed: 'success', failed: 'success', cancelled: 'idle' };
          for (const verdict of Object.keys(after)) {
            mock.challenge = true; mock.verdict = verdict;
            const before = mock.calls.length;
            const reportsBefore = mock.reports.length;
            await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
            await waitState(page, after[verdict]);
            const posts = mock.calls.length - before;
            if (posts !== (verdict === 'cancelled' ? 1 : 2)) fail(`Bot check ${verdict}: ${posts} subscribe request(s)`);
            const reports = mock.reports.slice(reportsBefore);
            if (JSON.stringify(reports) !== JSON.stringify(verdict === 'failed' ? ['reason=frame'] : [])) fail(`Bot check ${verdict} reported ${JSON.stringify(reports)}`);
            if (verdict === 'cancelled' && (await look(page)).email !== EMAIL) fail(`Bot check ${verdict} lost the address`);
            await reset(page);
          }
          if (!mock.checks.length || !mock.checks.every((s) => s.startsWith('?quiet=1'))) fail(`The bot check was not asked for quietly: ${JSON.stringify(mock.checks)}`);

          // German readers join the site's own newsletter, which is in English.
        const scope = locale === 'de/' ? '' : locale.replace('/', '');
          if (mock.calls.some((c) => c.url !== ENDPOINT || c.body.scope !== scope || c.body.email !== EMAIL || !c.body.lang)) fail(`Wrong subscription contract: ${JSON.stringify(mock.calls.slice(-1))}`);
          console.log(engine.name(), place.name, locale || 'en', 'idle, loading (spinner, width held), success, server and connection errors, bot check passed, failed and closed: PASS (mocked; no subscriber created)');
          await page.close();
        }

        // the same marks and focus at phone and desktop width, in both colour schemes
        for (const width of [390, 1280]) for (const colorScheme of ['light', 'dark']) {
          const at = `${width}px ${colorScheme}`;
          const { page, mock } = await openForm(browser, '', { width, colorScheme });
          await oneFocus(page, `${at} idle`);
          await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
          await waitState(page, 'success');
          hinted(await look(page), `${at} success`);
          await roundMark(page, `${at} success`, 'circle', width < 768 ? 21 : 11);
          await reset(page);
          await submit(page, mock, { status: 503, body: {} });
          await waitState(page, 'error');
          await roundMark(page, `${at} error`, 'icon');
          await page.close();
        }
        console.log(engine.name(), place.name, 'success circle and error icon round and one line across, one focus treatment, field and button one height, at 390 and 1280 in light and dark: PASS');

        // The check begins when the field takes focus, once a page, out of sight and out of reach. A pass
        // spares the press its own check; unfinished, failed or silent, the press asks as before. Always one sign-up.
        for (const [how, earlySays, earlyMs, posts, checks] of [
          ['passed', ['passed'], 0, 1, 0], ['still working', ['passed'], 60000, 2, 1], ['wants a tick', ['interactive', 'cancelled'], 0, 2, 1], ['failed', ['failed'], 0, 2, 1],
        ]) {
          const { page, mock } = await openForm(browser, '');
          Object.assign(mock, { strict: true, earlySays, earlyMs });
          if (mock.early.length) fail(`${engine.name()}: the bot check began before the reader entered the field`);
          await page.evaluate(() => { window.__heard = []; addEventListener('message', (e) => { if (e.data?.moss_captcha) __heard.push(e.data.moss_captcha); }); });
          for (const email of [...PLACES.map((p) => p.email), place.email]) await page.evaluate((s) => document.querySelector(s).dispatchEvent(new FocusEvent('focusin', { bubbles: true })), email);
          if (earlyMs) await page.waitForSelector('iframe[src*="/captcha/watch/"]', { state: 'attached' });
          else await page.waitForFunction((n) => __heard.length === n, earlySays.length, { timeout: 10000 });
          const frames = await page.evaluate(() => [...document.querySelectorAll('iframe[src*="/captcha/watch/"]')].map((f) => [getComputedStyle(f).visibility, f.getAttribute('aria-hidden'), f.tabIndex]));
          if (JSON.stringify(frames) !== '[["hidden","true",-1]]') fail(`${engine.name()}: the early check's frame is not one hidden frame: ${JSON.stringify(frames)}`);
          if ((await look(page)).state !== 'idle' || await page.locator('dialog[open]').count()) fail(`${engine.name()}: an early check that ${how} shows on the page`);
          await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
          await waitState(page, 'success');
          if (mock.calls.length !== posts || mock.checks.length !== checks || mock.early.length !== 1) fail(`${engine.name()}: early check ${how}: ${mock.calls.length} posts, ${mock.checks.length} checks at the press, ${mock.early.length} early`);
          await page.close();
        }
        console.log(engine.name(), place.name, 'the bot check begins at the field, once and unseen; a pass saves the press its own, anything else leaves it as before: PASS');

        // motion on: the spinner turns, and the circle draws its check
        const { page, mock } = await openForm(browser, '', { reducedMotion: 'no-preference' });
        let release;
        mock.held = new Promise((r) => { release = r; });
        await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
        await waitState(page, 'loading');
        if ((await look(page)).running < 1) fail(`${engine.name()}: the spinner is not turning with motion on`);
        // mid-morph the pill is still shrinking around a label wider than it (transparent after loading, but not display:none): the pill must still clip.
        // Sampled inside the page, 50ms after the state flips, so the timing is the page's own.
        await page.evaluate((selector) => {
          const form = document.querySelector(selector);
          new MutationObserver((_, observer) => {
            if (form.dataset.state !== 'success') return;
            observer.disconnect();
            setTimeout(() => {
              const button = form.querySelector('.moss-btn'), label = button.querySelector('.moss-btn__label');
              const b = button.getBoundingClientRect(), l = label.getBoundingClientRect();
              window.__morph = { spills: l.left < b.left - 0.5 || l.right > b.right + 0.5, overflow: getComputedStyle(button).overflowX };
            }, 50);
          }).observe(form, { attributes: true, attributeFilter: ['data-state'] });
        }, place.form);
        release(); mock.held = null;
        await page.waitForFunction(() => window.__morph, null, { timeout: 10000 });
        const morph = await page.evaluate(() => window.__morph);
        if (!morph.spills) fail(`${engine.name()}: the label is no longer wider than the shrinking pill, so this sample proves nothing: ${JSON.stringify(morph)}`);
        if (morph.overflow !== 'hidden') fail(`${engine.name()}: the label spills out of the shrinking pill (overflow ${morph.overflow})`);
        await waitState(page, 'success');
        if ((await page.evaluate((form) => getComputedStyle(document.querySelector(`${form} .moss-btn`)).overflowX, place.form)) !== 'visible') fail(`${engine.name()}: the circle's hit area is still clipped after the morph`);
        await page.waitForFunction((form) => getComputedStyle(document.querySelector(`${form} .moss-btn__check`)).opacity === '1', place.form, { timeout: 5000 });
        console.log(engine.name(), place.name, 'motion on: spinner turning, check drawn: PASS');
        await page.close();

        if (shotsAt) {
          for (const width of [390, 1280]) for (const colorScheme of ['light', 'dark']) {
            const { page, mock } = await openForm(browser, '', { width, colorScheme });
            const name = (s) => `${engine.name()}-${width}-${colorScheme}-${s}`;
            await shot(page, name('idle'));
            let release; mock.held = new Promise((r) => { release = r; });
            await submit(page, mock, { status: 200, body: { subscribed: true, confirmationSent: true } });
            await waitState(page, 'loading'); await shot(page, name('loading'));
            release(); mock.held = null; await waitState(page, 'success'); await shot(page, name('success'));
            await reset(page);
            await submit(page, mock, { status: 503, body: {} });
            await waitState(page, 'error'); await shot(page, name('error'));
            await reset(page);
            mock.challenge = true; mock.holdCaptcha = true;
            await submit(page, mock, { status: 200, body: {} });
            await page.waitForSelector('iframe[src^="https://api.mosspub.com/captcha/"]', { state: 'attached', timeout: 10000 });
            await page.waitForTimeout(1200);
            await page.screenshot({ path: `${shotsAt}/${place.name}-${name('captcha')}.png` });
            await page.close();
          }
        }
      }
    } finally { await browser.close(); }
  }
} finally { await close(); }
