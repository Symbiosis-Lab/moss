//#region src/contract/shortcodes.generated.ts
/** Each width word an opening line takes, and the width it sets (`full` is `screen`; `body` is the default). */
const WIDTH_TOKENS = [
	["body", "body"],
	["wide", "wide"],
	["page", "page"],
	["screen", "screen"],
	["full", "screen"]
];
const SHORTCODES = [
	{
		name: "subscribe",
		attrs: [{ name: "button" }, { name: "placeholder" }],
		canonicalTemplate: "subscribe {button=\"${1:Subscribe}\"}\n:::",
		authorable: true
	},
	{
		name: "buttons",
		attrs: [],
		canonicalTemplate: "buttons\n[${1:Get started}](${2:/})\n:::",
		authorable: true
	},
	{
		name: "gallery",
		attrs: [
			{
				name: "per-line",
				range: [1, 6]
			},
			{
				name: "wide",
				flag: true,
				group: "width"
			},
			{
				name: "page",
				flag: true,
				group: "width"
			},
			{
				name: "screen",
				flag: true,
				group: "width"
			}
		],
		canonicalTemplate: "gallery ${1:3}\n![](${2:photo.jpg})\n:::",
		authorable: true,
		count: {
			ratio: false,
			layoutWords: ["rows", "marquee"]
		}
	},
	{
		name: "hero",
		attrs: [
			{
				name: "image",
				assetKinds: ["Image", "Video"]
			},
			{
				name: "wide",
				flag: true,
				group: "width"
			},
			{
				name: "page",
				flag: true,
				group: "width"
			},
			{
				name: "screen",
				flag: true,
				group: "width"
			},
			{ name: "alt" },
			{ name: "caption" },
			{ name: "header" },
			{ name: "mobile" },
			{ name: "align" },
			{ name: "panel" },
			{ name: "fade" },
			{ name: "max-height" },
			{ name: "dark" },
			{ name: "from" }
		],
		assetAttr: "image",
		canonicalTemplate: "hero {image=${1:photo.jpg}}\n# ${2:Title}\n${3:Subtitle}\n:::",
		authorable: true
	},
	{
		name: "grid",
		attrs: [
			{
				name: "per-line",
				range: [1, 6]
			},
			{
				name: "wide",
				flag: true,
				group: "width"
			},
			{
				name: "page",
				flag: true,
				group: "width"
			},
			{
				name: "screen",
				flag: true,
				group: "width"
			},
			{
				name: "scroll",
				flag: true
			},
			{
				name: "collage",
				flag: true
			},
			{
				name: "rows",
				values: ["equal"]
			},
			{ name: "label" }
		],
		canonicalTemplate: "grid ${1:2}\n${2:cell one}\n+++\n${3:cell two}\n:::",
		authorable: true,
		count: {
			ratio: true,
			layoutWords: []
		}
	},
	{
		name: "recent",
		attrs: [
			{ name: "count" },
			{ name: "since" },
			{ name: "last" }
		],
		canonicalTemplate: "recent {count=${1:5}}\n${2:No posts yet.}\n:::",
		authorable: true
	},
	{
		name: "form",
		attrs: [{ name: "next" }, { name: "button" }],
		canonicalTemplate: "form {#${1:request} next=${2:/thanks/}}\n- ${3:Your name} *\n- ${4:Email} * {type=email}\n:::",
		authorable: true
	}
];

