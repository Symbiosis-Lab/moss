// moss's one script for putting an article into a network's editor in the
// browser panel. WebKit runs it as the body of an async function in a content
// world of moss's own, apart from the page's scripts, with the argument `job`:
// where the editor is, the article in parts, and which of moss's fixed
// reshapings to apply. It returns how the fill went, as JSON.
var sleep = function (ms) { return new Promise(function (r) { setTimeout(r, ms); }); };

// Tells one document from the next at the same address. Not
// `performance.timeOrigin`, which need not read the same twice.
function documentId() {
  return window.__mossDocument || (window.__mossDocument = Math.random());
}

// The page asks the person to sign in or prove they are human: a password
// field or a challenge frame on view. No editor is coming without them.
var CHALLENGE = /captcha|arkoselabs|funcaptcha|challenges\.cloudflare\.com/i;
function signIn() {
  var shown = function (el) { return el.getClientRects().length > 0; };
  return Array.from(document.querySelectorAll("input[type=password]")).some(shown)
    || Array.from(document.querySelectorAll("iframe")).some(function (f) { return CHALLENGE.test(f.src) && shown(f); });
}

// `target` is a control (see `control`); null once `ms` passes or a sign-in shows.
async function waitFor(target, ms) {
  var until = Date.now() + (ms || 0);
  for (;;) {
    var el = control(target);
    if (el || Date.now() > until || signIn()) return el;
    await sleep(200);
  }
}

// Pages that enforce Trusted Types refuse a plain string to DOMParser.
var policy = null;
try {
  if (window.trustedTypes) policy = trustedTypes.createPolicy("moss-fill", { createHTML: function (s) { return s; } });
} catch (e) { /* the page's CSP names its policies; parsing below then throws and the fill answers "refused" */ }
var parse = function (html) { return new DOMParser().parseFromString(policy ? policy.createHTML(html) : html, "text/html").body; };

var text = function (el) { return (el.textContent || "").replace(/\s+/g, " ").trim(); };
var rename = function (el, tag) {
  var next = el.ownerDocument.createElement(tag);
  while (el.firstChild) next.appendChild(el.firstChild);
  el.replaceWith(next);
  return next;
};

var RESHAPE = {
  // Two heading levels: the article's top level becomes h1, every deeper one h2.
  headings: function (body, how, top) {
    if (how !== "two-levels") return;
    var all = Array.from(body.querySelectorAll("h1,h2,h3,h4,h5,h6"));
    all.forEach(function (h) { rename(h, +h.tagName[1] === top ? "h1" : "h2"); });
  },
  // One paragraph per row, cells joined by " · "; a header row in bold.
  tables: function (body, how) {
    if (how !== "rows") return;
    body.querySelectorAll("table").forEach(function (table) {
      var out = body.ownerDocument.createDocumentFragment();
      table.querySelectorAll("tr").forEach(function (tr) {
        var cells = Array.from(tr.children).map(text).filter(Boolean);
        if (!cells.length) return;
        var p = body.ownerDocument.createElement("p");
        var line = cells.join(" · ");
        if (tr.querySelector("th")) { var b = body.ownerDocument.createElement("strong"); b.textContent = line; p.appendChild(b); }
        else p.textContent = line;
        out.appendChild(p);
      });
      table.replaceWith(out);
    });
  },
  // One paragraph per line of code, for an editor whose paste keeps no code block.
  code: function (body, how) {
    if (how !== "paragraphs") return;
    body.querySelectorAll("pre").forEach(function (pre) {
      var out = body.ownerDocument.createDocumentFragment();
      pre.textContent.replace(/\n$/, "").split("\n").forEach(function (line) {
        var p = body.ownerDocument.createElement("p");
        // Leading spaces are the code's indentation; an HTML paste would collapse them.
        p.textContent = line.replace(/^ +/, function (s) { return " ".repeat(s.length); }) || " ";
        out.appendChild(p);
      });
      pre.replaceWith(out);
    });
  },
};

// The article's top heading level, over all its parts: a part's own top may be a subheading.
function topLevel(parts) {
  var levels = parts.filter(function (p) { return p.html; }).flatMap(function (p) { return Array.from(parse(p.html).querySelectorAll("h1,h2,h3,h4,h5,h6"), function (h) { return +h.tagName[1]; }); });
  return levels.length ? Math.min.apply(null, levels) : 1;
}

function reshape(html, rules, top) {
  var body = parse(html);
  Object.keys(RESHAPE).forEach(function (k) { RESHAPE[k](body, rules && rules[k], top); });
  return { html: body.innerHTML, text: Array.from(body.children, text).filter(Boolean).join("\n\n") };
}

var toFile = function (p) { return new File([Uint8Array.from(atob(p.base64), function (c) { return c.charCodeAt(0); })], p.name, { type: p.type }); };

function paste(target, data) {
  var dt = new DataTransfer();
  if (data.file) {
    dt.items.add(toFile(data.file));
  } else {
    dt.setData("text/html", data.html);
    dt.setData("text/plain", data.text);
  }
  edit(function () { target.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })); });
}

// An editing command, moss's or the page's inside moss's paste, sends a trusted
// beforeinput, which the guard would cancel as the person's.
function edit(act) {
  var g = window.__mossGuard || {};
  g.editing = true;
  try { act(); } finally { g.editing = false; }
}

// An editor keeping its own selection (ProseMirror) takes the page's from
// selectionchange, which a page without the window's focus never sends itself.
function select(el, range) {
  el.focus();
  var sel = getSelection();
  sel.removeAllRanges();
  sel.addRange(range);
  document.dispatchEvent(new Event("selectionchange"));
}

