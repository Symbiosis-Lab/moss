// moss's one script in the page's own world, put in at document start on the
// domains of the folder's channels (`load.rs`). In the panel it reads the shapes
// of the answers that could say how a draft stands, never their content
// (`write.rs`). In the page opened out of sight to read a draft's load, which has
// a declared `editor`, it reads that load's answers alone.
// Nothing it does may change a request: the page's own call runs first and its
// own answer is what the page gets.
(function (job) {
  "use strict";
  var MAX_NAMES = 64, MAX_NAME = 40, MAX_STATE = 8, MAX_NODES = 5000, MAX_DEPTH = 8;
  var MAX_FIELDS = 8, MAX_CANDIDATES = 200, MAX_PATH = 200;
  var MAX_LINES = 20, MAX_WORD = 60, MAX_ADDRESS = 512;
  var READ_MAX = 512 * 1024;
  // How long shapes are held when moss never says that it watches the page; the declared
  // answers (at most MAX_LINES) are held for as long as the page lives, to be given at a take.
  var WATCH_HOLD_MS = 40000, MAX_HELD = 80, MAX_LOOKS = 3;
  var METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE"];
  var W = window, reader = null;

  var onDomain = function (domains, host) {
    return domains.some(function (d) { return host === d || host.slice(-d.length - 1) === "." + d; });
  };
  // Whether the other side heard it and wants what follows.
  var tell = function (type, detail) {
    return !document.dispatchEvent(new CustomEvent(type, { detail: detail, cancelable: true }));
  };
  var quiet = function (f) { try { return f(); } catch (e) { return undefined; } };

  if (W.top !== W || W.opener || location.protocol !== "https:" || location.port || !onDomain(job.domains, location.hostname)) return;
  reader = job.editor ? loading() : watching();

  // Whether `path` is `template`: `{id}` is a run of digits, `*` any one segment.
  function matches(template, path) {
    var split = function (p) { return p.replace(/^\/+|\/+$/g, "").split("/"); };
    var want = split(template), has = split(path);
    return want.length === has.length && want.every(function (w, i) {
      return w === "{id}" ? /^\d+$/.test(has[i]) : w === "*" ? has[i] !== "" : w === has[i];
    });
  }

  // The id as a whole run of digits, not inside a longer one.
  var hasId = function (text, id) {
    for (var at = id ? text.indexOf(id) : -1; at >= 0; at = text.indexOf(id, at + 1)) {
      if (!/\d/.test(text.charAt(at - 1)) && !/\d/.test(text.charAt(at + id.length))) return true;
    }
    return false;
  };

  // What a field's value looks like, where it could be the draft's id, state or address.
  var kind = function (key, value) {
    if (job.keys.indexOf(key.toLowerCase()) >= 0 && (typeof value === "boolean" || typeof value === "string" || Number.isSafeInteger(value))) return "state";
    if (typeof value === "string" && /^https:\/\//i.test(value)) {
      return quiet(function () { return onDomain(job.domains, new URL(value).hostname) ? "address" : null; }) || null;
    }
    if (!/(id|ids|urn|uuid)$/i.test(key) || typeof value === "boolean") return null;
    if (/^\d{5,}$/.test(String(value))) return "digits";
    return typeof value === "string" && /^[\w:(),.%-]{6,120}$/.test(value) ? "other" : null;
  };
  var RANK = ["state", "address", "digits", "other"];

  // The names in an answer, the few state words moss knows, and the fields by which
  // a declaration could read it: the address's own id first, one entry for each.
  function shape(write, value, ids) {
    var nodes = 0, fields = {}, count = 0;
    (function walk(v, path, depth) {
      if (!v || typeof v !== "object" || depth > MAX_DEPTH || ++nodes > MAX_NODES) return;
      if (Array.isArray(v)) { v.slice(0, 20).forEach(function (x) { walk(x, path + "[]", depth + 1); }); return; }
      Object.keys(v).slice(0, 200).forEach(function (key) {
        var word = v[key], at = path ? path + "." + key : key;
        if (key.length <= MAX_NAME && write.n.length < MAX_NAMES && write.n.indexOf(key) < 0) write.n.push(key);
        if (job.keys.indexOf(key.toLowerCase()) >= 0 && write.v.length < MAX_STATE) {
          if (typeof word === "boolean") write.v.push([key, word]);
          else if (typeof word === "string" && job.values.indexOf(word.toLowerCase()) >= 0) write.v.push([key, word]);
        }
        var is = at.length <= MAX_PATH && count < MAX_CANDIDATES ? kind(key, word) : null;
        if (is) {
          var same = (is === "digits" || is === "other") && ids.some(function (id) { return hasId(String(word), id); }), name = is + " " + at;
          if (!fields[name]) { fields[name] = [at, is, same]; count++; }
          else if (same) fields[name][2] = true;
        }
        walk(word, at, depth + 1);
      });
    })(value, "", 0);
    var rank = function (f) { return f[2] ? -1 : RANK.indexOf(f[1]); };
    write.f = Object.keys(fields).map(function (k) { return fields[k]; }).sort(function (a, b) { return rank(a) - rank(b); }).slice(0, MAX_FIELDS);
  }

  // A value the engine may compare; never cut short, so nothing matches by its start.
  // A `*` is the one key of an object whose key the page names by operation.
  var walk = function (value, path) {
    path.split(".").forEach(function (key) {
      var plain = value !== null && typeof value === "object" && !Array.isArray(value), keys = plain ? Object.keys(value) : [];
      if (key === "*" && keys.length === 1) key = keys[0];
      value = value !== null && typeof value === "object" && Object.prototype.hasOwnProperty.call(value, key) ? value[key] : undefined;
    });
    return value;
  };
  var word = function (value, path, max) {
    value = walk(value, path);
    var plain = typeof value === "string" || typeof value === "boolean" || Number.isSafeInteger(value);
    return plain && String(value).length <= max ? String(value) : null;
  };

  // A declared answer's reply `value` as the engine's `Seen` lines. A list's `*`
  // (one, mid-path) gives one line for each entry that has an id, each field read
  // from that entry, the one `holds` names first so a cap never drops it; with
  // none, one line says what the answer lacked.
  function seenOf(answer, request, status, value, holds) {
    var fields = ["id", "draft", "state", "url"].filter(function (field) { return answer[field]; });
    var names = answer.draft ? "draft" : answer.id ? "id" : null;
    var list = names && answer[names].split(".*.")[0], star = list + ".*.";
    var entries = names && answer[names].indexOf(star) === 0 ? walk(value, list) : null;
    var lineOf = function (entry) {
      var line = { method: request.method, path: request.path, status: status };
      fields.forEach(function (field) {
        var path = answer[field], max = field === "url" ? MAX_ADDRESS : MAX_WORD;
        line[field] = entry !== undefined && path.indexOf(star) === 0 ? word(entry, path.slice(star.length), max) : word(value, path, max);
      });
      return line;
    };
    var found = Array.isArray(entries) ? entries.map(lineOf).filter(function (line) { return line[names] !== null; }) : [];
    found.sort(function (x, y) { return holds(y[names]) - holds(x[names]); });
    return found.length ? found : [lineOf(undefined)];
  }

  // The declared answers of a draft's load, as the engine's `Seen`, kept for
  // `fill_editor.js` to read.
  function loading() {
    var editor = job.editor;
    if (editor.host !== location.hostname || !matches(editor.path, location.pathname)) return null;
    var lines = [], me, taken = {};
    // The draft's id as the editor's address names it.
    var want = editor.path.replace(/^\/+|\/+$/g, "").split("/"), has = location.pathname.replace(/^\/+|\/+$/g, "").split("/");
    var draftId = has[want.indexOf("{id}")];
    var holds = function (v) { return hasId(String(v), draftId); };
    // A page may carry an answer in its own HTML and never fetch it: LinkedIn's
    // editor puts its draft in a hidden <code id="datalet-X"> naming the request,
    // with the body in <code id="X">. Each is read once, as if it had been fetched.
    function carried() {
      document.querySelectorAll('code[id^="datalet-"]').forEach(function (named) {
        quiet(function () {
          if (taken[named.id]) return;
          taken[named.id] = true;
          var said = JSON.parse(named.textContent), body = document.getElementById(said.body), to = new URL(said.request, location.href);
          if (!body || !editor.answers.some(function (a) { return matches(a.path, to.pathname); })) return;
          var call = me.begin(String(said.method || "GET").toUpperCase(), to);
          if (call) me.end(call, said.status, body.textContent);
        });
      });
    }
    document.addEventListener("DOMContentLoaded", carried);
    document.addEventListener(job.panel + "-read", function (e) {
      e.preventDefault();
      carried();
      tell(job.panel + "-lines", JSON.stringify(lines));
    });
    return me = {
      max: 4 * 1024 * 1024,
      call: function () {},
      begin: function (method, to) {
        if (to.pathname.length > MAX_ADDRESS || !onDomain(editor.domains, to.hostname)) return null;
        var answer = editor.answers.find(function (a) { return a.method.toUpperCase() === method && matches(a.path, to.pathname); });
        return answer ? { answer: answer, line: { method: method, path: to.pathname } } : null;
      },
      end: function (call, status, text) {
        var value = text === null ? null : quiet(function () { return JSON.parse(text); });
        seenOf(call.answer, call.line, status, value, holds).forEach(function (line) { if (lines.length < MAX_LINES) lines.push(line); });
      },
    };
  }

  // The shapes of the page's requests. They are held here until moss's world,
  // which sees whether the document asks for a password, takes or drops them.
  // An answer a channel declares for a press on Publish is also read, as the
  // engine's `Seen`, and held on a budget of its own until moss's world takes the
  // page, then given in order: a press made before the take is not lost, whenever
  // the take comes. Only the shapes are dropped after WATCH_HOLD_MS.
  function watching() {
    var channel = null, held = [], answered = [], expired = false, calls = 0, looks = {}, timer = setTimeout(expire, WATCH_HOLD_MS);
    // moss's world cancels the event when it wants what follows.
    var ask = function (what, detail) { return tell(channel + what, detail); };
    document.addEventListener(job.panel + "-take", take);
    document.addEventListener(job.panel + "-drop", stop);
    var answer = function (line) {
      if (channel) ask("-seen", line);
      // The press is the last answer of all: an editor's saves before it may be many.
      else if (answered.push(line) > MAX_LINES) answered.shift();
    };
    function expire() { expired = true; held = []; }
    function take(e) {
      if (channel || typeof e.detail !== "string") return;
      channel = e.detail;
      clearTimeout(timer);
      if (!ask("-start")) { stop(); return; }
      e.preventDefault();
      document.addEventListener(channel + "-stop", stop, { once: true });
      ask("-count", String(calls));
      held.splice(0).forEach(function (line) { ask("-write", line); });
      answered.splice(0).forEach(function (line) { ask("-seen", line); });
    }
    function stop() {
      clearTimeout(timer);
      held = [];
      answered = [];
      document.removeEventListener(job.panel + "-take", take);
      document.removeEventListener(job.panel + "-drop", stop);
      unwrap();
    }

    // The draft's id in the page's address; `draft_id` in `write.rs` picks the same one.
    var draftId = function () {
      return (location.pathname.match(/\d{5,}/g) || []).reduce(function (a, b) { return b.length >= a.length ? b : a; }, "");
    };
    // Calls that share one address are told apart by the name the site's code gives
    // each: `/graphql/<hash>/<Name>`, or `queryId` or `operationName` in the query or body.
    var operation = function (to, sent) {
      var at = to.pathname.split("/"), g = at.indexOf("graphql"), said = [g > 0 && at[g + 2]];
      ["operationName", "queryId"].forEach(function (key) { said.push(to.searchParams.get(key), sent && sent[key]); });
      return said.map(function (s) { return typeof s === "string" ? s.split(".")[0] : ""; })
        .find(function (s) { return s.length <= MAX_WORD && /^[A-Za-z]+[a-z][A-Z][A-Za-z]*$/.test(s); }) || "";
    };
    var pressed = function (method, to) {
      var answer = null;
      (job.press || []).some(function (p) {
        if (to.pathname.length > MAX_ADDRESS || !onDomain(p.domains, to.hostname)) return false;
        answer = p.answers.find(function (a) { return a.method.toUpperCase() === method && matches(a.path, to.pathname); }) || null;
        return !!answer;
      });
      return answer;
    };
    // A picture or other file in the body, whatever its wrapping: only that it is one is kept.
    var fileBody = function (b) {
      return b instanceof Blob || b instanceof ArrayBuffer || ArrayBuffer.isView(b) || (b instanceof FormData && Array.from(b.values()).some(function (v) { return v instanceof Blob; }));
    };
    return {
      max: 512 * 1024,
      call: function () { calls++; if (channel) ask("-count", "1"); },
      begin: function (method, to, body) {
        var read = method === "GET", text = !read && typeof body === "string" ? body : null;
        var id = draftId(), sent = id && text && text.length <= READ_MAX && quiet(function () { return JSON.parse(text); }) || null, op = operation(to, sent);
        var key = to.hostname + to.pathname.replace(/\d+/g, "#") + " " + op;
        if (METHODS.indexOf(method) < 0 || !onDomain(job.domains, to.hostname)) return null;
        var press = pressed(method, to);
        // A read is looked at until it has given a line, and a few times at most.
        if (read && !press && (looks[key] || 0) >= MAX_LOOKS) return null;
        if (channel && !ask("-ask")) return null;
        if (read) looks[key] = (looks[key] || 0) + 1;
        var states = { n: [], v: [], f: [] };
        if (sent) quiet(function () { shape(states, sent, []); });
        // `undefined` leaves a name out of the line.
        return {
          key: key, id: id, press: press && { answer: press, method: method, path: to.pathname },
          line: {
            m: method, h: to.hostname, p: to.pathname.slice(0, 512),
            i: [hasId(to.pathname, id), hasId(to.search, id), !!id && !!text && hasId(text, id), false], n: [], v: [], f: [],
            o: op || undefined, b: states.v.length ? states.v : undefined, u: !read && !!body && text === null || undefined, x: !read && fileBody(body) || undefined,
          },
        };
      },
      end: function (call, status, text) {
        var line = call.line, value;
        line.s = status;
        line.j = text !== null && quiet(function () { value = JSON.parse(text); return true; }) === true;
        if (line.j) quiet(function () {
          line.i[3] = hasId(text, call.id);
          shape(line, value, location.href.match(/\d{5,}/g) || []);
        });
        if (call.press && call.press.answer.request) {
          // The reply has nothing to read: the request that names this draft, and a status, are the answer.
          if (call.id && (line.i[0] || line.i[1] || line.i[2])) {
            answer(JSON.stringify({ method: call.press.method, path: call.press.path, status: status, draft: call.id, state: call.press.answer.state, url: location.href }));
          }
        } else if (call.press) {
          var holds = function (v) { return hasId(String(v), call.id); };
          seenOf(call.press.answer, call.press, status, line.j ? value : null, holds).slice(0, MAX_LINES).forEach(function (seen) { answer(JSON.stringify(seen)); });
        }
        if (line.m === "GET") {
          if (!line.f.length) return;
          looks[call.key] = MAX_LOOKS;
        }
        var said = JSON.stringify(line);
        if (channel) ask("-write", said);
        // A page makes many more reads than writes, and they leave the writes their room.
        else if (!expired && held.length < (line.m === "GET" ? MAX_HELD - 20 : MAX_HELD)) held.push(said);
      },
    };
  }

  // A call that a reader wants: how to give it the answer, and the most that is
  // read of one. Null for any other.
  function begin(method, url, body) {
    var to = new URL(url, document.baseURI);
    if (to.protocol !== "https:") return null;
    var r = reader, call = r && quiet(function () { return r.begin(String(method).toUpperCase(), to, body); });
    if (!call) return null;
    var limit = call.max || r.max;
    return {
      max: limit,
      end: function (status, text) {
        if (reader === r) quiet(function () { r.end(call, status, text !== null && text.length > limit ? null : text); });
      },
    };
  }
  function counted() { reader.call(); }

  var isJson = function (type) { return /\bjson\b/i.test(type || ""); };

  // The text of a clone, or null past the limit; the reader is let go either way.
  async function read(response, max) {
    var body = response.body.getReader(), decoder = new TextDecoder(), text = "", size = 0;
    for (;;) {
      var next = await body.read();
      if (next.done) return text + decoder.decode();
      size += next.value.length;
      if (size > max) { quiet(function () { body.cancel().catch(function () {}); }); return null; }
      text += decoder.decode(next.value, { stream: true });
    }
  }

  var pageFetch = W.fetch;
  function fetch(input, init) {
    var answer = pageFetch.apply(this, arguments);
    if (reader) quiet(function () {
      counted();
      var request = typeof Request === "function" && input instanceof Request ? input : null;
      var call = begin((init && init.method) || (request && request.method) || "GET", request ? request.url : input, (init && init.body) || (request && request.body));
      if (!call) return;
      answer.then(function (response) {
        quiet(function () {
          var small = !(+response.headers.get("content-length") > call.max);
          var json = small && response.body && isJson(response.headers.get("content-type"));
          if (!json) { call.end(response.status, null); return; }
          read(response.clone(), call.max).then(function (text) { call.end(response.status, text); }, function () { call.end(response.status, null); }).catch(function () {});
        });
      }, function () { quiet(function () { call.end(0, null); }); });
    });
    return answer;
  }
  W.fetch = fetch;

  var proto = W.XMLHttpRequest.prototype, pageOpen = proto.open, pageSend = proto.send, calls = new WeakMap();
  function open(method, url) {
    var answer = pageOpen.apply(this, arguments);
    var xhr = this;
    if (reader) quiet(function () { calls.set(xhr, { method: method, url: url }); });
    return answer;
  }
  function send(body) {
    var answer = pageSend.apply(this, arguments);
    var xhr = this;
    if (reader) quiet(function () {
      counted();
      var opened = calls.get(xhr);
      var call = opened && begin(opened.method, opened.url, body);
      if (!call) return;
      xhr.addEventListener("loadend", function () {
        quiet(function () {
          var text = null;
          if (isJson(xhr.getResponseHeader("content-type")) && !(+xhr.getResponseHeader("content-length") > call.max)) {
            if (xhr.responseType === "" || xhr.responseType === "text") text = xhr.responseText;
            else if (xhr.responseType === "json") text = JSON.stringify(xhr.response);
          }
          call.end(xhr.status, text !== null && text.length > call.max ? null : text);
        });
      }, { once: true });
    });
    return answer;
  }
  proto.open = open;
  proto.send = send;

  // Put back what is still ours; what the page wrapped since just passes through.
  function unwrap() {
    reader = null;
    if (W.fetch === fetch) W.fetch = pageFetch;
    if (proto.open === open) proto.open = pageOpen;
    if (proto.send === send) proto.send = pageSend;
  }
})