//#endregion
//#region src/shortcode.ts
const SHORTCODE_OPEN_RE = /^(\s*)(:{3,})([\p{L}\p{N}_-]+)?(.*)$/u;
/** True when `m` (a `SHORTCODE_OPEN_RE` match) is a real opener: either it
*  has a name, or its remainder is an attrs block (starts with `{`). Shared
*  by `parse` and `endLeaf` so the two can't drift on what counts as open. */
function isOpenMatch(m) {
	if (!m) return false;
	if (m[3]) return true;
	return m[4].trim().startsWith("{");
}
/** A pure-colon line of arity >=3 is a close fence. */
function isCloseFence(lineText) {
	const t = lineText.trim();
	return t.length >= 3 && /^:+$/.test(t);
}
const shortcodeBlockConfig = {
	defineNodes: [
		"ShortcodeOpenLine",
		"ShortcodeName",
		"ShortcodeAttrs",
		"ShortcodeCloseLine"
	],
	parseBlock: [{
		name: "ShortcodeOpenLine",
		parse(cx, line) {
			const m = SHORTCODE_OPEN_RE.exec(line.text.slice(line.pos));
			if (!isOpenMatch(m)) return false;
			const arity = m[2].length;
			const wsLen = m[1].length;
			const from = cx.lineStart + line.pos + wsLen;
			const lineEnd = cx.lineStart + line.text.length;
			const nameFrom = from + arity;
			const nameTo = nameFrom + (m[3]?.length ?? 0);
			const children = m[3] ? [cx.elt("ShortcodeName", nameFrom, nameTo)] : [];
			if (m[4] && m[4].trim().length) children.push(cx.elt("ShortcodeAttrs", nameTo, lineEnd));
			cx.addElement(cx.elt("ShortcodeOpenLine", from, lineEnd, children));
			cx.nextLine();
			return true;
		},
		endLeaf(_cx, line) {
			return isOpenMatch(SHORTCODE_OPEN_RE.exec(line.text.slice(line.pos)));
		},
		before: "FencedCode"
	}, {
		name: "ShortcodeCloseLine",
		parse(cx, line) {
			if (!isCloseFence(line.text.slice(line.pos))) return false;
			cx.addElement(cx.elt("ShortcodeCloseLine", cx.lineStart + line.pos, cx.lineStart + line.text.length));
			cx.nextLine();
			return true;
		},
		endLeaf(_cx, line) {
			return isCloseFence(line.text.slice(line.pos));
		},
		before: "FencedCode"
	}]
};
/** MIRROR of `attrs::is_key_start`. */
const isKeyStart = (c) => /[A-Za-z]/.test(c);
/** MIRROR of `attrs::is_key_continue`. */
const isKeyContinue = (c) => /[A-Za-z0-9_-]/.test(c);
/**
* MIRROR of `attrs::is_bareword` — Unicode-alphanumeric, not ASCII, so a
* `頭像.png` / `café.jpg` written unquoted reads the same here as in the
* build. `\p{Alphabetic}` + `\p{N}` is Rust's `char::is_alphanumeric`.
*/
const isBareword = (c) => /[:/._-]/.test(c) || /[\p{Alphabetic}\p{N}]/u.test(c);
/**
* The bare keywords `attrs.rs` takes: the width words (generated from `attrs::WIDTH_TOKENS`) and,
* MIRRORED by hand, the flags `scroll`, `collage`, `accordion` and the old `summary`. Any other
* bare keyword is an error.
*/
const BARE_KEYWORDS = new Set([
	...WIDTH_TOKENS.map(([word]) => word),
	"scroll",
	"collage",
	"accordion",
	"summary"
]);
/**
* Read every item out of an attribute block.
*
* `input` must start (after whitespace) with `{`. Returns `null` for any
* structural error, which is the caller-visible spelling of Rust's
* `Err(AttrError)` + `.unwrap_or_default()`: no attributes, not partial ones.
*
* Classes (`.foo`) and the id (`#bar`) are consumed and skipped: neither can
* hold an asset path, and no editor rewrites them.
*/
function scanAttrBlock(input) {
	const n = input.length;
	let i = 0;
	const skipWs = () => {
		while (i < n && /\s/.test(input[i])) i++;
	};
	skipWs();
	if (input[i] !== "{") return null;
	i++;
	const out = [];
	const items = [];
	for (;;) {
		skipWs();
		if (i >= n) return null;
		const c = input[i];
		if (c === "}") return {
			kv: out,
			items,
			close: i
		};
		if (c === "." || c === "#") {
			i++;
			while (i < n && isBareword(input[i])) i++;
			continue;
		}
		if (!isKeyStart(c)) return null;
		const keyFrom = i;
		i++;
		while (i < n && isKeyContinue(input[i])) i++;
		const keyTo = i;
		const key = input.slice(keyFrom, keyTo);
		skipWs();
		if (input[i] !== "=") {
			if (!BARE_KEYWORDS.has(key)) return null;
			items.push({
				key,
				value: null,
				from: keyFrom,
				to: keyTo
			});
			continue;
		}
		i++;
		skipWs();
		if (input[i] === "\"") {
			i++;
			const from$1 = i;
			let value = "";
			for (;;) {
				if (i >= n) return null;
				const ch = input[i];
				if (ch === "\"") {
					out.push({
						key,
						value,
						from: from$1,
						to: i,
						keyFrom,
						keyTo
					});
					items.push({
						key,
						value,
						from: keyFrom,
						to: i + 1
					});
					i++;
					break;
				}
				if (ch === "\\") {
					i++;
					if (i >= n) return null;
					value += input[i];
					i++;
					continue;
				}
				value += ch;
				i++;
			}
			continue;
		}
		if (i >= n || !isBareword(input[i])) return null;
		const from = i;
		while (i < n && isBareword(input[i])) i++;
		out.push({
			key,
			value: input.slice(from, i),
			from,
			to: i,
			keyFrom,
			keyTo
		});
		items.push({
			key,
			value: input.slice(from, i),
			from: keyFrom,
			to: i
		});
	}
}
/** The `key=value` items of an attribute block; see [`scanAttrBlock`]. */
function parseAttrKvSpans(input) {
	return scanAttrBlock(input)?.kv ?? null;
}
/**
* `line`, a fence's opening line, with every item keyed in `remove` taken out
* of its `{…}` block and `add` written where the first of them stood, else
* last. Every other item, class and word stays as written; an emptied block
* goes. Unchanged when the block does not close and parse on this line.
*/
function fenceLineWith(line, edit) {
	const open = line.indexOf("{");
	const scan = open < 0 ? null : scanAttrBlock(line.slice(open));
	if (!scan) {
		if (open >= 0 || !edit.add) return line;
		return `${line.trimEnd()} {${edit.add}}`;
	}
	const gone = scan.items.filter((it) => edit.remove.includes(it.key));
	let block = line.slice(open, open + scan.close + 1);
	for (const it of [...gone].reverse()) block = block.slice(0, it.from) + block.slice(it.to).trimStart();
	if (edit.add) {
		const at = gone[0]?.from ?? block.length - 1;
		block = `${block.slice(0, at).trimEnd()} ${edit.add} ${block.slice(at).trimStart()}`;
	}
	const inner = block.slice(1, -1).trim();
	const head = line.slice(0, open);
	const tail = line.slice(open + scan.close + 1);
	return inner ? `${head}{${inner}}${tail}` : head.trimEnd() + tail;
}
const FENCE_NAME = /^\s*:{3,}\s*([A-Za-z][\w-]*)/;
/**
* The column count `line`, a fence's opening line, sets, read by the catalog's count spec as
* the parser reads it; `fixtures/fence-counts.vectors.json` is the table both sides run. Null
* when the block takes no count here: it has none, a layout word gives it its own layout
* (`:::gallery rows`), or its settings do not close on this line.
*/
function fenceCount(line) {
	const name = FENCE_NAME.exec(line);
	const spec = name ? SHORTCODES.find((s) => s.name === name[1])?.count : void 0;
	if (!name || !spec) return null;
	const open = line.indexOf("{");
	const scan = open < 0 ? { items: [] } : scanAttrBlock(line.slice(open));
	if (!scan) return null;
	const first = /\S+/.exec((open < 0 ? line : line.slice(0, open)).slice(name[0].length));
	if (first && spec.layoutWords.includes(first[0])) return null;
	const read = (word) => spec.ratio && word.includes(":") ? word.split(":").length : /^\d+$/.test(word) ? Number(word) : null;
	const positional = first && read(first[0]) !== null ? {
		word: first[0],
		from: name[0].length + first.index
	} : null;
	const keyed = scan.items.filter((it) => it.key === "per-line").pop()?.value;
	if (keyed != null) return {
		count: read(keyed),
		positional,
		keyed: true
	};
	return {
		count: positional && read(positional.word),
		positional,
		keyed: false
	};
}
/** `line` with a column count of `n`, written where the count is read from; else in its settings. */
function fenceLineWithCount(line, n) {
	const at = fenceCount(line);
	const word = at && !at.keyed ? at.positional : null;
	if (word) return line.slice(0, word.from) + n + line.slice(word.from + word.word.length);
	return fenceLineWith(line, {
		remove: ["per-line"],
		add: `per-line=${n}`
	});
}
/**
* The attribute each shortcode names an asset in, read off the generated
* catalog (Rust SSOT: crates/moss-core/src/contract/shortcodes.rs). This used
* to be a hand copy of a fact `SHORTCODE_CATALOG` also carried by hand;
* both now derive from the same artifact, so there is nothing left to drift
* (`cm-shortcode-lezer.test.ts` still asserts the derivation reads what the
* artifact says).
*
* `gallery` has no `assetAttr` on purpose: its assets are markdown images in
* the BODY, which the Lezer walk already sees.
*/
const ASSET_ATTR_BY_SHORTCODE = new Map(SHORTCODES.flatMap((s) => s.assetAttr ? [[s.name, s.assetAttr]] : []));
/**
* MIRROR of moss-core `media::split_pipe`: everything before the first `|` is
* the path, the rest is display attributes (`cover top`, `color=…`).
*/
function splitPipe(raw) {
	const bar = raw.indexOf("|");
	return bar === -1 ? raw : raw.slice(0, bar);
}
/**
* The asset a shortcode's opening line names, or null.
*
* `args` is everything after `:::name` on that line — exactly the
* `ShortcodeAttrs` node's text. A MIRROR of moss-core `extract_hero::parse_hero`'s
* image-source priority order:
*
*   1. the `image=` attribute inside `{…}` (canonical grammar);
*   2. a bare path written before the `{…}` (`:::hero ./cover.jpg`) — the
*      legacy directive-line form still parsed by the build.
*
* Its priority 3 — a media reference on the first body line — is deliberately
* not read here: that one IS a markdown embed, so live preview already paints
* it and the Lezer walk already resolves it. Reading it again would double
* every hero's hover and lint.
*/
function shortcodeAssetRef(name, args) {
	const attr = ASSET_ATTR_BY_SHORTCODE.get(name);
	if (!attr) return null;
	const brace = args.indexOf("{");
	if (brace !== -1) {
		const hit = parseAttrKvSpans(args.slice(brace))?.find((kv) => kv.key === attr);
		if (hit) {
			const path$1 = splitPipe(hit.value);
			const trimmed$1 = path$1.trimStart();
			const lead = path$1.length - trimmed$1.length;
			const target$1 = trimmed$1.trimEnd();
			if (!target$1) return null;
			const from$1 = brace + hit.from + lead;
			return {
				target: target$1,
				from: from$1,
				to: from$1 + target$1.length
			};
		}
	}
	const path = splitPipe(brace === -1 ? args : args.slice(0, brace));
	const trimmed = path.trimStart();
	const target = trimmed.trimEnd();
	if (!target) return null;
	const from = path.length - trimmed.length;
	return {
		target,
		from,
		to: from + target.length
	};
}