// `all`: the whole body is selected, so the paste replaces whatever the page drew there.
function caret(el, all) {
  var range = document.createRange();
  range.selectNodeContents(el);
  if (!all) range.collapse(false);
  select(el, range);
}

// An editor may take a selectionchange a task later: wait this long after a select.
var TAKE_MS = 3000, HOST_MS = 15000, SELECT_MS = 150;

// A picture's address the network has not made its own yet.
var local = function (src) { return /^(blob|data|file|webkit-fake-url):/.test(src); };

// The editor's pictures, found again each time: an editor that loads late is drawn anew.
var pictureAddresses = function (target) {
  var el = document.querySelector(target);
  return el ? Array.from(el.querySelectorAll("img[src]"), function (img) { return img.src; }) : [];
};

// Waits until the pictures have stopped changing from `now` and none `waits`;
// `seen` hears each change.
async function settled(target, now, waits, seen) {
  for (var since = Date.now(), until = since + HOST_MS; Date.now() < until; await sleep(100)) {
    var next = pictureAddresses(target);
    if (next.join("\n") !== now.join("\n")) { if (seen) seen(next); now = next; since = Date.now(); }
    else if (Date.now() - since >= TAKE_MS && !now.some(waits)) break;
  }
  return now;
}

// Checks the editor's pictures after an HTML paste, once the editor has
// stopped changing them. A local preview left when the time is up was not taken,
// nor was one still at the site's address where the network is known to keep
// pictures at addresses of its own (`editor.rehosts`). A picture is known by its
// place while all are there, and by its address once some are gone; one whose
// address changed as another went is counted, and the first gone are named.
async function pastedPictures(editor, html, answer) {
  var wanted = Array.from(parse(html).querySelectorAll("img[src]"), function (img) { return img.src; });
  if (!wanted.length) return;
  var waits = function (src) { return local(src) || (editor.rehosts && wanted.indexOf(src) >= 0); };
  var now = wanted, which = wanted.map(function (_, i) { return i; });
  // Which picture each address in `next` is, -1 where that cannot be told.
  var tell = function (next) {
    if (next.length === wanted.length) return next.map(function (_, i) { return i; });
    var told = [];
    next.forEach(function (src) {
      var at = now.findIndex(function (was, i) { return was === src && which[i] >= 0 && told.indexOf(which[i]) < 0; });
      var i = at >= 0 ? which[at] : wanted.findIndex(function (w, j) { return w === src && told.indexOf(j) < 0; });
      told.push(i);
    });
    return told;
  };
  await settled(editor.body, wanted, waits, function (next) { which = tell(next); now = next; });
  var untold = which.filter(function (i, at) { return i < 0 && !waits(now[at]); }).length;
  var gone = wanted.filter(function (_, i) { return which.indexOf(i) < 0; });
  var missing = wanted.filter(function (_, i) { var at = which.indexOf(i); return at >= 0 && waits(now[at]); })
    .concat(gone.slice(0, Math.max(0, gone.length - untold)));
  answer.placed += wanted.length - missing.length;
  missing.forEach(function (src) { answer.missing.push(src); });
}

async function changed(el, before, ms) {
  var until = Date.now() + ms;
  while (Date.now() < until) {
    await sleep(100);
    if (el.innerHTML !== before) return true;
  }
  return false;
}

// Until `el`'s text and picture count have not changed for `quiet` ms, or `ms` passes. A caret or an autosave
// that rewrites attributes does not count, or an editor that does so every moment would hold the fill for `ms`.
async function stillFor(el, quiet, ms) {
  var key = function () { return text(el) + "|" + el.querySelectorAll("img").length; };
  var until = Date.now() + ms, last = key(), since = Date.now();
  while (Date.now() < until && Date.now() - since < quiet) {
    await sleep(100);
    if (key() !== last) { last = key(); since = Date.now(); }
  }
}

// Empty rich editors can contain a paragraph, a trailing break and the separator
// or cursor nodes ProseMirror keeps there. Treat any other element as content, even
// when it has no text; a non-editable node counts only when it shows text or a picture.
var HOLLOW = "p,div,span,br,.ProseMirror-separator,.ProseMirror-trailingBreak,.ProseMirror-gapcursor";
var REAL_PICTURE = "img:not(.ProseMirror-separator), picture, video, canvas";
// The draft this send made, whose page the person has not been shown: nothing in its body is theirs.
var FRESH = false;
function norm(s) {
  return String(s).normalize("NFKC").replace(/[\u2018\u2019]/g, "'").replace(/[\u201c\u201d]/g, '"').replace(/\s+/g, " ").trim();
}
// `el` as its author sees it: a non-editable node (a placeholder, a widget) is the page's own,
// unless it shows a picture.
function cleaned(el) {
  var c = el.cloneNode(true);
  Array.prototype.forEach.call(c.querySelectorAll("[contenteditable=false]"), function (n) {
    if (!n.querySelector(REAL_PICTURE) && !n.matches(REAL_PICTURE)) n.remove();
  });
  return c;
}
function fieldHolds(el, value) {
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) return norm(el.value) === norm(value);
  var c = cleaned(el);
  return norm(c.textContent) === norm(value) && !c.querySelector(":not(" + HOLLOW + "), [role=img]");
}

// A title the page keeps is the one moss typed, though the page may have cut it or
// changed its spacing.
function titleHolds(el, value) {
  if (!el || fieldHolds(el, value)) return !!el;
  var shown = norm(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement ? el.value : text(el)).replace(/(\.\.\.|\u2026)$/, "");
  return shown.length > 0 && norm(value).startsWith(shown);
}

