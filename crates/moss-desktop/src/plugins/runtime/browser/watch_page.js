// moss's one script in the page's own world, put in at document start on the
// domains of the folder's channels (`load.rs`). With one wrapper it reads what
// the page is answered for two readers: `loading`, how a draft moss knows stands
// as it opens in its declared editor, and `watching`, the shapes of the answers
// that could say so, never their content (`write.rs`). Nothing it does may change
// a request: the page's own call runs first and its own answer is what the page gets.
(function (job) {
  "use strict";
  var MAX_NAMES = 64, MAX_NAME = 40, MAX_STATE = 8, MAX_NODES = 5000, MAX_DEPTH = 8;
  var MAX_FIELDS = 8, MAX_CANDIDATES = 200, MAX_PATH = 200;
  var MAX_LINES = 20, MAX_WORD = 60, MAX_ADDRESS = 512;
  // How long a loading page is read when moss never says whether it holds the draft.
  var HOLD_MS = 10000;
  // How long shapes are held when moss never says that it watches the page.
  var WATCH_HOLD_MS = 40000, MAX_HELD = 80, MAX_LOOKS = 3;
  var METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE"];
  var W = window, readers = [];

  var onDomain = function (domains, host) {
    return domains.some(function (d) { return host === d || host.slice(-d.length - 1) === "." + d; });
  };
  // Whether the other side heard it and wants what follows.
  var tell = function (type, detail) {
    return !document.dispatchEvent(new CustomEvent(type, { detail: detail, cancelable: true }));
  };
  var quiet = function (f) { try { return f(); } catch (e) { return undefined; } };

  if (W.top !== W || W.opener || location.protocol !== "https:" || location.port || !onDomain(job.domains, location.hostname)) return;
  readers = [loading(), watching()].filter(Boolean);

  // The wrapper goes with its last reader.
  function drop(reader) {
    readers = readers.filter(function (r) { return r !== reader; });
    if (!readers.length) unwrap();
  }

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
    var editor = job.editors.find(function (e) { return e.host === location.hostname && matches(e.path, location.pathname); });
    if (!editor) return null;
    var lines = [], me, timer = setTimeout(stop, HOLD_MS);
    var heard = {
      "-hold": function () { clearTimeout(timer); },
      "-read": function () { tell(job.panel + "-lines", JSON.stringify(lines)); },
      "-stop": stop,
    };
    var listen = function (e) {
      e.preventDefault();
      heard[e.type.slice(job.panel.length)](e.detail);
    };
    Object.keys(heard).forEach(function (kind) { document.addEventListener(job.panel + kind, listen); });
    function stop() {
      clearTimeout(timer);
      Object.keys(heard).forEach(function (kind) { document.removeEventListener(job.panel + kind, listen); });
      drop(me);
    }

    // A value the engine may compare; never cut short, so nothing matches by its start.
    var word = function (value, path, max) {
      path.split(".").forEach(function (key) {
        value = value !== null && typeof value === "object" && Object.prototype.hasOwnProperty.call(value, key) ? value[key] : undefined;
      });
      var plain = typeof value === "string" || typeof value === "boolean" || Number.isSafeInteger(value);
      return plain && String(value).length <= max ? String(value) : null;
    };
    return me = {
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

  // The shapes of the page's requests. They are held here until moss's world,
  // which sees whether the document asks for a password, takes or drops them.
  function watching() {
    var channel = null, held = [], calls = 0, looks = {}, me, timer = setTimeout(stop, WATCH_HOLD_MS);
    // moss's world cancels the event when it wants what follows.
    var ask = function (what, detail) { return tell(channel + what, detail); };
    document.addEventListener(job.panel + "-take", take);
    document.addEventListener(job.panel + "-drop", stop);
    function take(e) {
      if (channel || typeof e.detail !== "string") return;
      channel = e.detail;
      clearTimeout(timer);
      if (!ask("-start")) { stop(); return; }
      e.preventDefault();
      document.addEventListener(channel + "-stop", stop, { once: true });
      ask("-count", String(calls));
      held.splice(0).forEach(function (line) { ask("-write", line); });
    }
    function stop() {
      clearTimeout(timer);
      held = [];
      document.removeEventListener(job.panel + "-take", take);
      document.removeEventListener(job.panel + "-drop", stop);
      drop(me);
    }

    // The draft's id in the page's address; `draft_id` in `write.rs` picks the same one.
    var draftId = function () {
      return (location.pathname.match(/\d{5,}/g) || []).reduce(function (a, b) { return b.length >= a.length ? b : a; }, "");
    };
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
    function shape(write, value) {
      var nodes = 0, fields = {}, count = 0, ids = location.href.match(/\d{5,}/g) || [];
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
            var same = is === "digits" && ids.indexOf(String(word)) >= 0, name = is + " " + at;
            if (!fields[name]) { fields[name] = [at, is, same]; count++; }
            else if (same) fields[name][2] = true;
          }
          walk(word, at, depth + 1);
        });
      })(value, "", 0);
      var rank = function (f) { return f[2] ? -1 : RANK.indexOf(f[1]); };
      write.f = Object.keys(fields).map(function (k) { return fields[k]; }).sort(function (a, b) { return rank(a) - rank(b); }).slice(0, MAX_FIELDS);
    }

    return me = {
      max: 512 * 1024,
      call: function () { calls++; if (channel) ask("-count", "1"); },
      begin: function (method, to, body) {
        var read = method === "GET", key = to.hostname + to.pathname.replace(/\d+/g, "#");
        if (METHODS.indexOf(method) < 0 || !onDomain(job.domains, to.hostname)) return null;
        // A read is looked at until it has given a line, and a few times at most.
        if (read && (looks[key] || 0) >= MAX_LOOKS) return null;
        if (channel && !ask("-ask")) return null;
        if (read) looks[key] = (looks[key] || 0) + 1;
        var id = draftId();
        return {
          key: key, id: id,
          line: {
            m: method, h: to.hostname, p: to.pathname.slice(0, 512),
            i: [hasId(to.pathname, id), hasId(to.search, id), !read && !!id && typeof body === "string" && hasId(body, id), false], n: [], v: [], f: [],
          },
        };
      },
      end: function (call, status, text) {
        var line = call.line, value;
        line.s = status;
        line.j = text !== null && quiet(function () { value = JSON.parse(text); return true; }) === true;
        if (line.j) quiet(function () {
          line.i[3] = hasId(text, call.id);
          shape(line, value);
        });
        if (line.m === "GET") {
          if (!line.f.length) return;
          looks[call.key] = MAX_LOOKS;
        }
        var said = JSON.stringify(line);
        if (channel) ask("-write", said);
        // A page makes many more reads than writes, and they leave the writes their room.
        else if (held.length < (line.m === "GET" ? MAX_HELD - 20 : MAX_HELD)) held.push(said);
      },
    };
  }

  // A call that a reader wants: how to give it the answer, and the most that is
  // read of one. Null for any other.
  function begin(method, url, body) {
    var to = new URL(url, document.baseURI);
    if (to.protocol !== "https:") return null;
    var wanted = readers.map(function (reader) {
      return { reader: reader, call: quiet(function () { return reader.begin(String(method).toUpperCase(), to, body); }) };
    }).filter(function (w) { return w.call; });
    return wanted.length ? {
      max: Math.max.apply(null, wanted.map(function (w) { return w.reader.max; })),
      end: function (status, text) {
        wanted.forEach(function (w) {
          if (readers.indexOf(w.reader) >= 0) quiet(function () { w.reader.end(w.call, status, text !== null && text.length > w.reader.max ? null : text); });
        });
      },
    } : null;
  }
  function counted() { readers.forEach(function (reader) { reader.call(); }); }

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
    if (readers.length) quiet(function () {
      counted();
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
    if (readers.length) quiet(function () { calls.set(xhr, { method: method, url: url }); });
    return answer;
  }
  function send(body) {
    var answer = pageSend.apply(this, arguments);
    var xhr = this;
    if (readers.length) quiet(function () {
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
    readers = [];
    if (W.fetch === fetch) W.fetch = pageFetch;
    if (proto.open === open) proto.open = pageOpen;
    if (proto.send === send) proto.send = pageSend;
  }
})