//#endregion
//#region src/colour.ts
const NAMED = new Map("aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 azure:f0ffff beige:f5f5dc bisque:ffe4c4 black:000000 blanchedalmond:ffebcd blue:0000ff blueviolet:8a2be2 brown:a52a2a burlywood:deb887 cadetblue:5f9ea0 chartreuse:7fff00 chocolate:d2691e coral:ff7f50 cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff darkblue:00008b darkcyan:008b8b darkgoldenrod:b8860b darkgray:a9a9a9 darkgreen:006400 darkgrey:a9a9a9 darkkhaki:bdb76b darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b darkslategray:2f4f4f darkslategrey:2f4f4f darkturquoise:00ced1 darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff dimgray:696969 dimgrey:696969 dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc ghostwhite:f8f8ff gold:ffd700 goldenrod:daa520 gray:808080 green:008000 greenyellow:adff2f grey:808080 honeydew:f0fff0 hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 khaki:f0e68c lavender:e6e6fa lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 lightcyan:e0ffff lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 lightpink:ffb6c1 lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa lightslategray:778899 lightslategrey:778899 lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 mediumaquamarine:66cdaa mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db mediumseagreen:3cb371 mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc mediumvioletred:c71585 midnightblue:191970 mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead navy:000080 oldlace:fdf5e6 olive:808000 olivedrab:6b8e23 orange:ffa500 orangered:ff4500 orchid:da70d6 palegoldenrod:eee8aa palegreen:98fb98 paleturquoise:afeeee palevioletred:db7093 papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f pink:ffc0cb plum:dda0dd powderblue:b0e0e6 purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f royalblue:4169e1 saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee sienna:a0522d silver:c0c0c0 skyblue:87ceeb slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa springgreen:00ff7f steelblue:4682b4 tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 turquoise:40e0d0 violet:ee82ee wheat:f5deb3 white:ffffff whitesmoke:f5f5f5 yellow:ffff00 yellowgreen:9acd32".trim().split(/\s+/).map((pair) => pair.split(":")));
const FUNCTIONS = /^(rgba?|hsla?|oklch)\(([^()]*)\)$/i;
/** Every function name `parseColour` reads, lower-case. */
const COLOUR_FUNCTIONS = new Set([
	"rgb",
	"rgba",
	"hsl",
	"hsla",
	"oklch"
]);
function isNamedColour(word) {
	return NAMED.has(word.toLowerCase());
}
/** A colour literal (`#abc`, `rgb(…)`, `hsl(…)`, `oklch(…)`, a colour name), or null for anything else. */
function parseColour(text) {
	const src = text.trim();
	if (src.startsWith("#")) return parseHex(src);
	const named = NAMED.get(src.toLowerCase());
	if (named) return {
		...parseHex(`#${named}`),
		format: {
			kind: "named",
			name: src
		}
	};
	const m = FUNCTIONS.exec(src);
	if (!m) return null;
	const fn$1 = m[1];
	const args = splitArgs(m[2]);
	if (!args) return null;
	const { channels, alphaText, comma } = args;
	if (channels.length !== 3) return null;
	const alpha = alphaText === null ? 1 : alphaOf(alphaText);
	if (alpha === null) return null;
	const lower = fn$1.toLowerCase();
	let rgb = null;
	let format;
	if (lower.startsWith("rgb")) {
		const percent = channels[0].endsWith("%");
		const [r, g, b] = channels.map((c) => fraction(c, 255));
		rgb = r === null || g === null || b === null ? null : {
			r,
			g,
			b
		};
		format = {
			kind: "rgb",
			fn: fn$1,
			comma,
			percent
		};
	} else if (lower.startsWith("hsl")) {
		const h = hueOf(channels[0]);
		const s = fraction(channels[1], 100);
		const l = fraction(channels[2], 100);
		rgb = h === null || s === null || l === null ? null : hslToRgb(h.degrees, s, l);
		format = {
			kind: "hsl",
			fn: fn$1,
			comma,
			hueUnit: h?.unit ?? "",
			percent: channels[1].endsWith("%")
		};
	} else {
		const percentL = channels[0].endsWith("%");
		const l = percentL ? fraction(channels[0], 100) : numberOf(channels[0]);
		const c = channels[1].endsWith("%") ? scaled(channels[1], .4 / 100) : numberOf(channels[1]);
		const h = hueOf(channels[2]);
		rgb = l === null || c === null || h === null ? null : oklchToRgb(l, c, h.degrees);
		format = {
			kind: "oklch",
			fn: fn$1,
			percentL,
			hueUnit: h?.unit ?? ""
		};
	}
	return rgb ? {
		rgb,
		alpha,
		alphaText,
		format
	} : null;
}
function parseHex(src) {
	const hex = src.slice(1);
	if (!/^[0-9a-f]+$/i.test(hex) || ![
		3,
		4,
		6,
		8
	].includes(hex.length)) return null;
	const digits = hex.length;
	const full = digits <= 4 ? hex.replace(/./g, (d) => d + d) : hex;
	const byte = (i) => parseInt(full.slice(i * 2, i * 2 + 2), 16) / 255;
	const hasAlpha = digits === 4 || digits === 8;
	return {
		rgb: {
			r: byte(0),
			g: byte(1),
			b: byte(2)
		},
		alpha: hasAlpha ? byte(3) : 1,
		alphaText: hasAlpha ? hex.slice(digits === 4 ? 3 : 6) : null,
		format: {
			kind: "hex",
			digits,
			upper: hex !== hex.toLowerCase()
		}
	};
}
function splitArgs(body) {
	if (body.includes(",")) {
		const parts = body.split(",").map((p) => p.trim());
		if (parts.length < 3 || parts.length > 4 || parts.some((p) => p === "")) return null;
		return {
			channels: parts.slice(0, 3),
			alphaText: parts[3] ?? null,
			comma: true
		};
	}
	const [main, alpha, extra] = body.split("/");
	if (extra !== void 0) return null;
	const alphaText = alpha === void 0 ? null : alpha.trim();
	if (alphaText === "") return null;
	return {
		channels: main.trim().split(/\s+/),
		alphaText,
		comma: false
	};
}
function numberOf(text) {
	if (text.toLowerCase() === "none") return 0;
	const n = Number(text);
	return Number.isFinite(n) ? n : null;
}
/** `50%` as 0.5, or a bare number divided by `max` (`128` of 255). */
function fraction(text, max) {
	return text.endsWith("%") ? scaled(text, 1 / 100) : scaled(text, 1 / max);
}
function scaled(text, by) {
	const n = numberOf(text.endsWith("%") ? text.slice(0, -1) : text);
	return n === null ? null : n * by;
}
function alphaOf(text) {
	const a = text.endsWith("%") ? scaled(text, 1 / 100) : numberOf(text);
	return a === null ? null : Math.min(1, Math.max(0, a));
}
const HUE_UNITS = {
	"": 1,
	deg: 1,
	grad: .9,
	rad: 180 / Math.PI,
	turn: 360
};
function hueOf(text) {
	const m = /^(-?[\d.]+(?:e-?\d+)?|none)(deg|grad|rad|turn)?$/i.exec(text);
	if (!m) return null;
	const n = numberOf(m[1]);
	const unit = (m[2] ?? "").toLowerCase();
	return n === null ? null : {
		degrees: n * HUE_UNITS[unit],
		unit
	};
}
/** The picked colour written in `like`'s own syntax, with `like`'s alpha text. */
function formatColour(like, rgb) {
	const f = like.format;
	switch (f.kind) {
		case "named": {
			const hex = toHex(rgb).slice(1);
			if (NAMED.get(f.name.toLowerCase()) === hex) return f.name;
			for (const [name, value] of NAMED) if (value === hex) return name;
			return `#${hex}`;
		}
		case "hex": return formatHex(f, like.alphaText, rgb);
		case "rgb": {
			const parts = [
				rgb.r,
				rgb.g,
				rgb.b
			].map((v) => clamp01(v)).map((v) => f.percent ? `${round(v * 100, 1)}%` : `${Math.round(v * 255)}`);
			return fn(f.fn, parts, like.alphaText, f.comma);
		}
		case "hsl": {
			const { h, s, l } = rgbToHsl(rgb);
			const hue = `${round(h / HUE_UNITS[f.hueUnit], f.hueUnit === "rad" || f.hueUnit === "turn" ? 3 : 0)}${f.hueUnit}`;
			const pct = (v) => `${round(v * 100, 1)}${f.percent ? "%" : ""}`;
			return fn(f.fn, [
				hue,
				pct(s),
				pct(l)
			], like.alphaText, f.comma);
		}
		case "oklch": {
			const { l, c, h } = rgbToOklch(rgb);
			const lightness = f.percentL ? `${round(l * 100, 2)}%` : `${round(l, 4)}`;
			const hue = `${round(h / HUE_UNITS[f.hueUnit], f.hueUnit === "rad" || f.hueUnit === "turn" ? 4 : 2)}${f.hueUnit}`;
			return fn(f.fn, [
				lightness,
				`${round(c, 4)}`,
				hue
			], like.alphaText, false);
		}
	}
}
function formatHex(f, alphaText, rgb) {
	const full = toHex(rgb).slice(1) + (alphaText === null ? "" : alphaText.length === 1 ? alphaText + alphaText : alphaText);
	const short = f.digits <= 4 && /^(?:(.)\1)+$/.test(full) ? full.replace(/(.)\1/g, "$1") : full;
	return `#${f.upper ? short.toUpperCase() : short}`;
}
function fn(name, parts, alphaText, comma) {
	if (comma) return `${name}(${[...parts, ...alphaText === null ? [] : [alphaText]].join(", ")})`;
	return `${name}(${parts.join(" ")}${alphaText === null ? "" : ` / ${alphaText}`})`;
}
const clamp01 = (v) => Math.min(1, Math.max(0, v));
const round = (v, places) => Number(v.toFixed(places)) + 0;
/** `#rrggbb`, lower-case, clipped to the sRGB gamut: what `<input type="color">` takes and gives. */
function toHex(rgb) {
	return `#${[
		rgb.r,
		rgb.g,
		rgb.b
	].map((v) => Math.round(clamp01(v) * 255).toString(16).padStart(2, "0")).join("")}`;
}
function inSrgbGamut(rgb) {
	const e = 1e-4;
	return [
		rgb.r,
		rgb.g,
		rgb.b
	].every((v) => v >= -e && v <= 1 + e);
}
function hslToRgb(hue, s, l) {
	const h = (hue % 360 + 360) % 360;
	const k = (n) => (n + h / 30) % 12;
	const a = clamp01(s) * Math.min(l, 1 - l);
	const f = (n) => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
	return {
		r: f(0),
		g: f(8),
		b: f(4)
	};
}
function rgbToHsl(rgb) {
	const [r, g, b] = [
		rgb.r,
		rgb.g,
		rgb.b
	].map(clamp01);
	const max = Math.max(r, g, b);
	const min = Math.min(r, g, b);
	const l = (max + min) / 2;
	const d = max - min;
	if (d === 0) return {
		h: 0,
		s: 0,
		l
	};
	const s = d / (1 - Math.abs(2 * l - 1));
	return {
		h: ((max === r ? (g - b) / d % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4) * 60 + 360) % 360,
		s,
		l
	};
}
const toLinear = (v) => Math.abs(v) <= .04045 ? v / 12.92 : Math.sign(v) * ((Math.abs(v) + .055) / 1.055) ** 2.4;
const toGamma = (v) => Math.abs(v) <= .0031308 ? v * 12.92 : Math.sign(v) * (1.055 * Math.abs(v) ** (1 / 2.4) - .055);
/** OKLCH (lightness 0..1, chroma, hue in degrees) as sRGB; out-of-gamut values pass either end. */
function oklchToRgb(l, c, hDeg) {
	const h = hDeg * Math.PI / 180;
	const a = c * Math.cos(h);
	const b = c * Math.sin(h);
	const l_ = (l + .3963377774 * a + .2158037573 * b) ** 3;
	const m_ = (l - .1055613458 * a - .0638541728 * b) ** 3;
	const s_ = (l - .0894841775 * a - 1.291485548 * b) ** 3;
	return {
		r: toGamma(4.0767416621 * l_ - 3.3077115913 * m_ + .2309699292 * s_),
		g: toGamma(-1.2684380046 * l_ + 2.6097574011 * m_ - .3413193965 * s_),
		b: toGamma(-.0041960863 * l_ - .7034186147 * m_ + 1.707614701 * s_)
	};
}
/** sRGB as OKLCH; an achromatic colour gets chroma and hue 0. */
function rgbToOklch(rgb) {
	const [r, g, b] = [
		rgb.r,
		rgb.g,
		rgb.b
	].map(toLinear);
	const l_ = Math.cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b);
	const m_ = Math.cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b);
	const s_ = Math.cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
	const L = .2104542553 * l_ + .793617785 * m_ - .0040720468 * s_;
	const A = 1.9779984951 * l_ - 2.428592205 * m_ + .4505937099 * s_;
	const B = .0259040371 * l_ + .7827717662 * m_ - .808675766 * s_;
	const c = Math.hypot(A, B);
	const h = c < 1e-4 ? 0 : (Math.atan2(B, A) * 180 / Math.PI + 360) % 360;
	return {
		l: L,
		c: c < 1e-4 ? 0 : c,
		h
	};
}
/** WCAG 2 relative luminance of a colour clipped to sRGB. */
function relativeLuminance(rgb) {
	const [r, g, b] = [
		rgb.r,
		rgb.g,
		rgb.b
	].map((v) => toLinear(clamp01(v)));
	return .2126 * r + .7152 * g + .0722 * b;
}
/** WCAG 2 contrast of text over an opaque background; translucent text is composited over it first. */
function contrastRatio(text, background) {
	const a = text.alpha;
	const over = (t, b) => clamp01(t) * a + clamp01(b) * (1 - a);
	const [hi, lo] = [relativeLuminance({
		r: over(text.rgb.r, background.r),
		g: over(text.rgb.g, background.g),
		b: over(text.rgb.b, background.b)
	}), relativeLuminance(background)].sort((x, y) => y - x);
	return (hi + .05) / (lo + .05);
}

//#endregion
export { WIDTH_TOKENS as S, parseAttrKvSpans as _, isNamedColour as a, shortcodeBlockConfig as b, relativeLuminance as c, SHORTCODE_OPEN_RE as d, fenceCount as f, isOpenMatch as g, isCloseFence as h, inSrgbGamut as i, rgbToOklch as l, fenceLineWithCount as m, contrastRatio as n, oklchToRgb as o, fenceLineWith as p, formatColour as r, parseColour as s, COLOUR_FUNCTIONS as t, toHex as u, scanAttrBlock as v, SHORTCODES as x, shortcodeAssetRef as y };