function occupied(el) { return el && !fieldHolds(el, ""); }
function bodyHeld(el) { return !FRESH && occupied(el); }

// What the body holds, as tag names only, `!` for a non-editable one, and its text length.
function shapeOf(el) {
  if (!el) return "";
  var tags = Array.prototype.slice.call(el.children, 0, 8).map(function (n) { return n.tagName.toLowerCase().replace(/[^a-z0-9]/g, "").slice(0, 10) + (n.getAttribute("contenteditable") === "false" ? "!" : ""); });
  return tags.join(",") + "/" + Math.min(99999, el.textContent.length);
}

// The fixed word for what keeps an editor from being filled.
function heldBy(editor, titled) {
  var body = control(editor.body), title = editor.title && control(editor.title);
  if (!body) return "page-changed";
  if (bodyHeld(body)) return text(body).trim() ? "body-text" : "body-node";
  if (occupied(title) && !(titled && titleHolds(title, titled))) return "title";
  return "page-changed";
}

// Some pages draw the editor only after the first upload. A cover, on the
// other hand, needs an editor whose contents we can check before opening it.
function emptyEditor(editor, upload, titled) {
  var body = control(editor.body), title = editor.title && control(editor.title);
  // A title is empty, or the one moss itself put there (`titled`) before the body's fill.
  return !outside() && (body || upload) && !bodyHeld(body) && (!occupied(title) || (titled && titleHolds(title, titled)));
}

async function beforeMedia(editor, upload, titled) {
  if (!emptyEditor(editor, upload, titled)) return false;
  await sleep(1500);
  return !!emptyEditor(editor, upload, titled);
}

// Only an identical article needs no write. A picture count cannot establish
// identity, and an existing picture mark is never ours to replace.
function identical(el, html) {
  var blocks = function (node) { return Array.from(node.childNodes).filter(function (n) { return n.nodeType !== 3 || n.nodeValue.trim(); }); };
  var have = blocks(el), want = blocks(parse(html));
  return have.length === want.length && have.every(function (n, i) { return n.isEqualNode(want[i]); });
}

// How many characters an editor may leave out in one place and still have only tidied the text, and how
// many must agree before two texts are read as back in step. Small, since 8 Chinese characters are a sentence.
var TIDY = 8;

// The most of `want` that `have` leaves out in one place, less what `have` holds there instead. Texts fall
// back in step at the nearest place both agree: the first one found would jump to an opening that repeats.
function lost(want, have) {
  var end = "\u0000".repeat(TIDY), most = 0, w = 0, h = 0;
  want += end;
  have += end;
  while (w < want.length) {
    if (want[w] === have[h]) { w++; h++; continue; }
    var near = Infinity, out = 0, to = h;
    for (var k = 0; k < near && w + k + TIDY <= want.length; k++) {
      var j = have.indexOf(want.substr(w + k, TIDY), h);
      if (j >= 0 && k + j - h < near) { near = k + j - h; out = k; to = j; }
    }
    most = Math.max(most, out - (to - h));
    w += out;
    h = to;
  }
  return most;
}

// Spacing and an editor's own typography (curly quotes, a hyphen that does not break) are not a different text.
function bare(node) { return norm(node.textContent || "").replace(/[\s\u00ad\u200b-\u200d\u2060\ufeff]/g, "").replace(/[\u2010\u2011]/g, "-"); }

// Whether most of what `el` holds is the article's text: a person's own note may quote a sentence of it.
function shares(el, html) {
  var have = plain(bare(cleaned(el))), want = plain(bare(parse(html))), same = 0;
  for (var i = 0; i + TIDY <= have.length; i++) if (want.indexOf(have.substr(i, TIDY)) >= 0) same++;
  return same > 0 && same * 2 > have.length - TIDY;
}

// An editor may draw emoji as pictures, which leaves none of them in its text.
function plain(s) { return s.replace(/[\p{Extended_Pictographic}\p{Emoji_Modifier}\p{Regional_Indicator}\ufe0f\u20e3\u{e0020}-\u{e007f}]/gu, ""); }

// Editors choose their own block spacing and may drop pasted pictures.
// Extra media or text, including a second copy, must never trigger a delete.
// Null when `el` holds what was pasted; else the first difference as numbers and a tag name, never text.
function difference(el, html) {
  var want = parse(html);
  el = cleaned(el);
  var have = bare(el), wanted = bare(want);
  if (have !== wanted) {
    var at = 0;
    while (at < have.length && have[at] === wanted[at]) at++;
    var node = "", seen = 0;
    Array.prototype.some.call(el.childNodes, function (n) {
      seen += bare(n).length;
      if (at >= seen) return false;
      node = n.nodeType === 1 ? n.tagName.toLowerCase().replace(/[^a-z0-9]/g, "").slice(0, 10) : "text";
      return true;
    });
    var sent = plain(wanted), held = plain(have);
    return { half: "text", want: sent.length, have: held.length, at: at, node: node, lost: lost(sent, held) };
  }
  var media = "img:not(.ProseMirror-separator),video,audio,iframe,object,embed,svg,canvas,hr";
  var more = el.querySelectorAll(media).length, less = want.querySelectorAll(media).length;
  return more > less ? { half: "media", want: less, have: more, at: -1, node: "" } : null;
}

async function setTitle(el, value, safe) {
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
    // A framework field keeps its own copy of the value, updated only by the native setter and an input event.
    var proto = el instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
    Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    return el.value === value;
  }
  caret(el);
  await sleep(SELECT_MS);
  if (!safe() || occupied(el)) return false;
  paste(el, { html: "", text: value });
  return text(el) === value.trim();
}

