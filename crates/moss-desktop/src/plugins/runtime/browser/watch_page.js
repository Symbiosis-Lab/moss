// moss's one script in the page's own world. It reads what the page is answered
// in two moments, with one wrapper: while a draft moss knows loads in its
// declared editor (`loading`, put in at document start, see `load.rs`), and
// while a filled draft is open (`watching`: the shape of the page's writes,
// never their content, see `write.rs`). Nothing it does may change a request:
// the page's own call runs first and its own answer is what the page gets.
(function (job) {
  "use strict";
  var MAX_NAMES = 64, MAX_NAME = 40, MAX_STATE = 8, MAX_NODES = 5000, MAX_DEPTH = 8;
  var MAX_LINES = 20, MAX_WORD = 60, MAX_ADDRESS = 512;
  // How long a loading page is read when moss never says whether it holds the draft.
  var HOLD_MS = 10000;
  var WRITES = ["POST", "PUT", "PATCH", "DELETE"];
  var W = window, reader = null;

  var onDomain = function (domains, host) {
    return domains.some(function (d) { return host === d || host.slice(-d.length - 1) === "." + d; });
  };
  // Whether the other side heard it and wants what follows.
  var tell = function (type, detail) {
    return !document.dispatchEvent(new CustomEvent(type, { detail: detail, cancelable: true }));
  };
  var quiet = function (f) { try { return f(); } catch (e) { return undefined; } };

  // A wrapper put in as the page loaded goes on as the watch: the page may have
  // kept that `fetch`, and a document never has two.
  if (!job.editors && job.panel && tell(job.panel + "-take", job)) return;
  reader = job.editors ? loading() : watching(job);
  if (!reader) return;

  // Whether `path` is `template`: `{id}` is a run of digits, `*` any one segment.
  function matches(template, path) {
    var split = function (p) { return p.replace(/^\/+|\/+$/g, "").split("/"); };
    var want = split(template), has = split(path);
    return want.length === has.length && want.every(function (w, i) {
      return w === "{id}" ? /^\d+$/.test(has[i]) : w === "*" ? has[i] !== "" : w === has[i];
    });
  }

  // The declared answers of a draft's load, as the engine's `Seen`.
  function loading() {
    if (W.top !== W || W.opener || location.protocol !== "https:" || location.port) return null;
    var editor = job.editors.find(function (e) { return e.host === location.hostname && matches(e.path, location.pathname); });
    if (!editor) return null;
    var lines = [], timer = setTimeout(stop, HOLD_MS);
    var heard = {
      "-hold": function () { clearTimeout(timer); },
      "-read": function () { tell(job.panel + "-lines", JSON.stringify(lines)); },
      "-stop": stop,
      "-take": function (next) { leave(); reader = watching(next); if (!reader) unwrap(); },
    };
    var listen = function (e) {
      e.preventDefault();
      heard[e.type.slice(job.panel.length)](e.detail);
    };
    Object.keys(heard).forEach(function (kind) { document.addEventListener(job.panel + kind, listen); });
    function leave() {
      clearTimeout(timer);
      Object.keys(heard).forEach(function (kind) { document.removeEventListener(job.panel + kind, listen); });
    }
    function stop() { leave(); unwrap(); }

    // A value the engine may compare; never cut short, so nothing matches by its start.
    var word = function (value, path, max) {
      path.split(".").forEach(function (key) {
        value = value !== null && typeof value === "object" && Object.prototype.hasOwnProperty.call(value, key) ? value[key] : undefined;
      });
      var plain = typeof value === "string" || typeof value === "boolean" || Number.isSafeInteger(value);
      return plain && String(value).length <= max ? String(value) : null;
    };
    return {
      max: 4 * 1024 * 1024,
      call: function () {},
      begin: function (method, to) {
        if (to.pathname.length > MAX_ADDRESS || !onDomain(editor.domains, to.hostname)) return null;
        var answer = editor.answers.find(function (a) { return a.method.toUpperCase() === method && matches(a.path, to.pathname); });
        return answer && { answer: answer, line: { method: method, path: to.pathname } };
      },
      end: function (call, status, text) {
        if (lines.length >= MAX_LINES) return;
        var value = text === null ? null : quiet(function () { return JSON.parse(text); }), line = call.line;
        line.status = status;
        ["id", "draft", "state", "url"].forEach(function (field) {
          if (call.answer[field]) line[field] = word(value, call.answer[field], field === "url" ? MAX_ADDRESS : MAX_WORD);
        });
        lines.push(line);
      },
    };
  }

  // The page's writes while a filled draft is open. `job` has the channel to
  // speak on, the declared domains, the draft's id and the state words moss knows.
  function watching(job) {
    // moss's world cancels the event when it wants what follows. It answers in
    // the document it watches, so this script landing in a later one does nothing.
    var ask = function (what, detail) { return tell(job.channel + what, detail); };
    if (location.protocol !== "https:" || !onDomain(job.domains, location.hostname) || !ask("-start")) return null;
    document.addEventListener(job.channel + "-stop", unwrap, { once: true });

    // The id as a whole run of digits, not inside a longer one.
    var hasId = function (text) {
      for (var at = text.indexOf(job.id); at >= 0; at = text.indexOf(job.id, at + 1)) {
        if (!/\d/.test(text.charAt(at - 1)) && !/\d/.test(text.charAt(at + job.id.length))) return true;
      }
      return false;
    };

    // The names in an answer, and the few state words moss knows.
    function shape(write, value) {
      var nodes = 0;
      (function walk(v, depth) {
        if (!v || typeof v !== "object" || depth > MAX_DEPTH || ++nodes > MAX_NODES) return;
        if (Array.isArray(v)) { v.slice(0, 20).forEach(function (x) { walk(x, depth + 1); }); return; }
        Object.keys(v).slice(0, 200).forEach(function (key) {
          var word = v[key];
          if (key.length <= MAX_NAME && write.n.length < MAX_NAMES && write.n.indexOf(key) < 0) write.n.push(key);
          if (job.keys.indexOf(key.toLowerCase()) >= 0 && write.v.length < MAX_STATE) {
            if (typeof word === "boolean") write.v.push([key, word]);
            else if (typeof word === "string" && job.values.indexOf(word.toLowerCase()) >= 0) write.v.push([key, word]);
          }
          walk(word, depth + 1);
        });
      })(value, 0);
    }

    return {
      max: 512 * 1024,
      call: function () { ask("-count"); },
      begin: function (method, to, body) {
        if (WRITES.indexOf(method) < 0 || !onDomain(job.domains, to.hostname) || !ask("-ask")) return null;
        return {
          m: method, h: to.hostname, p: to.pathname.slice(0, 512),
          i: [hasId(to.pathname), hasId(to.search), typeof body === "string" && hasId(body), false], n: [], v: [],
        };
      },
      end: function (write, status, text) {
        write.s = status;
        if (text !== null) quiet(function () {
          write.i[3] = hasId(text);
          shape(write, JSON.parse(text));
        });
        ask("-write", JSON.stringify(write));
      },
    };
  }

  // A call the reader that is there now wants: how to give it the answer, and
  // the most it reads of one. Null for any other.
  function begin(method, url, body) {
    var mine = reader, to = new URL(url, document.baseURI);
    var call = to.protocol === "https:" ? mine.begin(String(method).toUpperCase(), to, body) : null;
    return call && {
      max: mine.max,
      end: function (status, text) { if (reader === mine) mine.end(call, status, text); },
    };
  }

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
      reader.call();
      var request = typeof Request === "function" && input instanceof Request ? input : null;
      var call = begin((init && init.method) || (request && request.method) || "GET", request ? request.url : input, init && init.body);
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
      reader.call();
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