// Each picture's place in the text paste: a paragraph holding only this mark,
// which the picture's own paste then replaces. Where the caret would land after
// a code block, a quote or a picture differs per editor; a selection does not.
var mark = function (i) { return "⟦moss-picture-" + i + "⟧"; };

function selectText(el, needle) {
  var walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    var at = walker.currentNode.nodeValue.indexOf(needle);
    if (at < 0) continue;
    var range = document.createRange();
    range.setStart(walker.currentNode, at);
    range.setEnd(walker.currentNode, at + needle.length);
    select(el, range);
    return document.activeElement === el;
  }
  return false;
}

function unmark(el, marks) {
  marks.forEach(function (m) {
    for (var tries = 0; tries < 3 && selectText(el, m); tries++) edit(function () { document.execCommand("delete"); });
  });
}

// The block a mark sits in, when that block holds nothing but the mark.
function markBlock(el, mark) {
  var node = getSelection().rangeCount ? getSelection().getRangeAt(0).startContainer : null;
  var blk = node && (node.nodeType === 1 ? node : node.parentElement);
  while (blk && blk !== el && blk.parentElement !== el && !/^(P|DIV|LI|H[1-6])$/.test(blk.tagName)) blk = blk.parentElement;
  return blk && blk !== el && blk.textContent === mark ? blk : null;
}

// The mark's paragraph is left empty once its picture stands elsewhere, which
// shows as a blank line under the picture. It is selected whole and deleted by
// the editor's own delete; a collapsed forward delete would eat the next
// paragraph's first letter. A block the editor already dropped, or one holding
// anything, stays, and a delete that changed the text is undone.
function dropEmpty(el, blk) {
  if (!blk || !el.contains(blk) || blk === el || !blk.nextElementSibling) return;
  if (blk.textContent.trim() || blk.querySelector("img,video,iframe,figure")) return;
  var text = el.textContent, range = document.createRange();
  range.selectNode(blk);
  select(el, range);
  edit(function () { document.execCommand("delete"); });
  if (el.textContent !== text) edit(function () { document.execCommand("undo"); });
}

// Where the host drops a picture: its mark's place, which the mark leaves first,
// since a drop inside its text would cut it in two. A drop the page itself leaves
// alone does nothing: WebKit would open the file over the draft. For the
// editor's own picture control (`caret`), the caret is left there instead.
function spot(job) {
  var el = document.querySelector(job.target);
  if (!el || !selectText(el, job.mark)) return {};
  getSelection().getRangeAt(0).startContainer.parentElement.scrollIntoView({ block: "center", behavior: "instant" });
  var r = getSelection().getRangeAt(0).getBoundingClientRect(), x = r.left + 2, y = r.top + r.height / 2;
  window.__mossMarkBlock = job.caret ? null : markBlock(el, job.mark);
  unmark(el, [job.mark]);
  if (job.caret) { select(el, getSelection().getRangeAt(0)); return { x: x, y: y }; }
  var hit = document.elementFromPoint(x, y);
  if (!hit || !el.contains(hit)) return {};
  var until = Date.now() + PASS_MS;
  if (window.__mossGuard) window.__mossGuard.pass = { x: x, y: y, until: until };
  ["dragover", "drop"].forEach(function (type) {
    var ignored = function (e) { if (Date.now() < until) e.preventDefault(); };
    window.addEventListener(type, ignored);
    setTimeout(function () { window.removeEventListener(type, ignored); }, PASS_MS);
  });
  return { x: x, y: y, held: pictureAddresses(job.target) };
}

// Whether the drop since `held` ended in one more picture, at an address of the
// network's own: an earlier one that gets its address late is no new picture.
async function took(job) {
  var hosted = function (all) { return all.filter(function (src) { return !local(src); }).length; };
  var now = await settled(job.target, job.held, local);
  var placed = now.length > job.held.length && hosted(now) > hosted(job.held);
  if (placed) dropEmpty(document.querySelector(job.target), window.__mossMarkBlock);
  window.__mossMarkBlock = null;
  return { placed: placed };
}

async function gone(el, needle, ms) {
  var until = Date.now() + ms;
  while (Date.now() < until) {
    await sleep(100);
    if ((el.textContent || "").indexOf(needle) < 0) return true;
  }
  return false;
}

// Whether a file field's accept list takes this picture: ".png", "image/*" or "image/png".
function accepts(field, picture) {
  var kinds = (field.accept || "").split(",").map(function (k) { return k.trim().toLowerCase(); }).filter(Boolean);
  var ext = "." + picture.name.split(".").pop().toLowerCase(), type = picture.type.toLowerCase();
  return !kinds.length || kinds.some(function (k) {
    return k[0] === "." ? k === ext : /\/\*$/.test(k) ? type.indexOf(k.slice(0, -1)) === 0 : k === type;
  });
}

// The pictures go to the page's file field at once, as a person choosing them
// would; the ones it cannot take (kind, count, unread) are named.
function upload(field, pictures, missing) {
  var dt = new DataTransfer();
  pictures.forEach(function (p) {
    if (!p.picture.base64 || !accepts(field, p.picture) || (dt.files.length && !field.multiple)) missing.push(p.picture.url);
    else dt.items.add(toFile(p.picture));
  });
  if (!dt.files.length) return 0;
  field.files = dt.files;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.dispatchEvent(new Event("change", { bubbles: true }));
  return field.files.length;
}

async function fill(job) {
  FRESH = job.fresh === true;
  // `pastes`: how each picture's paste ended, in the log's fixed words.
  var answer = { result: "filled", placed: 0, missing: [], left: [], pastes: [], url: location.href, page: documentId() };
  var body = null, pictures = [], wait = job.timeout_ms || 20000;
  // With a file field the pictures go there and the editor gets only the text.
  var shots = [], pasted = [], ownMarks = false;
  var title = function () { return job.editor.title && document.querySelector(job.editor.title); };
  var refuse = function (why, held) {
    answer.result = "refused";
    answer.held = held || heldBy(job.editor, job.titled);
    if (body) answer.shape = shapeOf(body);
    answer.why = why || "not-cleared";
    answer.left = [];
    return answer;
  };
  // The body leaves out part of the text; the answer carries about how much. Never held by `body-text`,
  // which a plugin may read as the article having arrived.
  var cut = function () {
    answer.cut = Math.max(answer.diff.lost, answer.diff.want - answer.diff.have);
    return refuse("cut", "body-short");
  };
  var short = function () {
    var d = body && difference(body, shaped.html);
    if (!d || !(d.lost > TIDY)) return false;
    answer.diff = d;
    return true;
  };
  job.parts.forEach(function (p) { (job.editor.upload && p.html === undefined ? shots : pasted).push(p); });
  try {
    if (job.editor.upload) {
      var field = await waitFor(job.editor.upload, wait);
      if (!field) { answer.result = "no-editor"; return answer; }
      if (!(await beforeMedia(job.editor, true, job.titled)) || control(job.editor.upload) !== field || field.files.length) return refuse(undefined, "body-node");
      answer.placed = upload(field, shots, answer.missing);
      // Nothing was chosen, so the page has no reason to draw its editor.
      if (!answer.placed) return refuse("no-upload");
    }
    var ready = await waitFor(job.editor.ready || job.editor.body, wait);
    body = ready && document.querySelector(job.editor.body);
    // After an upload the field was there, so the page did not take the pictures.
    if (!body) { answer.result = job.editor.upload ? "refused" : "no-editor"; answer.why = "no-body"; return answer; }
    if (!job.title && !job.parts.length) return answer;
    var html = pasted.map(function (p) {
      if (p.html !== undefined) return p.html;
      if (!p.picture.base64) { answer.missing.push(p.picture.url); return ""; }
      pictures.push(p.picture);
      return "<p>" + mark(pictures.length) + "</p>";
    }).join("");
    var shaped = reshape(html, job.rules, topLevel(pasted));
    // A saved draft may arrive after the editor. Neither the draft address
    // nor a matching substring tells us which parts the author has edited.
    await stillFor(body, 1500, wait);
    var titleEl = title();
    var current = function () { return control(job.editor.body) === body && title() === titleEl; };
    var same = function () { return titleEl && (job.title || job.titled) && titleHolds(titleEl, job.title || job.titled); };
    var titleTaken = function () { return occupied(titleEl) && !same(); };
    if (!current()) return refuse(undefined, "page-changed");
    if (titleTaken()) return refuse(undefined, "title");
    if (bodyHeld(body)) {
      // An earlier paste that landed late and short.
      if (!FRESH && shares(body, shaped.html) && short()) return cut();
      if (pictures.length || (job.title && job.editor.title && !same()) || !identical(body, shaped.html)) return refuse(undefined, text(body).trim() ? "body-text" : "body-node");
      await pastedPictures(job.editor, shaped.html, answer);
      return answer;
    }
    var hasBody = shaped.text || /<img/i.test(shaped.html);
    if (hasBody) {
      caret(body, FRESH);
      await sleep(SELECT_MS);
      if (!current()) return refuse(undefined, "page-changed");
      if (bodyHeld(body)) return refuse(undefined, text(body).trim() ? "body-text" : "body-node");
      if (titleTaken()) return refuse(undefined, "title");
      var before = body.innerHTML;
      paste(body, shaped);
      if (!(await changed(body, before, 3000))) return refuse("no-change");
      await stillFor(body, 1500, wait);
      body = control(job.editor.body);
      // From here a mark in the text is ours, and no exit leaves it unreported.
      ownMarks = true;
      // A real editor redraws its nodes after a paste: look them up again.
      if (FRESH) titleEl = title();
    }
    // A fresh draft holds nothing but what moss put in, so it goes on whenever the paste
    // arrived (each picture's mark exactly once, no text left out) and logs how the editor reshaped it. A draft
    // that may hold a person's words must still be the very text pasted, in the same nodes.
    if (hasBody && body) answer.diff = difference(body, shaped.html) || undefined;
    var landed = function () {
      body = control(job.editor.body);
      return !!body && !short() && pictures.every(function (_, k) { return (body.textContent.split(mark(k + 1)).length - 1) === 1; });
    };
    var safe = function () { return FRESH ? landed() : body && current() && (hasBody ? !difference(body, shaped.html) : !bodyHeld(body)); };
    var differs = function () { return short() ? cut() : refuse("differs"); };
    if (!safe() || (!FRESH && titleTaken())) return differs();
    if (job.title && job.editor.title && !same()) {
      if (!titleEl || !(await setTitle(titleEl, job.title, safe))) {
        if (!safe() || (!FRESH && occupied(titleEl))) return differs();
        answer.missing.push("title");
      }
      if (!safe()) return differs();
    }
    if (!hasBody) return answer;
    // An editor that shows no change within this long after a picture's paste
    // does not take pasted files, so the rest are not pasted. One with a picture
    // control may only preview a pasted file, so none is pasted.
    var takes = !job.editor.picture;
    for (var i = 0; i < pictures.length; i++) {
      var m = mark(i + 1);
      var picture = pictures[i];
      if (takes && selectText(body, m)) {
        var blk = markBlock(body, m);
        await sleep(SELECT_MS);
        var shown = body.innerHTML;
        paste(body, { file: { name: picture.name, type: picture.type, base64: picture.base64 } });
        takes = await changed(body, shown, TAKE_MS);
        // An upload can take a while once the editor has shown it began.
        var took = takes && await gone(body, m, job.picture_ms || 15000);
        answer.pastes.push(took ? "placed" : takes ? "slow" : "ignored");
        if (took) { dropEmpty(body, blk); answer.placed++; continue; }
      } else answer.pastes.push(takes ? "no-mark" : "skipped");
      // The host drops what a paste leaves, or puts it in through the editor's
      // picture control, and the rest go to it at once.
      if ((job.drops || job.editor.picture) && (body.textContent || "").indexOf(m) >= 0) {
        takes = false;
        answer.left.push({ picture: i + 1, mark: m, url: picture.url });
        continue;
      }
      answer.missing.push(picture.url);
      unmark(body, [m]);
    }
    if (!pictures.length) await pastedPictures(job.editor, shaped.html, answer);
  } catch (e) {
    answer.result = "refused";
    answer.why = "threw";
    answer.error = String(e && e.message || e);
  } finally {
    // A mark left by a throw would stay in the author's draft.
    if (answer.error) answer.left = [];
    for (var k = 0; ownMarks && body && k < pictures.length; k++) {
      if ((body.textContent || "").indexOf(mark(k + 1)) < 0 || answer.left.some(function (l) { return l.picture === k + 1; })) continue;
      if (answer.missing.indexOf(pictures[k].url) < 0) answer.missing.push(pictures[k].url);
      unmark(body, [mark(k + 1)]);
    }
    answer.url = location.href;
  }
  return answer;
}

// A control is a CSS selector, or "text:<words>" for a button or link whose
// text or aria-label is those words and which a click would reach. An open
// dialog's own comes before the page's, even while it can't be pressed yet.
// Nothing on a page outside the editor's addresses (`job.at`) is the editor's:
// a public page's comment field can match its selectors.
var DIALOG = "dialog[open], [role=dialog], [aria-modal=true]";
var outside = function () { return job.at && !job.at.some(function (at) { return location.href.indexOf(at) === 0; }); };
function control(target) {
  if (outside()) return null;
  // An open dialog's own field comes before one the page left behind, as for a named control below.
  if (target.indexOf("text:") !== 0) {
    var all = Array.from(document.querySelectorAll(target));
    return all.find(function (el) { return el.closest(DIALOG); }) || all[0] || null;
  }
  var words = target.slice(5).trim();
  var named = Array.from(document.querySelectorAll("button, a, [role=button]")).filter(function (el) {
    return el.getClientRects().length > 0 && (text(el) === words || (el.getAttribute("aria-label") || "").trim() === words);
  });
  var own = named.filter(function (el) { return el.closest(DIALOG); });
  return (own.length ? own : named).find(reached) || null;
}

function reached(el) {
  if (el.matches(":disabled, [aria-disabled=true]")) return false;
  el.scrollIntoView({ block: "center", behavior: "instant" });
  var r = el.getBoundingClientRect();
  return el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
}

// While the panel is out of sight, the person's own input never reaches the
// page: trusted events are cancelled here, in moss's world, where the page
// cannot remove the listeners. The host's own click or drop is let through once, and a
// file field it leads to opens no chooser: the host gives the field its file.
var POINTER = ["mousedown", "mouseup", "pointerdown", "pointerup", "click", "dragenter", "dragover", "drop"];
var PASS_MS = 5000;
var GUARDED = POINTER.concat(["keydown", "keypress", "keyup", "beforeinput", "compositionstart", "wheel"]);
// The line over a visible page whose guard stays on: dims it and tells a screen reader.
function sign(text) {
  var old = document.getElementById("moss-guard-sign");
  if (old) old.remove();
  if (!text) return;
  var veil = document.createElement("div");
  veil.id = "moss-guard-sign";
  veil.setAttribute("role", "status");
  veil.style.cssText = "position:fixed;inset:0;z-index:2147483647;pointer-events:none;background:rgba(255,255,255,.6);display:flex;align-items:center;justify-content:center;font:600 16px system-ui,sans-serif;color:#222";
  document.documentElement.appendChild(veil);
  requestAnimationFrame(function () { veil.textContent = text; });
}

function guard(on, text) {
  sign(on ? text : "");
  var g = window.__mossGuard;
  if (!g) {
    g = window.__mossGuard = { on: false, pass: null };
    window.addEventListener("click", function (e) {
      var el = e.composedPath()[0];
      if (g.on && el.matches && el.matches("input[type=file]")) e.preventDefault();
    }, true);
    GUARDED.forEach(function (type) {
      window.addEventListener(type, function (e) {
        if (!g.on || !e.isTrusted) return;
        var p = g.pass && Date.now() < g.pass.until ? g.pass : null;
        // The page's editing in answer to moss's drop comes while the pass holds.
        if (type === "beforeinput" && (g.editing || p)) return;
        if (p && POINTER.indexOf(type) >= 0
          && Math.abs(e.clientX - p.x) < 2 && Math.abs(e.clientY - p.y) < 2) return;
        e.preventDefault();
        e.stopImmediatePropagation();
      }, true);
    });
  }
  g.on = on;
  return { on: g.on, dialog: dialogOpen(), editable: editable() };
}

function dialogOpen() {
  return Array.from(document.querySelectorAll("dialog[open], [aria-modal=true]")).some(function (d) { return d.getClientRects().length > 0; });
}

// Whether a press in the part of an editor now on screen would reach it.
function editable() {
  return Array.from(document.querySelectorAll("[contenteditable], textarea")).some(function (el) {
    if (!el.isContentEditable && (el.tagName !== "TEXTAREA" || el.disabled || el.readOnly)) return false;
    var r = el.getBoundingClientRect();
    var left = Math.max(r.left, 0), right = Math.min(r.right, innerWidth), top = Math.max(r.top, 0), bottom = Math.min(r.bottom, innerHeight);
    if (right <= left || bottom <= top) return false;
    return el.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
  });
}

// Whether something the page opened lies over the editor.
function covered(target) {
  var el = control(target);
  if (!el) return false;
  el.scrollIntoView({ block: "center", behavior: "instant" });
  var r = el.getBoundingClientRect();
  var hit = document.elementFromPoint(r.left + r.width / 2, Math.min(r.top + r.height / 2, innerHeight - 1));
  return !!hit && !el.contains(hit) && !hit.contains(el) || dialogOpen();
}

// The watch over the panel's page. The page's world reports on DOM events
// (`watch_page.js`), which the page can see and fake: this only decides when
// they may be taken, and holds them for the host's next call.
function watch(job) {
  var w = window.__mossWatch;
  if (w && job.channel === w.channel) return w;
  if (w) w.stop();
  if (job.step !== "watch-start") return null;
  var taken = 0, reads = 0, second = 0, inSecond = 0, answers = 0;
  w = window.__mossWatch = { channel: job.channel, on: true, held: [], seen: [], signIn: false, counted: 0, timed: 0, wake: null };
  var host = function () {
    return location.protocol === "https:" && job.domains.some(function (d) {
      return location.hostname === d || location.hostname.slice(-d.length - 1) === "." + d;
    });
  };
  w.open = function () {
    if (!w.on) return false;
    if (signIn()) { w.signIn = true; w.held = []; w.seen = []; w.stop(); return false; }
    return host();
  };
  var heard = {
    "-start": function () { return w.open(); },
    "-ask": function () { return w.open(); },
    "-count": function (detail) { if (w.on) w.counted += +detail || 0; return false; },
    "-write": function (detail) {
      if (typeof detail !== "string" || detail.length > 16384 || !w.open()) return false;
      // Reads have a budget of their own, so that they never take a write's place.
      if (/"m":"GET"/.test(detail)) return ++reads <= 100 && !!w.held.push(detail);
      var now = Math.floor(Date.now() / 1000);
      if (now !== second) { second = now; inSecond = 0; }
      if (++inSecond > 10 || ++taken > 200) return false;
      w.held.push(detail);
      return true;
    },
    // Declared answers, on a budget apart from the shapes so they never crowd one out.
    "-seen": function (detail) {
      return typeof detail === "string" && detail.length <= 2048 && w.open() && ++answers <= 100 && !!w.seen.push(detail);
    },
  };
  var listen = function (e) {
    if (!heard[e.type.slice(job.channel.length)](e.detail)) return;
    e.preventDefault();
    if ((w.held.length || w.seen.length) && w.wake) w.wake();
  };
  Object.keys(heard).forEach(function (kind) { document.addEventListener(job.channel + kind, listen); });
  var timing = new PerformanceObserver(function (list) {
    w.timed += list.getEntries().filter(function (e) { return /^(fetch|xmlhttprequest|beacon)$/.test(e.initiatorType); }).length;
  });
  timing.observe({ type: "resource", buffered: true });
  w.stop = function () {
    if (!w.on) return;
    w.on = false;
    timing.disconnect();
    Object.keys(heard).forEach(function (kind) { document.removeEventListener(job.channel + kind, listen); });
    document.dispatchEvent(new CustomEvent(job.channel + "-stop"));
    if (w.wake) w.wake();
  };
  return w;
}

// Take the page's script over once the document is there and asks for no
// password; what it held of one that does is thrown away.
async function watchStart(job) {
  var until = Date.now() + job.ms, say = function (what, detail) {
    return !document.dispatchEvent(new CustomEvent(job.panel + what, { detail: detail, cancelable: true }));
  };
  while (document.readyState === "loading") {
    if (Date.now() > until) return { open: false };
    await sleep(200);
  }
  for (var settled = Date.now() + job.settle; !signIn() && Date.now() < settled;) await sleep(100);
  var w = watch(job);
  if (!w.open()) { say("-drop"); return { open: false }; }
  if (say("-take", job.channel)) return { open: true };
  w.stop();
  return { open: false };
}

// Answers as soon as something is held, or empty when the time is up.
async function watchTake(job) {
  var w = watch(job);
  if (!w) return { gone: true };
  for (var until = Date.now() + job.ms; w.on && !w.held.length && !w.seen.length && Date.now() < until;) {
    await new Promise(function (r) { w.wake = r; setTimeout(r, Math.min(1000, job.ms)); });
  }
  w.wake = null;
  w.open();
  return { writes: w.held.splice(0), seen: w.seen.splice(0), signIn: w.signIn, gone: !w.on, url: location.href, page: documentId(), missed: Math.max(0, w.timed - w.counted) };
}

// What `watch_page.js` kept of the load in the page opened to read it: its
// matched lines, or none where the reader is not in.
function loadLines(panel) {
  var lines = [];
  var hear = function (e) {
    try { if (typeof e.detail === "string" && e.detail.length <= 65536) lines = JSON.parse(e.detail); } catch (_) { /* the page's own event */ }
  };
  document.addEventListener(panel + "-lines", hear);
  document.dispatchEvent(new CustomEvent(panel + "-read", { cancelable: true }));
  document.removeEventListener(panel + "-lines", hear);
  return Array.isArray(lines) ? lines : [];
}

// What the page was answered as it loaded the draft `job.id`: read as soon as an
// answer names it, else when `job.ms` is up or the page asks for a password.
async function loadRead(job) {
  // An id may come wrapped, as in `urn:li:fsd_firstPartyArticle:{id}`: the id is there when no digit touches it.
  var holds = function (v) {
    var text = String(v);
    for (var at = job.id ? text.indexOf(job.id) : -1; at >= 0; at = text.indexOf(job.id, at + 1)) {
      if (!/\d/.test(text.charAt(at - 1)) && !/\d/.test(text.charAt(at + job.id.length))) return true;
    }
    return false;
  };
  var named = function (l) { return holds(l.id) || holds(l.draft) || String(l.path).split("/").indexOf(job.id) >= 0; };
  for (var until = Date.now() + job.ms; ; await sleep(200)) {
    var lines = loadLines(job.panel);
    if (lines.some(named) || signIn() || Date.now() > until) return { seen: lines, url: location.href };
  }
}

// How many of `target` the page shows; a `text:` control is one or none.
function matches(target) {
  if (target.indexOf("text:") === 0) return control(target) ? 1 : 0;
  return outside() ? 0 : document.querySelectorAll(target).length;
}

// Counts only, so a picture that does not land can be told from a dialog left open, a stale file field or a
// disabled confirm button: the figures `done` matches, whether a dialog is open, the page's file fields, whether
// the field holds a file and sits in a dialog, and the confirm button's number, state and place.
function probe(job) {
  var field = job.field && control(job.field);
  var words = job.confirm && job.confirm.indexOf("text:") === 0 ? job.confirm.slice(5).trim() : null;
  var named = words ? Array.from(document.querySelectorAll("button, a, [role=button]")).filter(function (el) {
    return el.getClientRects().length > 0 && (text(el) === words || (el.getAttribute("aria-label") || "").trim() === words);
  }) : job.confirm ? Array.from(document.querySelectorAll(job.confirm)) : [];
  var own = named.filter(function (el) { return el.closest(DIALOG); });
  var next = (own.length ? own : named)[0];
  return {
    figures: matches(job.done), dialog: Array.from(document.querySelectorAll(DIALOG)).filter(function (d) { return d.getClientRects().length > 0; }).length, inputs: document.querySelectorAll("input[type=file]").length,
    files: field && field.files ? field.files.length : 0, field: field ? (field.closest(DIALOG) ? 2 : 1) : 0,
    confirms: named.length, enabled: next && !next.matches(":disabled, [aria-disabled=true]") ? 1 : 0, own: own.length,
  };
}

// One host step around the fill (the host clicks natively between steps).
async function step(job) {
  if (job.step === "first" || job.step === "file") FRESH = job.fresh === true;
  if (job.step === "guard") return guard(job.on, job.sign);
  if (job.step === "spot") return spot(job);
  if (job.step === "took") return took(job);
  if (job.step === "unmark") {
    var body = document.querySelector(job.target);
    if (body) unmark(body, job.marks);
    return {};
  }
  if (job.step === "state") return { page: documentId(), covered: covered(job.target) };
  if (job.step === "sign-in") {
    for (var until = Date.now() + (job.ms || 0); !signIn(); await sleep(200)) if (Date.now() > until) return { signIn: false };
    return { signIn: true };
  }
  if (job.step === "load-read") return loadRead(job);
  if (job.step === "watch-start") return watchStart(job);
  if (job.step === "watch") return watchTake(job);
  if (job.step === "watch-stop") { var w = window.__mossWatch; if (w && w.channel === job.channel) w.stop(); return {}; }
  if (job.step === "first") {
    for (var end = Date.now() + job.ms; ; await sleep(200)) {
      var first = job.targets.findIndex(control);
      if (first === 1 && job.editor) {
        var safe = await beforeMedia(job.editor, false, job.titled);
        var seen = { first: job.targets.findIndex(control), safe: safe };
        if (!safe) { seen.held = heldBy(job.editor, job.titled); seen.shape = shapeOf(control(job.editor.body)); }
        return seen;
      }
      if (first >= 0 || Date.now() > end || signIn()) return { first: first };
    }
  }
  // A picture control's `done` matches every picture placed before this one,
  // so the host counts them first and waits for one more.
  if (job.step === "probe") return probe(job);
  if (job.step === "count") return { count: matches(job.target) };
  if (job.step === "wait" && job.than) {
    for (var by = Date.now() + job.ms; ; await sleep(100)) {
      if (matches(job.target) > job.than) return { found: true };
      if (Date.now() > by) return { found: false };
    }
  }
  if (job.step === "locate" && window.__mossGuard) window.__mossGuard.pass = null;
  var el = await waitFor(job.target, job.ms);
  if (job.step === "wait") return { found: !!el };
  if (!el) return {};
  if (job.step === "locate") {
    el.scrollIntoView({ block: "center", behavior: "instant" });
    var r = el.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
    if (window.__mossGuard) window.__mossGuard.pass = { x: x, y: y, until: Date.now() + 2000 };
    return { x: x, y: y };
  }
  if (job.step === "click") { el.click(); return { clicked: true }; }
  if (job.step === "file") {
    if (job.editor && (!emptyEditor(job.editor, false, job.titled) || el.files.length || (job.done && control(job.done)))) return { blocked: true, held: heldBy(job.editor, job.titled), shape: shapeOf(control(job.editor.body)) };
    var dt = new DataTransfer();
    dt.items.add(toFile(job.picture));
    el.files = dt.files;
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return { placed: el.files.length > 0 };
  }
  return {};
}

job = typeof job === "string" ? JSON.parse(job) : job;
return JSON.stringify(await (job.step ? step(job) : fill(job)));
