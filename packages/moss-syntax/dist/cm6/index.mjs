import { _ as shortcodeAssetRef, a as isNamedColour, b as WIDTH_TOKENS, d as SHORTCODE_OPEN_RE, h as parseAttrKvSpans, m as isOpenMatch, n as contrastRatio, r as formatColour, s as parseColour, t as COLOUR_FUNCTIONS, u as toHex } from "../colour-D90ScxDj.mjs";
import { HighlightStyle, syntaxHighlighting, syntaxTree } from "@codemirror/language";
import { Decoration, EditorView, ViewPlugin, WidgetType, runScopeHandlers } from "@codemirror/view";
import { EditorSelection, EditorState, Facet, RangeSetBuilder, StateField } from "@codemirror/state";
import { tags } from "@lezer/highlight";

//#region src/cm6/cm-active-lines.ts
/**
* True if any selection range overlaps the closed interval [from, to].
*
* Boundary-inclusive (non-strict `<=`): a collapsed caret parked exactly at
* `from` or `to` counts as touching, so a node revealed on edge contact is
* editable. Strict operators are deliberately avoided — they cause the
* "markers re-hide and trap the cursor outside the run" class of bugs.
*/
function nodeTouchesSelection(state, from, to) {
	return state.selection.ranges.some((r) => from <= r.to && r.from <= to);
}

//#endregion
//#region src/cm6/cm-link-extract.ts
/**
* Walk the full syntax tree of `state` and return one `ExtractedTarget` for
* every navigable link: standard markdown links and wikilinks.
*
* Results are in document order (tree iteration is depth-first, left-to-right).
*/
function extractLinkTargets(state) {
	const results = [];
	syntaxTree(state).iterate({ enter(node) {
		if (node.name === "Link") {
			let child = node.node.firstChild;
			while (child) {
				if (child.name === "URL") {
					const from = child.from;
					const to = child.to;
					results.push({
						target: state.doc.sliceString(from, to),
						from,
						to,
						nodeFrom: node.from,
						nodeTo: node.to
					});
					break;
				}
				child = child.nextSibling;
			}
			return false;
		}
		if (node.name === "Wikilink") {
			const inner = node.node;
			let targetNode = null;
			let closeMark = null;
			let sawOpenMark = false;
			let child = inner.firstChild;
			while (child) {
				if (child.name === "WikilinkTarget") targetNode = {
					from: child.from,
					to: child.to
				};
				else if (child.name === "WikilinkMark") if (sawOpenMark) closeMark = {
					from: child.from,
					to: child.to
				};
				else sawOpenMark = true;
				child = child.nextSibling;
			}
			if (targetNode) {
				const target = state.doc.sliceString(targetNode.from, targetNode.to).trim();
				const labelFrom = targetNode.to + 1;
				if (closeMark != null && state.doc.sliceString(targetNode.to, labelFrom) === "|" && labelFrom < closeMark.from && closeMark) results.push({
					target,
					from: labelFrom,
					to: closeMark.from,
					nodeFrom: node.from,
					nodeTo: node.to
				});
				else results.push({
					target,
					from: targetNode.from,
					to: targetNode.to,
					nodeFrom: node.from,
					nodeTo: node.to
				});
			}
			return false;
		}
	} });
	return results;
}

//#endregion
//#region src/cm6/cm-image-extract.ts
/**
* True for the Lezer node names that mean "an asset embed": a standard
* markdown image `![alt](url)` (`Image`) and a wikilink embed `![[file]]`
* (`WikilinkEmbed`).
*
* Invariant: an embed is identified by node NAME. The old
* `node.name === 'Image' && !getChild('URL')` discriminator was a negative
* test four modules re-derived independently; this is the one predicate.
*/
function isEmbedNode(name) {
	return name === "Image" || name === "WikilinkEmbed";
}
/** Each word the build reads as a width, and the width it sets (`full` is `screen`). */
const NAMED_WIDTH = new Map(WIDTH_TOKENS);
/**
* Recognize one width segment (named or percent) → canonical string.
* MIRROR of moss-core `media::parse_image_width` — agrees for every
* canonical/moss-emitted width (named tokens, `NN%`, `NN.N%`; the write path
* only ever produces these). They may diverge on malformed hand-typed input
* (e.g. `"55 %"`, `".5%"`) which this read-side regex rejects but Rust's
* `f64::parse` accepts; harmless since the editor never authors such strings.
* Keep the canonical/clamp/format behavior in sync.
*/
function parseImageWidth(seg) {
	const s = seg.trim();
	const named = NAMED_WIDTH.get(s);
	if (named) return named;
	const m = /^(\d+(?:\.\d+)?)%$/.exec(s);
	if (m) {
		const v = Math.min(parseFloat(m[1]), 100);
		if (v <= 0) return void 0;
		return `${v}%`;
	}
}
/**
* Pull a width segment out of pipe-delimited text; returns the first match.
* Exported so the live-preview layer (cm-live-preview.ts) reuses this single
* read-side width parser instead of writing a third copy — keeping editor↔build
* parity (this module MIRRORS moss-core `parse_image_width`).
*/
function widthFromPipe(text) {
	for (const seg of text.split("|")) {
		const w = parseImageWidth(seg);
		if (w) return w;
	}
}
/**
* Recognize a pipe segment that is wholly a pixel size, Obsidian's `N` or
* `NxM` (ASCII digits, each at least 1). MIRROR of moss-core
* `media::parse_pixel_size`.
*/
function parsePixelSize(seg) {
	const m = /^(\d+)(?:x(\d+))?$/.exec(seg.trim());
	if (!m) return void 0;
	const fits = (n) => n >= 1 && n <= 4294967295;
	const width = Number(m[1]);
	const height = m[2] === void 0 ? void 0 : Number(m[2]);
	if (!fits(width) || height !== void 0 && !fits(height)) return void 0;
	return height === void 0 ? { width } : {
		width,
		height
	};
}
/**
* Pipe text without its pixel size, read off the last segment as Obsidian
* reads it. MIRROR of moss-core `media::split_pixel_size`.
*/
function withoutPixelSize(text) {
	const segs = text.split("|");
	if (parsePixelSize(segs[segs.length - 1])) segs.pop();
	return segs.join("|");
}
/**
* Read an embed node's target, display text and width FROM THE TREE.
*
* This is the single accessor that replaced four independent hand-rolled
* re-scans of the raw source (in this module, cm-live-preview and
* cm-email-guard) — the "parse once, lower to many" rule: never a
* second hand-rolled scan of source the Lezer tree already models.
*
* Discriminates on `node.name`, never on the presence of a `URL`
* child. Returns null when the node is not an embed, is structurally
* incomplete, or has an empty target — `![[]]` (which the slash menu inserts
* on every image verb) and `![]()` must NOT enter the resolve batch.
*/
function embedParts(node, doc) {
	if (node.name === "Image") {
		const url = node.node.getChild("URL");
		if (!url) return null;
		const target$1 = doc.sliceString(url.from, url.to);
		if (!target$1.trim()) return null;
		const closeBracket = node.node.getChild("ImageClosingMark");
		const alt = closeBracket ? doc.sliceString(node.from + 2, closeBracket.from) : "";
		const altMatch = /^!\[([^\]]*)\]/.exec(doc.sliceString(node.from, node.to));
		return {
			syntax: "markdown-image",
			target: target$1,
			targetFrom: url.from,
			targetTo: url.to,
			alt,
			pothole: null,
			width: altMatch ? widthFromPipe(altMatch[1]) : void 0
		};
	}
	if (node.name !== "WikilinkEmbed") return null;
	const t = node.node.getChild("WikilinkTarget");
	if (!t) return null;
	const raw = doc.sliceString(t.from, t.to);
	const target = raw.trim();
	if (!target) return null;
	const targetFrom = t.from + raw.length - raw.trimStart().length;
	const hasPothole = doc.sliceString(t.to, t.to + 1) === "|";
	const pothole = hasPothole ? doc.sliceString(t.to + 1, node.to - 2) : "";
	return {
		syntax: "wikilink-embed",
		target,
		targetFrom,
		targetTo: targetFrom + target.length,
		alt: hasPothole ? withoutPixelSize(pothole).trim() : target,
		pothole: hasPothole ? pothole : null,
		width: hasPothole ? widthFromPipe(pothole) : void 0
	};
}
/** `sort:` values the build recognises; anything else clears the axis. */
const SORT_AXES = new Map([
	["date", "date"],
	["date-asc", "date-asc"],
	["order", "order"],
	["weight", "order"],
	["title", "title"]
]);
/**
* Parse the `key:value,key:value` pothole of a folder embed.
*
* Parity with the build's `parse_params` is GATED, not asserted in prose:
* `crates/moss-core/tests/fixtures/folder-embed-params.vectors.json` is run by
* this module's test AND by `crates/moss-core/tests/it/folder_embed_params.rs`.
* **Add a vector before you add a key** — a param added on the Rust side alone
* produces a silently missing chip rather than a red test.
*
* The rule most easily got wrong, and the reason the vectors exist: each keyed
* token ASSIGNS, so a later unparseable value CLEARS an earlier good one
* (`sort:weight,sort:weght` → no sort). Bare tokens produce none of the five.
*/
function parseFolderParams(raw) {
	const out = {};
	for (const rawTok of raw.split(",")) {
		const tok = rustTrim(rawTok);
		if (!tok) continue;
		const colon = tok.indexOf(":");
		if (colon === -1) continue;
		const k = rustTrim(tok.slice(0, colon));
		const v = rustTrim(tok.slice(colon + 1));
		switch (k) {
			case "limit":
				out.limit = parseUsize(v);
				break;
			case "sort":
				out.sort = SORT_AXES.get(v);
				break;
			case "style":
				out.style = v;
				break;
			case "depth":
				out.depth = v;
				break;
			case "group":
				out.group = v;
				break;
			default: break;
		}
	}
	return out;
}
/**
* Rust `str::trim`, not JS `String.prototype.trim`.
*
* The two disagree on exactly two code points, and a fuzz differential over
* the real parsers found both: `U+0085` NEL is Unicode `White_Space` (Rust
* trims it, JS does not) and `U+FEFF` ZWNBSP is in the JS `WhiteSpace`
* production but has no `White_Space` property (JS trims it, Rust does not).
* The BUILD is the authority for what a param means, so the card mirrors
* Rust — `sort:<NEL>date` sorts by date, `limit:<BOM>3` sets no limit.
*
* The class below is the complete Unicode `White_Space` set, which is fixed
* (no new members since Unicode 4.1), so this cannot drift with a Node
* upgrade. Pinned by the `nel-*` / `bom-*` shared vectors.
*/
const RUST_WS = "\\t\\n\\v\\f\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000";
const RUST_TRIM_RE = new RegExp(`^[${RUST_WS}]+|[${RUST_WS}]+$`, "g");
function rustTrim(s) {
	return s.replace(RUST_TRIM_RE, "");
}
/** Rust `usize::from_str`: an optional leading `+`, digits only, in range. */
function parseUsize(v) {
	if (!/^\+?\d+$/.test(v)) return void 0;
	const n = BigInt(v);
	if (n > 18446744073709551615n) return void 0;
	return Number(n);
}
/**
* The parsed folder pothole of an embed, or **null** when this is not a
* wikilink embed.
*
* Null for a markdown image `![](/annals/)` on purpose: the build dispatches a
* folder-listing marker only from the `![[…]]` form, so that form lists
* nothing and a card must not claim otherwise.
*/
function folderParamsFromEmbed(parts) {
	if (parts.syntax !== "wikilink-embed") return null;
	return parseFolderParams(parts.pothole ?? "");
}
/**
* Recognise `[![[x.png]]](/url)` / `[![alt](x.png)](/url)` — a link whose text
* is exactly one embed, which live preview renders as one clickable image.
*
* SHAPE ONLY. Non-null iff all of:
*   1. the node is a `Link`;
*   2. it has a `URL` child spanning a non-empty string (so `[…][ref]` and
*      `[…]()` are rejected — they have no destination to click through to);
*   3. it has exactly one embed child;
*   4. the link's text is ONLY that embed (rejects `[see ![[x]] here](/u)` and
*      `[![[a]] ![[b]]](/u)`);
*   5. the whole thing is on ONE line — the multi-line card form
*      (`[` \n … \n `](url)`) is `findBlockLinks`' domain, and keeping this
*      single-line means this introduces no new overlap with it.
*/
function linkedEmbedOf(link, doc) {
	if (link.name !== "Link") return null;
	const url = link.getChild("URL");
	if (!url) return null;
	const href = doc.sliceString(url.from, url.to).trim();
	if (!href) return null;
	const embed = link.getChild("WikilinkEmbed") ?? link.getChild("Image");
	if (!embed) return null;
	if (doc.sliceString(link.from + 1, embed.from).trim() !== "") return null;
	let k = embed.to;
	while (doc.sliceString(k, k + 1) === " ") k++;
	if (doc.sliceString(k, k + 1) !== "]") return null;
	if (doc.sliceString(link.from, link.to).indexOf("\n") !== -1) return null;
	return {
		embed,
		link: {
			from: link.from,
			to: link.to
		},
		href,
		urlFrom: url.from,
		urlTo: url.to
	};
}
/** The linked-embed unit an embed node belongs to, or null if it is bare. */
function linkUnitOfEmbed(embed, doc) {
	const parent = embed.parent;
	return parent && parent.name === "Link" ? linkedEmbedOf(parent, doc) : null;
}
/**
* The asset a `ShortcodeOpenLine` names in its attributes, as a document-span
* `ImageTarget` — or null when the fence has no name, no attrs, or names no
* asset (every shortcode but `hero` today).
*
* Covered through `extractImageTargets`, which is its only caller — testing it
* directly would need a hand-built cursor and would assert the same thing.
*/
function shortcodeOpenLineAsset(openLine, doc) {
	let name = "";
	let attrsFrom = -1;
	let attrsTo = -1;
	const c = openLine.node.cursor();
	if (c.firstChild()) do
		if (c.name === "ShortcodeName") name = doc.sliceString(c.from, c.to);
		else if (c.name === "ShortcodeAttrs") {
			attrsFrom = c.from;
			attrsTo = c.to;
		}
	while (c.nextSibling());
	if (!name || attrsFrom < 0) return null;
	const ref = shortcodeAssetRef(name, doc.sliceString(attrsFrom, attrsTo));
	if (!ref) return null;
	const from = attrsFrom + ref.from, to = attrsFrom + ref.to;
	return {
		target: ref.target,
		from,
		to,
		nodeFrom: from,
		nodeTo: to,
		attr: true
	};
}
/**
* Walk the syntax tree of `state` and return one `ImageTarget` for every
* image or asset embed:
*
*   - `![alt](url)`     → `{ target: url, from: urlFrom, to: urlTo }`
*   - `![[file.png]]`   → `{ target: 'file.png', from: pathFrom, to: pathTo }`
*   - `![[f.png|alt]]`  → `{ target: 'f.png', from: pathFrom, to: pathTo }`
*
* …plus the one place an asset is named OUTSIDE an embed — a shortcode
* attribute on an opening fence:
*
*   - `:::hero {image=p.jpg}` → `{ target: 'p.jpg', …, attr: true }`
*
* That last case is why this function is the right seam for it rather than a
* fourth scanner: resolution, the broken-asset underline and the hover
* popover all read this one list, so a hero's image joins all three at once.
*
* Results are in document order (depth-first, left-to-right tree iteration) —
* `cm-reference-resolver` feeds them straight to a `RangeSetBuilder`, which
* requires it. A shortcode's target is pushed when its OPEN LINE is entered,
* and everything already pushed lies before that line, so order holds.
*/
function extractImageTargets(state) {
	const out = [];
	syntaxTree(state).iterate({ enter(node) {
		if (node.name === "ShortcodeOpenLine") {
			const ref = shortcodeOpenLineAsset(node, state.doc);
			if (ref) out.push(ref);
			return;
		}
		if (!isEmbedNode(node.name)) return;
		const parts = embedParts(node, state.doc);
		if (parts) out.push({
			target: parts.target,
			from: parts.targetFrom,
			to: parts.targetTo,
			nodeFrom: node.from,
			nodeTo: node.to,
			width: parts.width
		});
		return false;
	} });
	return out;
}
/**
* Locate the Image node a block widget belongs to, AT GESTURE TIME.
*
* Block image/embed widgets must not bake absolute document positions into
* their DOM: `eq()` deliberately excludes positions (so edits above the image
* reuse the DOM without an <img> flash), which means a captured `nodeFrom`
* goes stale after any edit above. Instead, the widget asks the view where its
* DOM currently sits (`view.posAtDOM`) and resolves the Image node on that
* line fresh from the syntax tree.
*
* `intraLineOffset` is the Image node's offset WITHIN its source line,
* captured at build time. It is stable under edits above the line and
* disambiguates multiple images anchored to the same line end: the candidate
* whose intra-line offset is closest wins.
*
* Returns null when the widget's position cannot be mapped or no Image node
* exists on the line (e.g. the source was deleted mid-gesture) — callers
* must treat that as "do not commit".
*/
function imageNodeAtWidget(view, dom, intraLineOffset) {
	let pos;
	try {
		pos = view.posAtDOM(dom);
	} catch (_) {
		return null;
	}
	if (pos < 0 || pos > view.state.doc.length) return null;
	const line = view.state.doc.lineAt(pos);
	const candidates = [];
	syntaxTree(view.state).iterate({
		from: line.from,
		to: line.to,
		enter(node) {
			if (!isEmbedNode(node.name)) return;
			candidates.push({
				from: node.from,
				to: node.to
			});
			return false;
		}
	});
	if (candidates.length === 0) return null;
	let best = candidates[0];
	let bestDist = Math.abs(best.from - line.from - intraLineOffset);
	for (const c of candidates) {
		const d = Math.abs(c.from - line.from - intraLineOffset);
		if (d < bestDist) {
			best = c;
			bestDist = d;
		}
	}
	return best;
}
/**
* Resolve the embed node enclosing `pos` — the source span a width rewrite
* replaces. Handles BOTH `![alt](url)` and every `![[…]]` form (folder, PDF,
* video, iframe), because both are embeds by name.
*
* The one owner of the resolveInner-and-climb, so a caller cannot climb for
* `'Image'` only and silently no-op on every wikilink embed.
*
* Returns null when `pos` is not inside an embed.
*/
function embedNodeAt(state, pos) {
	let node = syntaxTree(state).resolveInner(pos, 1);
	while (node && !isEmbedNode(node.name)) node = node.parent;
	return node ? {
		from: node.from,
		to: node.to
	} : null;
}

//#endregion
//#region src/cm6/cm-criticmarkup.ts
const PATTERNS = [
	{
		re: /\{~~([\s\S]*?)~>([\s\S]*?)~~\}/g,
		type: "substitution"
	},
	{
		re: /\{\+\+([\s\S]*?)\+\+\}/g,
		type: "addition"
	},
	{
		re: /\{--([\s\S]*?)--\}/g,
		type: "deletion"
	},
	{
		re: /\{==([\s\S]*?)==\}/g,
		type: "highlight"
	},
	{
		re: /\{>>([\s\S]*?)<<\}/g,
		type: "comment"
	}
];
/**
* Parse CriticMarkup tokens from the document, skipping tokens inside code
* regions (fenced blocks, indented blocks, inline spans) as reported by the
* SYNTAX TREE — the same code regions the editor highlights as code.
*
* @returns Array of parsed marks in document order.
*/
function parseMarks(state) {
	const masked = maskCodeFromTree(state);
	const marks = [];
	for (const { re, type } of PATTERNS) {
		re.lastIndex = 0;
		let m;
		while ((m = re.exec(masked)) !== null) {
			const mark = {
				from: m.index,
				to: m.index + m[0].length,
				type
			};
			if (type === "substitution") mark.mid = m.index + 3 + m[1].length;
			marks.push(mark);
		}
	}
	marks.sort((a, b) => a.from - b.from);
	const result = [];
	let lastEnd = 0;
	for (const m of marks) {
		if (m.from < lastEnd) continue;
		result.push(m);
		lastEnd = m.to;
	}
	return result;
}
/** Lezer node names whose content is literal code — no CriticMarkup inside. */
const CODE_NODE_NAMES = new Set([
	"FencedCode",
	"CodeBlock",
	"InlineCode"
]);
/**
* Return the document text with characters inside code regions replaced by
* spaces (newlines preserved so offsets and line numbers still line up).
* Code regions come from the syntax tree — fenced blocks, INDENTED blocks
* (which the old hand-rolled masking missed), and inline spans — so this
* agrees byte-for-byte with what the editor treats as code.
*/
function maskCodeFromTree(state) {
	const text = state.doc.toString();
	const ranges = [];
	syntaxTree(state).iterate({ enter(node) {
		if (!CODE_NODE_NAMES.has(node.name)) return;
		ranges.push({
			from: node.from,
			to: node.to
		});
		return false;
	} });
	if (ranges.length === 0) return text;
	const out = text.split("");
	for (const { from, to } of ranges) for (let i = from; i < to && i < out.length; i++) if (out[i] !== "\n") out[i] = " ";
	return out.join("");
}
const addMark = Decoration.mark({ class: "cm-criticmarkup-addition" });
const delMark = Decoration.mark({ class: "cm-criticmarkup-deletion" });
const subMark = Decoration.mark({ class: "cm-criticmarkup-substitution" });
const subOldMark = Decoration.mark({ class: "cm-criticmarkup-substitution-old" });
const subNewMark = Decoration.mark({ class: "cm-criticmarkup-substitution-new" });
const hlMark = Decoration.mark({ class: "cm-criticmarkup-highlight" });
const delimMark = Decoration.mark({ class: "cm-criticmarkup-delim" });
/** Emit one mark as muted 3-char delimiters + styled payload between them.
*  Empty payloads (`{++++}`) add no payload range — CM6 rejects empty marks. */
function addDelimited(builder, m, payload) {
	builder.add(m.from, m.from + 3, delimMark);
	if (m.from + 3 < m.to - 3) builder.add(m.from + 3, m.to - 3, payload);
	builder.add(m.to - 3, m.to, delimMark);
}
function buildDecorations(state) {
	const marks = parseMarks(state);
	const builder = new RangeSetBuilder();
	for (let i = 0; i < marks.length; i++) {
		const m = marks[i];
		switch (m.type) {
			case "addition":
				addDelimited(builder, m, addMark);
				break;
			case "deletion":
				addDelimited(builder, m, delMark);
				break;
			case "highlight": {
				const next = marks[i + 1];
				if (!(next && next.type === "comment" && next.from === m.to)) addDelimited(builder, m, hlMark);
				break;
			}
			case "substitution":
				if (m.mid === void 0) {
					addDelimited(builder, m, subMark);
					break;
				}
				builder.add(m.from, m.from + 3, delimMark);
				if (m.from + 3 < m.to - 3) builder.add(m.from + 3, m.to - 3, subMark);
				if (m.from + 3 < m.mid) builder.add(m.from + 3, m.mid, subOldMark);
				if (m.mid + 2 < m.to - 3) builder.add(m.mid + 2, m.to - 3, subNewMark);
				builder.add(m.to - 3, m.to, delimMark);
				break;
		}
	}
	return builder.finish();
}
const REBUILD_TRIGGER = /[{}+\-=<>~`]/;
/** Slice all inserted text from a ChangeSet into a single string. */
function changedInsertedText(changes) {
	let inserted = "";
	changes.iterChanges((_fromA, _toA, _fromB, _toB, ins) => {
		if (ins.length > 0) inserted += ins.toString();
	});
	return inserted;
}
/** Slice all removed text out of the pre-change doc into a single string. */
function changedRemovedText(changes, oldDoc) {
	let removed = "";
	changes.iterChanges((fromA, toA) => {
		if (toA > fromA) removed += oldDoc.sliceString(fromA, toA);
	});
	return removed;
}
/** Number of changed bytes (max contiguous changed window in the new doc). */
function changeSpan(changes) {
	let lo = Infinity;
	let hi = -Infinity;
	changes.iterChanges((_fromA, _toA, fromB, toB) => {
		if (fromB < lo) lo = fromB;
		if (toB > hi) hi = toB;
	});
	return hi < 0 ? 0 : hi - lo;
}
/**
* CM6 extension that highlights CriticMarkup tokens.
*
* Incremental strategy (PATTERN 7): on each transaction, `RangeSet.map` re-
* positions the existing decorations through the change set in O(log n). Only
* when the change inserts/deletes a CriticMarkup or code trigger character —
* or the change is unusually large — do we fall back to a full re-parse.
* Typical typing of plain prose costs one `RangeSet.map`, not a whole-document
* regex scan. Effect-only transactions rebuild only when the incremental
* parse advanced (code masking beyond the initially-parsed region).
*/
function criticmarkupExtension() {
	return ViewPlugin.fromClass(class {
		constructor(view) {
			this._fullBuilds = 0;
			this.decorations = buildDecorations(view.state);
			this._fullBuilds = 1;
		}
		update(update) {
			if (!update.docChanged) {
				if (syntaxTree(update.state) != syntaxTree(update.startState)) {
					this.decorations = buildDecorations(update.state);
					this._fullBuilds++;
				}
				return;
			}
			const { changes } = update;
			const span = changeSpan(changes);
			const inserted = changedInsertedText(changes);
			const removed = changedRemovedText(changes, update.startState.doc);
			const touchesTrigger = REBUILD_TRIGGER.test(inserted) || REBUILD_TRIGGER.test(removed);
			if (span <= 1e3 && !touchesTrigger) {
				this.decorations = this.decorations.map(changes);
				return;
			}
			this.decorations = buildDecorations(update.state);
			this._fullBuilds++;
		}
	}, { decorations: (v) => v.decorations });
}

//#endregion
//#region src/cm6/cm-highlight.ts
const mossHighlight = HighlightStyle.define([
	{
		tag: tags.link,
		color: "var(--moss-hl-link)"
	},
	{
		tag: tags.url,
		color: "var(--moss-hl-link)"
	},
	{
		tag: tags.processingInstruction,
		color: "var(--moss-hl-punct)"
	},
	{
		tag: tags.squareBracket,
		color: "var(--moss-hl-punct)"
	},
	{
		tag: tags.heading,
		fontWeight: "600"
	},
	{
		tag: tags.emphasis,
		fontStyle: "italic"
	},
	{
		tag: tags.strong,
		fontWeight: "600"
	},
	{
		tag: tags.keyword,
		color: "var(--moss-hl-keyword)"
	},
	{
		tag: [tags.string, tags.special(tags.string)],
		color: "var(--moss-hl-string)"
	},
	{
		tag: tags.comment,
		color: "var(--moss-hl-comment)",
		fontStyle: "italic"
	},
	{
		tag: [
			tags.number,
			tags.bool,
			tags.null
		],
		color: "var(--moss-hl-string)"
	},
	{
		tag: [tags.propertyName, tags.attributeName],
		color: "var(--moss-hl-attr)"
	},
	{
		tag: [tags.function(tags.variableName), tags.function(tags.propertyName)],
		color: "var(--moss-hl-keyword)"
	},
	{
		tag: tags.operator,
		color: "var(--moss-hl-operator)"
	},
	{
		tag: tags.tagName,
		color: "var(--moss-hl-keyword)"
	},
	{
		tag: tags.typeName,
		color: "var(--moss-hl-keyword)"
	}
]);
function mossHighlightExtension() {
	return syntaxHighlighting(mossHighlight);
}

//#endregion
//#region src/cm6/cm-shortcode-block.ts
/**
* Block-decoration StateField for shortcode blocks: pairs Open↔Close fence
* markers from the synchronous Lezer tree and decorates them. The document alone
* decides how a block's layout and text render; the caret only colours one rail (`cm-shortcode-caret-rail.ts`). The colons of a paired opening
* fence and the whole closing fence hang into the margin (see `shortcodeFences`).
*
* On a long document the tree can stop short of the end; the field rebuilds when
* the parse advances (`treeAdvanced`), so late blocks decorate once it reaches them.
*/
const DEFAULT_STRINGS$1 = {
	legacyDividerLabel: () => "old divider — use +++",
	legacyDividerTooltip: () => "The grid still splits here, but --- is the old way to write a cell divider. Replace it with +++.",
	cellLabel: (n) => `Cell ${n}`
};
/**
* Pair Open↔Close fence markers with a plain stack: a close pops the innermost
* open, whatever its colon count. Each block carries its nested `children`.
* When the tree stops short of the document, an open still waiting for its close
* keeps its margin run, so it does not flicker unhung when the parse reaches the close.
*/
function pairShortcodes(state, tree) {
	const stack = [];
	const blocks = [];
	const fences = [];
	tree.iterate({ enter(node) {
		if (node.name === "ShortcodeOpenLine") {
			const lineFrom = state.doc.lineAt(node.from).from;
			const m = SHORTCODE_OPEN_RE.exec(state.doc.sliceString(lineFrom, node.to));
			const arity = m ? m[2].length : 3;
			let name = "", attrs = "";
			const c = node.node.cursor();
			if (c.firstChild()) do
				if (c.name === "ShortcodeName") name = state.doc.sliceString(c.from, c.to);
				else if (c.name === "ShortcodeAttrs") attrs = state.doc.sliceString(c.from, c.to).trim();
			while (c.nextSibling());
			const outer = stack[stack.length - 1];
			const depth = stack.length + 1;
			const fence = {
				from: node.from,
				to: node.from + arity,
				role: "open",
				depth
			};
			stack.push({
				from: lineFrom,
				arity,
				name,
				attrs,
				children: [],
				fence,
				depth,
				shade: (outer?.shade ?? 0) + (name ? 1 : 0),
				shadeFrom: name ? depth : outer?.shadeFrom ?? 0
			});
		} else if (node.name === "ShortcodeCloseLine") {
			const open = stack.pop();
			if (open) {
				const block = {
					from: open.from,
					to: node.to,
					name: open.name,
					attrs: open.attrs,
					closeFrom: node.from,
					arity: open.arity,
					children: open.children,
					depth: open.depth,
					shade: open.shade,
					shadeFrom: open.shadeFrom
				};
				if (stack.length > 0) stack[stack.length - 1].children.push(block);
				else blocks.push(block);
				fences.push(open.fence, {
					from: node.from,
					to: node.from + state.doc.sliceString(node.from, node.to).trimEnd().length,
					role: "close",
					depth: open.fence.depth
				});
			}
		}
	} });
	if (tree.length < state.doc.length) for (const open of stack) fences.push(open.fence);
	return {
		blocks,
		fences: fences.sort((a, b) => a.from - b.from),
		dividers: dividersOf(state, blocks)
	};
}
/** The `+++` lines of every block's own cells, once per pairing. The cell number counts the retired `---` too, as the build does. */
function dividersOf(state, blocks) {
	const out = [];
	for (const block of flattenBlocks(blocks)) ownDividerLines(state, block).forEach((l, i) => {
		const text = state.doc.sliceString(l.from, l.to);
		if (isCellDividerLine(text)) out.push({
			from: l.from + text.length - text.trimStart().length,
			to: l.from + text.trimEnd().length,
			cell: i + 2,
			block: block.name
		});
	});
	return out.sort((a, b) => a.from - b.from);
}
/**
* True when the incremental parse extended the tree without a doc change —
* the parse worker's effect-only transactions on large documents. Without
* this trigger, blocks beyond the initially-parsed region never decorate
* until the next edit or cursor move (scrolling produces no transaction at
* all for StateFields).
*/
function treeAdvanced(tr) {
	return syntaxTree(tr.state) != syntaxTree(tr.startState);
}
const shortcodeStringsFacet = Facet.define({ combine: (parts) => Object.assign({ ...DEFAULT_STRINGS$1 }, ...parts) });
const buildState = (state) => {
	const pairs = pairShortcodes(state, syntaxTree(state));
	return {
		...pairs,
		decorations: buildBlockDecorations(state, pairs.blocks, pairs.dividers, state.facet(shortcodeStringsFacet))
	};
};
/** The pairing every reader of the blocks needs, rebuilt with the decorations when the document changes or the parse advances. An extension that reads it lists it; the editor's `shortcodeBlockExtension` shares it. */
const shortcodeBlockField = StateField.define({
	create: buildState,
	update(value, tr) {
		if (!tr.docChanged && !treeAdvanced(tr)) return value;
		return buildState(tr.state);
	},
	provide: (f) => EditorView.decorations.from(f, (v) => v.decorations)
});
const pairsOf = (state) => state.field(shortcodeBlockField);
/** The TOP-LEVEL blocks of the document as the field last paired them (needs `shortcodeBlockField` installed); each carries its nested `children`. On a long document that is only as far as the parse has reached: a command that must see every pair uses `shortcodeBlocksIn` on a forced tree. */
const collectShortcodeBlocks = (state) => pairsOf(state).blocks;
/** The top-level blocks of `tree`, paired afresh (the field's pairing stops where its tree does). */
const shortcodeBlocksIn = (state, tree) => pairShortcodes(state, tree).blocks;
/** The margin runs of every paired fence, in document order. */
const shortcodeFences = (state) => pairsOf(state).fences;
/** The `+++` cell dividers inside paired blocks, in document order (needs `shortcodeBlockField` installed). */
const shortcodeDividers = (state) => pairsOf(state).dividers;
/** The start of every line of `block`, its fences included. */
function blockLineStarts(state, block) {
	const out = [];
	for (let n = state.doc.lineAt(block.from).number; n <= state.doc.lineAt(block.to).number; n++) out.push(state.doc.line(n).from);
	return out;
}
/** Flatten a block tree to a document-ordered list (parent before children). */
function flattenBlocks(blocks) {
	const out = [];
	const walk = (b) => {
		out.push(b);
		for (const c of b.children) walk(c);
	};
	for (const b of blocks) walk(b);
	return out;
}
/**
* Char ranges covered by every `:::` fence BODY — the open and close fence
* lines excluded, document order, non-overlapping.
*
* Only TOP-LEVEL blocks contribute a range. A nested `::::buttons` lives inside
* its parent's body by construction, so adding it would produce a second range
* covering ground the parent already covers — and a caller asking "is this
* position in a fence body?" would then have to dedupe. One range per top-level
* block answers that question in one pass.
*
* Exists so the editor can render a fence body at STRUCTURE density (media
* become one-line tokens) while ordinary body text is untouched. Lives here
* rather than in the editor so there stays exactly one reader of the block
* tree; two readers of the same structure drift.
*/
function shortcodeBodyRanges(state) {
	const out = [];
	for (const top of collectShortcodeBlocks(state)) {
		const bodyFrom = Math.min(state.doc.lineAt(top.from).to + 1, top.closeFrom);
		if (bodyFrom < top.closeFrom) out.push({
			from: bodyFrom,
			to: top.closeFrom
		});
	}
	return out;
}
/** True when `pos` falls inside any fence body. Linear over the ranges, which
*  number one per top-level block on the page — the caller that runs per
*  syntax-tree node computes the ranges ONCE and passes them in. */
function inShortcodeBody(ranges, pos) {
	return ranges.some((r) => pos >= r.from && pos < r.to);
}
/** Shortcodes whose body splits into cells on a `+++` line (grid, buttons). */
const CELL_DIVIDER_NAMES = new Set(["grid", "buttons"]);
/** A body line that is exactly `+++` — the cell divider (mirrors the Rust
*  `split_grid_cells` / `cells::split_cells` rule; legacy `---` form omitted). */
function isCellDividerLine(text) {
	return text.trim() === "+++";
}
/**
* A body line that is exactly `---` — the OLD spelling of a cell divider.
* Still accepted by the build (`split_grid_cells`), still deprecated, and only
* ever a divider inside `:::grid`: `split_cells`, which every other cell type
* uses, does not know `---` at all. Mirrors `match_divider` in the Rust
* `editor_scan`, which likewise flags `---` only at grid depth.
*/
function isLegacyDividerLine(text) {
	return text.trim() === "---";
}
/** The deepest block whose BODY contains `lineFrom`, or null. */
function innermostBlockAt(lineFrom, subtree) {
	let innermost = null;
	for (const b of subtree) if (b.from < lineFrom && lineFrom < b.closeFrom) {
		if (!innermost || b.from > innermost.from) innermost = b;
	}
	return innermost;
}
/**
* True when the INNERMOST block containing `lineFrom` in its body is a
* cell-dividing shortcode (grid or buttons). A `+++` inside a nested
* `::::buttons` still divides (buttons is a cell type); it renders as literal
* body text only when the innermost container is a NON-cell type (e.g. hero) —
* matching the build, which splits cells per-block, not recursively.
*/
function dividesCellsAt(lineFrom, subtree) {
	const innermost = innermostBlockAt(lineFrom, subtree);
	return innermost != null && CELL_DIVIDER_NAMES.has(innermost.name);
}
/**
* True when a `---` on this line is a deprecated cell divider rather than
* ordinary content — i.e. the innermost enclosing block is a `:::grid`.
* Inside `:::buttons` (or anywhere else) `---` is just text, and hinting
* there would be wrong.
*/
function legacyDividesCellsAt(lineFrom, subtree) {
	return innermostBlockAt(lineFrom, subtree)?.name === "grid";
}
/** The lines of `block`'s own cell dividers (`+++`, and the old `---` in a grid), never those of a block nested in it. */
function ownDividerLines(state, block) {
	const subtree = flattenBlocks([block]);
	const out = [];
	for (let n = state.doc.lineAt(block.from).number + 1; n < state.doc.lineAt(block.closeFrom).number; n++) {
		const ln = state.doc.line(n);
		if ((isCellDividerLine(ln.text) && dividesCellsAt(ln.from, subtree) || isLegacyDividerLine(ln.text) && legacyDividesCellsAt(ln.from, subtree)) && innermostBlockAt(ln.from, subtree) === block) out.push({
			from: ln.from,
			to: ln.to
		});
	}
	return out;
}
/**
* Count the legacy `---` dividers the Rust `editor_scan` would also count:
* only those directly in a TOP-LEVEL `:::grid` body. Exists so the dev-only
* divergence check can compare the two parsers on dividers, not just on block
* names — the grid-only rule above is now written twice and would otherwise
* drift silently.
*/
function topLevelLegacyDividerCount(state) {
	let n = 0;
	for (const top of collectShortcodeBlocks(state)) {
		if (top.name !== "grid") continue;
		const subtree = flattenBlocks([top]);
		let pos = state.doc.lineAt(top.from).from;
		while (pos <= top.to) {
			const ln = state.doc.lineAt(pos);
			if (isLegacyDividerLine(ln.text) && innermostBlockAt(ln.from, subtree) === top) n++;
			if (ln.to + 1 > top.to) break;
			pos = ln.to + 1;
		}
	}
	return n;
}
/**
* The note next to a `---` cell divider: it still works, but `+++` is the
* spelling to use. Sits at the END of the divider line so the author reads
* what they typed first and the correction second, and so it never competes
* with a decoration over the `---` itself — live-preview may already have
* turned that text into a rule or a setext heading marker.
*
* Deliberately not a replacement: hiding the `---` would leave the author
* told to type `+++` with nothing visible to change.
*/
var LegacyDividerHintWidget = class extends WidgetType {
	constructor(linePos, strings) {
		super();
		this.linePos = linePos;
		this.strings = strings;
	}
	eq(o) {
		return o.linePos === this.linePos;
	}
	toDOM() {
		const el = document.createElement("span");
		el.className = "cm-sc-legacy-hint";
		el.textContent = this.strings.legacyDividerLabel();
		el.setAttribute("data-tooltip", this.strings.legacyDividerTooltip());
		el.addEventListener("mousedown", (e) => {
			e.preventDefault();
			e.stopPropagation();
			const view = EditorView.findFromDOM(el);
			if (!view) return;
			view.dispatch({
				selection: { anchor: this.linePos },
				scrollIntoView: true
			});
			view.focus();
		});
		return el;
	}
	ignoreEvent(e) {
		return e.type !== "mousedown";
	}
};
const MARK_SC_DELIM = Decoration.mark({ class: "cm-sc-delim" });
const MARK_SC_FENCE = Decoration.mark({ class: "cm-sc-delim" });
const MARK_SC_NAME = Decoration.mark({ class: "cm-sc-name" });
const MARK_SC_ATTR_KEY = Decoration.mark({ class: "cm-sc-attr-key" });
/**
* Token marks for an OPEN fence line (`:::name {k=v}`): the repeated fence
* characters are muted like the braces, name in keyword weight, attr keys
* secondary, values plain. Reuses the fence grammar's own regex and the attr parser — no second
* parser. Marks are emitted left-to-right so the RangeSetBuilder stays sorted.
*/
function addOpenFenceTokenMarks(builder, ln, nameless) {
	const m = SHORTCODE_OPEN_RE.exec(ln.text);
	if (!isOpenMatch(m)) return;
	const colonsFrom = ln.from + m[1].length;
	const colonsTo = colonsFrom + m[2].length;
	builder.add(colonsFrom, colonsTo, MARK_SC_FENCE);
	const nameLen = m[3]?.length ?? 0;
	if (nameLen > 0) builder.add(colonsTo, colonsTo + nameLen, MARK_SC_NAME);
	const brace = ln.text.indexOf("{", m[1].length + m[2].length + nameLen);
	if (brace === -1) return;
	if (nameless) {
		builder.add(ln.from + brace, ln.from + ln.text.trimEnd().length, MARK_SC_DELIM);
		return;
	}
	builder.add(ln.from + brace, ln.from + brace + 1, MARK_SC_DELIM);
	const kvs = parseAttrKvSpans(ln.text.slice(brace));
	if (kvs === null) return;
	for (const kv of kvs) builder.add(ln.from + brace + kv.keyFrom, ln.from + brace + kv.keyTo, MARK_SC_ATTR_KEY);
	const close = ln.text.lastIndexOf("}");
	if (close > brace) builder.add(ln.from + close, ln.from + close + 1, MARK_SC_DELIM);
}
/** Mutes the trimmed content of a line that is nothing but repeated fence
*  characters — the closing `:::` or a `+++` cell divider. */
function addFenceLineMark(builder, ln) {
	const indent = ln.text.length - ln.text.trimStart().length;
	const len = ln.text.trim().length;
	if (len > 0) builder.add(ln.from + indent, ln.from + indent + len, MARK_SC_FENCE);
}
function buildBlockDecorations(state, blocks, dividers, strings) {
	const builder = new RangeSetBuilder();
	const dividerAt = new Map(dividers.map((d) => [state.doc.lineAt(d.from).from, d]));
	const line = (kind, b, extra = {}) => Decoration.line({
		class: `cm-sc-line cm-sc-line-${kind} cm-sc-rail${b.shade ? " cm-sc-shaded" : ""}`,
		attributes: {
			style: `--sc-depth:${b.depth};--sc-shade:${b.shade};--sc-from:${b.shadeFrom}`,
			...extra
		}
	});
	for (const top of blocks) {
		const subtree = flattenBlocks([top]);
		const openByStart = /* @__PURE__ */ new Map();
		const closeByStart = /* @__PURE__ */ new Map();
		for (const b of subtree) {
			openByStart.set(b.from, b);
			closeByStart.set(b.closeFrom, b);
		}
		const around = [];
		let pos = state.doc.lineAt(top.from).from;
		while (pos <= top.to) {
			const ln = state.doc.lineAt(pos);
			const open = openByStart.get(ln.from);
			if (open) {
				around.push(open);
				builder.add(ln.from, ln.from, line("fence", open));
				addOpenFenceTokenMarks(builder, ln, !open.name);
			} else if (closeByStart.has(ln.from)) {
				builder.add(ln.from, ln.from, line("fence", around.pop()));
				addFenceLineMark(builder, ln);
			} else if (isCellDividerLine(ln.text) && dividesCellsAt(ln.from, subtree)) {
				const d = dividerAt.get(ln.from);
				builder.add(ln.from, ln.from, line("divider", around[around.length - 1], d?.block === "grid" ? { "data-label": strings.cellLabel(d.cell) } : {}));
				addFenceLineMark(builder, ln);
			} else if (isLegacyDividerLine(ln.text) && legacyDividesCellsAt(ln.from, subtree)) {
				builder.add(ln.from, ln.from, line("legacy-divider", around[around.length - 1]));
				builder.add(ln.to, ln.to, Decoration.widget({
					widget: new LegacyDividerHintWidget(ln.from, strings),
					side: 1
				}));
			} else builder.add(ln.from, ln.from, line("body", around[around.length - 1]));
			if (ln.to + 1 > top.to) break;
			pos = ln.to + 1;
		}
	}
	return builder.finish();
}
function shortcodeBlockExtension(opts = {}) {
	return [shortcodeStringsFacet.of(opts.strings ?? {}), shortcodeBlockField];
}

//#endregion
//#region src/cm6/cm-shortcode-caret-rail.ts
/**
* The rail of the innermost block around the caret, in the accent colour. A
* colour only: it adds a class and one custom property to the lines of that
* block, drawn by the stylesheet on the rail that is already there, so the
* layout and the text stay a function of the document.
*/
/** The innermost paired block whose lines hold the caret, or null. */
function blockAroundCaret(state) {
	const head = state.selection.main.head;
	let found = null;
	for (const b of flattenBlocks(collectShortcodeBlocks(state))) if (b.from <= head && head <= b.to && (!found || b.depth > found.depth)) found = b;
	return found;
}
function build$1(state) {
	const block = blockAroundCaret(state);
	const builder = new RangeSetBuilder();
	if (!block) return builder.finish();
	const mark = Decoration.line({
		class: "cm-sc-here",
		attributes: { style: `--sc-here:${block.depth}` }
	});
	for (const from of blockLineStarts(state, block)) builder.add(from, from, mark);
	return builder.finish();
}
const caretRailField = StateField.define({
	create: build$1,
	update(value, tr) {
		const pairs = tr.state.field(shortcodeBlockField) !== tr.startState.field(shortcodeBlockField);
		return tr.docChanged || tr.selection || pairs ? build$1(tr.state) : value;
	},
	provide: (f) => EditorView.decorations.from(f)
});
/** Needs `shortcodeBlockField` installed before it. */
const shortcodeCaretRail = caretRailField;

//#endregion
//#region src/cm6/cm-shortcode-pick.ts
/**
* A block selected whole, from its opening fence line to its closing fence line,
* is one highlight: every line of it gets `cm-sc-picked` and the stylesheet
* paints one rectangle from the block's own rail (cm-shortcode-block.css), while
* the editor takes `cm-sc-block-picked` so the selection's own rectangles are not
* drawn over it. The selection itself is untouched, so Backspace, cut and copy act
* on whole lines from fence to fence. Its own extension: the block field is not
* rebuilt when the selection moves.
*/
/** The paired block the one selection covers exactly, whole lines from its opening fence to its closing fence. */
function blockSelected(state) {
	if (state.selection.ranges.length !== 1) return null;
	const { from, to } = state.selection.main;
	return flattenBlocks(collectShortcodeBlocks(state)).find((b) => b.from === from && state.doc.lineAt(b.closeFrom).to === to) ?? null;
}
function build(state) {
	const block = blockSelected(state);
	const builder = new RangeSetBuilder();
	if (!block) return builder.finish();
	const mark = Decoration.line({
		class: "cm-sc-picked",
		attributes: { style: `--sc-pick:${block.depth}` }
	});
	for (const from of blockLineStarts(state, block)) builder.add(from, from, mark);
	return builder.finish();
}
const pickField = StateField.define({
	create: build,
	update(value, tr) {
		const pairs = tr.state.field(shortcodeBlockField) !== tr.startState.field(shortcodeBlockField);
		return tr.docChanged || tr.selection || pairs ? build(tr.state) : value;
	},
	provide: (f) => [EditorView.decorations.from(f), EditorView.editorAttributes.from(f, (set) => set.size ? { class: "cm-sc-block-picked" } : {})]
});
/** Needs `shortcodeBlockField` installed before it. */
const shortcodePick = pickField;

//#endregion
//#region src/cm6/cm-link-clickable.ts
const clickableLinkDecoration = Decoration.mark({ class: "cm-link-clickable" });
/**
* `cm-link-clickable` on every link NODE and every EMBED node — the class the
* host's Cmd/Ctrl-held cursor rule keys on. Exported for unit tests.
*
* Embeds are a separate walk rather than an addition to `extractLinkTargets`:
* that extractor skips `WikilinkEmbed` on purpose, because a host may render an
* embed in place of its text. While it is rendered its source is hidden and
* nothing is painted; the moment the cursor reveals the raw `![[ … ]]`, a press
* follows it and the hand must say so.
*/
function buildLinkDecorations(state) {
	const builder = new RangeSetBuilder();
	const ranges = [];
	syntaxTree(state).iterate({ enter(node) {
		if (!isEmbedNode(node.name)) return;
		ranges.push({
			from: node.from,
			to: node.to
		});
		return false;
	} });
	for (const { nodeFrom, nodeTo } of extractLinkTargets(state)) ranges.push({
		from: nodeFrom,
		to: nodeTo
	});
	ranges.sort((a, b) => a.from - b.from || b.to - a.to);
	for (const r of ranges) builder.add(r.from, r.to, clickableLinkDecoration);
	return builder.finish();
}
/** The followable-cursor mark, rebuilt as the document or the viewport changes. */
function linkClickableExtension() {
	return ViewPlugin.fromClass(class LinkClickable {
		constructor(view) {
			this.decorations = buildLinkDecorations(view.state);
		}
		update(update) {
			if (update.docChanged || update.viewportChanged) this.decorations = buildLinkDecorations(update.state);
		}
	}, { decorations: (v) => v.decorations });
}

//#endregion
//#region src/cm6/cm-footnote.ts
/** A hung prefix's real characters, moved into the margin — never a bare
*  hide, so the characters stay there and stay editable. */
const MARK_HANG_DEF = Decoration.mark({ class: "cm-hang" });
/** Marks the definition's first line as one whose prefix hangs — paired with
*  `cm-hang` the way every other hung block prefix works. */
const LINE_HUNG = Decoration.line({ class: "cm-hung" });
/** "There is somewhere to go from here" — the editor's ONE followable-cursor
*  class (`.cm-editor.cm-meta-held .cm-link-clickable`, editor.css), the same
*  one links and embed cards wear.
*
*  Followability is a fact about the document, not about the caret, so it is
*  applied unconditionally alongside the chip rather than derived from it. */
const CLICKABLE = Decoration.mark({ class: "cm-link-clickable" });
/** Always-on line tint marking a line as note rather than body prose. Applied
*  to every line the definition spans — a note is a container, not a line. */
const LINE_DEF = Decoration.line({ class: "cm-lp-footnote-def" });
/** The reference's on-screen stand-in: a small chip carrying the label, at
*  the baseline rather than raised (raising can grow the line box). One
*  widget replaces the WHOLE `[^1]` — brackets and digit together — because a
*  hide with nothing standing in for it leaves the positions just before and
*  just after indistinguishable, which is the ambiguity this whole file
*  exists to avoid. `eq` is keyed on the label text alone, so retyping
*  elsewhere on the line reuses the same chip DOM node. */
var FootnoteChipWidget = class extends WidgetType {
	constructor(label) {
		super();
		this.label = label;
	}
	eq(other) {
		return other.label === this.label;
	}
	toDOM() {
		const span = document.createElement("span");
		span.className = "cm-footnote-chip";
		span.classList.add("cm-link-clickable");
		span.textContent = this.label;
		return span;
	}
	ignoreEvent() {
		return false;
	}
};
/** Direct children of `node` named `name`, in order. */
function childrenNamed(node, name) {
	const out = [];
	const cur = node.cursor();
	if (cur.firstChild()) do
		if (cur.name === name) out.push({
			from: cur.from,
			to: cur.to
		});
	while (cur.nextSibling());
	return out;
}
/**
* Every footnote in the document, indexed by label: where it is defined, and
* where it is first referenced.
*
* One walk answers all three questions the feature asks — may this marker
* render (is it defined), does this definition earn a back-jump (is it
* referenced), and where does either jump land. Splitting them across three
* walks is how a marker and its jump end up disagreeing about which
* definition is "the" one when a label is defined twice.
*
* Duplicate labels: FIRST wins, on both sides. The build renders the first
* definition's body and back-links to the first reference, so the
* editor's jump lands where the reader's would.
*/
function footnoteIndex(state) {
	const definitions$1 = /* @__PURE__ */ new Map();
	const firstRefs = /* @__PURE__ */ new Map();
	syntaxTree(state).iterate({ enter(node) {
		const into = node.name === "FootnoteDefinition" ? definitions$1 : node.name === "FootnoteRef" ? firstRefs : null;
		if (!into) return;
		const label = childrenNamed(node.node, "FootnoteLabel")[0];
		const marks = childrenNamed(node.node, "FootnoteMark");
		if (!label || marks.length === 0) return;
		const text = state.doc.sliceString(label.from, label.to);
		if (!into.has(text)) into.set(text, {
			from: node.from,
			to: node.to,
			labelFrom: label.from,
			labelTo: label.to,
			markEnd: marks[marks.length - 1].to
		});
		return node.name === "FootnoteDefinition" ? void 0 : false;
	} });
	return {
		definitions: definitions$1,
		firstRefs
	};
}
/**
* Where following the footnote at `pos` should land, or null.
*
* A footnote is a reference like any other, so it answers the same two
* gestures every other reference does (Cmd/Ctrl+click and Mod-Enter, wired in
* cm-link-nav.ts) — but it navigates WITHIN the document rather than opening a
* file, so it cannot go through `navigateToReference`.
*
* Both directions, matching what the built page gives a reader:
*   - on a marker  → its definition;
*   - on a definition's MARKER → its first reference (the build's `↩`
*     back-link).
*
* The definition side is deliberately scoped to the `[^1]:` chrome rather than
* the whole note. The note body is prose the author edits, and Mod-Enter with
* the caret in the middle of a sentence should insert a line, not teleport.
*
* Ends excluded, the rule `followTargetAt` uses and for the same reason: at
* `node.from` the caret is beside the construct, not on it, and Mod-Enter
* should still be Mod-Enter there.
*/
function footnoteJumpTarget(state, pos) {
	let node = syntaxTree(state).resolveInner(pos, 1);
	while (node && node.name !== "FootnoteRef" && node.name !== "FootnoteDefinition") node = node.parent;
	if (!node) return null;
	const label = childrenNamed(node.node, "FootnoteLabel")[0];
	if (!label) return null;
	const text = state.doc.sliceString(label.from, label.to);
	const { definitions: definitions$1, firstRefs } = footnoteIndex(state);
	if (node.name === "FootnoteRef") return pos > node.from && pos < node.to ? definitions$1.get(text) ?? null : null;
	const marks = childrenNamed(node.node, "FootnoteMark");
	const markEnd = marks.length ? marks[marks.length - 1].to : node.from;
	return pos > node.from && pos < markEnd ? firstRefs.get(text) ?? null : null;
}
/**
* Decorations for every footnote marker and definition in `state`.
*
* Returns an empty array for the overwhelmingly common case of a document
* with no footnotes, so the cost of the feature on an ordinary page is one
* tree walk that matches nothing.
*/
function footnoteDecorations(state) {
	const { definitions: definitions$1, firstRefs } = footnoteIndex(state);
	const decos = [];
	syntaxTree(state).iterate({ enter(node) {
		if (node.name === "FootnoteRef") {
			const label = childrenNamed(node.node, "FootnoteLabel")[0];
			if (!label) return false;
			const labelText = state.doc.sliceString(label.from, label.to);
			if (!definitions$1.has(labelText)) return false;
			decos.push({
				from: node.from,
				to: node.to,
				deco: Decoration.replace({ widget: new FootnoteChipWidget(labelText) })
			});
			return false;
		}
		if (node.name === "FootnoteDefinition") {
			const first = state.doc.lineAt(node.from).number;
			const last = state.doc.lineAt(node.to).number;
			for (let n = first; n <= last; n++) {
				const at = state.doc.line(n).from;
				decos.push({
					from: at,
					to: at,
					deco: LINE_DEF
				});
				if (n === first) decos.push({
					from: at,
					to: at,
					deco: LINE_HUNG
				});
			}
			const label = childrenNamed(node.node, "FootnoteLabel")[0];
			if (!label) return;
			const marks = childrenNamed(node.node, "FootnoteMark");
			const chromeEnd = marks.length ? marks[marks.length - 1].to : node.from;
			if (firstRefs.has(state.doc.sliceString(label.from, label.to)) && chromeEnd > node.from) decos.push({
				from: node.from,
				to: chromeEnd,
				deco: CLICKABLE
			});
			if (chromeEnd > node.from) decos.push({
				from: node.from,
				to: chromeEnd,
				deco: MARK_HANG_DEF
			});
			return;
		}
	} });
	return decos;
}
/** Base styles, so the feature needs no edit to a stylesheet to work. */
const footnoteTheme = EditorView.baseTheme({
	".cm-footnote-chip": {
		fontSize: "0.72em",
		color: "var(--moss-color-accent)"
	},
	".cm-lp-footnote-def": { color: "var(--moss-color-text-secondary)" }
});
const footnoteViewPlugin = ViewPlugin.fromClass(class {
	constructor(view) {
		this.decorations = this.build(view);
	}
	update(update) {
		if (update.view.composing) {
			this.decorations = this.decorations.map(update.changes);
			return;
		}
		if (update.docChanged || update.viewportChanged || syntaxTree(update.state) !== syntaxTree(update.startState)) this.decorations = this.build(update.view);
	}
	build(view) {
		const decos = footnoteDecorations(view.state);
		return Decoration.set(decos.map((d) => d.deco.range(d.from, d.to)), true);
	}
}, { decorations: (v) => v.decorations });
/** Test-only seam onto the live plugin instance, so a test can read its
*  current decoration set without going through the DOM. Production code
*  never imports this, only the test file does. */
const footnoteViewPluginForTest = footnoteViewPlugin;
/**
* The extension: a ViewPlugin that decorates the visible document, plus the
* base theme. Registered separately from other syntax passes — the two
* produce disjoint ranges, and keeping this pass standalone means the
* footnote feature is one file to read and one line to remove.
*/
function footnoteExtension() {
	return [footnoteViewPlugin, footnoteTheme];
}

//#endregion
//#region src/style-tokens.ts
/**
* What kind of value a stylesheet's custom property holds, and the choices the
* same stylesheet offers for it. Every choice is another token the file itself
* declares: its font stacks, its size and spacing steps. A value with nothing
* to choose from is just a value; no step is ever made up.
*/
const VAR = /^var\(\s*(--[\w-]+)\s*(?:,\s*([^]*))?\)$/;
const MAX_DEPTH = 8;
/** The token a `var()` value names, or null for any other value. */
function varName(value) {
	return VAR.exec(value.trim())?.[1] ?? null;
}
/** Follow `var()` through the file's declarations (or its fallback) to the value it stands for. */
function followVar(text, defs, depth = 0) {
	const m = VAR.exec(text.trim());
	if (!m) return text;
	const next = defs.get(m[1])?.value ?? m[2];
	return next === void 0 || depth >= MAX_DEPTH ? null : followVar(next, defs, depth + 1);
}
const GENERIC_FAMILY = /^(?:serif|sans-serif|monospace|cursive|fantasy|system-ui|math|emoji|fangsong|ui-(?:serif|sans-serif|monospace|rounded))$/i;
const SYSTEM_ALIAS = /^(?:-apple-system|BlinkMacSystemFont|system-ui)$/i;
const FAMILY = /^(?:"[^"]+"|'[^']+'|-?[a-z][\w-]*(?:\s+-?[a-z][\w-]*)*)$/i;
/**
* A font stack: a comma list of family names that ends in a generic family
* or quotes a face, so `320`, `normal` and `currentColor` are not one.
*/
function isFontStack(value) {
	const families = value.split(",").map((f) => f.trim());
	if (!families.every((f) => FAMILY.test(f))) return false;
	return families.some((f) => GENERIC_FAMILY.test(f) || /^["']/.test(f));
}
/** A stack's name: its first face that is not the platform's alias for its own UI font. */
function faceLabel(stack) {
	const families = stack.split(",").map((f) => f.trim().replace(/^["']|["']$/g, ""));
	return families.find((f) => !SYSTEM_ALIAS.test(f)) ?? families[0];
}
/** A step's name, the end of `--space-lg`, `--step--1` or `--read-h2`. */
const STEP = /^(--[\w-]*?[a-z\d])-(-?\d+|\d*x*[sml]|sm|md|lg|base|h[1-6])$/i;
const norm = (value) => value.trim().replace(/\s+/g, " ").toLowerCase();
/** Families of two or more tokens named as steps of one scale, in file order. */
function scales(defs) {
	const out = /* @__PURE__ */ new Map();
	for (const [name, { value }] of defs) {
		const m = STEP.exec(name);
		const resolved = followVar(value, defs);
		if (!m || resolved === null || parseColour(resolved) || isFontStack(resolved)) continue;
		const steps = out.get(m[1]) ?? [];
		steps.push({
			name,
			label: m[2],
			value: value.trim()
		});
		out.set(m[1], steps);
	}
	for (const [prefix, steps] of out) if (steps.length < 2) out.delete(prefix);
	return out;
}
/** The table's spacing group as custom properties, smallest first: the group is listed alphabetically, which is not a scale. */
function spacingSteps(table) {
	return (table.spacing ?? []).map((t) => ({
		name: `--${t.name}`,
		value: t.value
	})).sort((a, b) => parseFloat(a.value) - parseFloat(b.value));
}
/** The table's tokens, then the file's: a token's value is the file's own definition, else the table's default; the table's order is kept. */
function seeded(defs, entries) {
	const all = new Map(entries.map((b) => [b.name, { value: b.value }]));
	for (const [name, def] of defs) all.set(name, def);
	return all;
}
/** The table's colour tokens as custom properties: the `--moss-color-*` ones. */
function tableColours(table) {
	return (table.color ?? []).filter((t) => t.name.startsWith("moss-color-")).map((t) => ({
		name: `--${t.name}`,
		value: t.value
	}));
}
/**
* The site's colour tokens the file can point a colour at: the table's `--moss-color-*` and every colour the file
* defines itself, each with the colour it resolves to. A token that is not a colour is not offered.
*/
function colourPalette(defs, table = {}) {
	const own = tableColours(table);
	const all = seeded(defs, own);
	const choices = [];
	for (const name of new Set([...own.map((t) => t.name), ...defs.keys()])) {
		const value = all.get(name).value.trim();
		const css = followVar(value, all);
		if (css !== null && parseColour(css)) choices.push({
			name,
			label: name.replace(/^--(?:moss-color-)?/, ""),
			value,
			css
		});
	}
	return choices;
}
/**
* The kind of each token, and its choices, read from every declaration in its
* file; the file's scales are read once. The host's `table` supplies the steps
* of its spacing scale the file does not declare: the file's own value for a
* step wins. A step's own line is a free value, as in a scale the file declares.
*/
function tokenKinds(defs, table = {}) {
	const all = seeded(defs, spacingSteps(table));
	const scaleMap = scales(all);
	return (name) => tokenKind(name, all, scaleMap);
}
function tokenKind(name, defs, scaleMap) {
	const value = defs.get(name)?.value.trim() ?? "";
	const resolved = followVar(value, defs);
	if (resolved !== null && parseColour(resolved)) return { kind: "colour" };
	const named = varName(value);
	const scaleList = [...scaleMap.values()];
	if (scaleList.some((steps) => steps.some((s) => s.name === name))) return { kind: "value" };
	const byName = scaleList.find((steps) => steps.some((s) => s.name === named));
	if (byName) return {
		kind: "steps",
		choices: byName,
		byVar: true
	};
	if (resolved !== null && isFontStack(resolved)) {
		const seen = /* @__PURE__ */ new Set();
		const choices = [];
		for (const [other, def] of defs) {
			const own$1 = def.value.trim();
			if (varName(own$1) || !isFontStack(own$1) || seen.has(norm(own$1))) continue;
			seen.add(norm(own$1));
			choices.push({
				name: other,
				label: faceLabel(own$1),
				value: own$1.replace(/\s+/g, " ")
			});
		}
		return choices.length > 1 ? {
			kind: "font",
			choices,
			byVar: named !== null
		} : { kind: "value" };
	}
	const own = [...scaleMap].filter(([prefix]) => name.startsWith(`${prefix}-`)).sort(([a], [b]) => b.length - a.length)[0]?.[1];
	return own?.some((s) => norm(s.value) === norm(value)) ? {
		kind: "steps",
		choices: own,
		byVar: false
	} : { kind: "value" };
}
/** What a choice writes into a line of this kind. */
function choiceText(choice, byVar) {
	return byVar ? `var(${choice.name})` : choice.value;
}
/** Which choice the line's value already is, or -1. */
function chosenIndex(choices, byVar, value) {
	const named = varName(value);
	return choices.findIndex((c) => byVar ? c.name === named : norm(c.value) === norm(value));
}

//#endregion
//#region src/cm6/cm-token-widget.ts
/**
* The style aid's widget under a custom property's line: the control for that
* token's kind (`style-tokens`), which edits only the line's value. It shows
* under the declaration that holds the caret, one at a time, as a block
* widget; CodeMirror takes block widgets only from a state field.
*
* A colour's widget is the aid's own swatch and picker. Faces and steps write
* the theme's own choice in the form the line already uses; a scrub over the
* steps is reported, and only its release is written. Under a colour value on
* a rule line the widget is instead the site's palette, which writes `var()`.
*/
/** The steps row (the slider and its ticks, with padding), in px; a choices row that wraps is taller, and falls short by its extra lines. */
const WIDGET_HEIGHT = 72;
/**
* The gesture state of one control, and the document-wide Escape it listens for while `moving` (a native picker or a dragged slider
* may not hold focus). `stale` says the control is gone: the listener then removes itself.
*/
function escapable(doc, onEscape, stale = () => false) {
	let state = "idle";
	const heard = (e) => {
		if (stale()) to("idle");
		else if (e.key === "Escape") {
			e.preventDefault();
			onEscape();
		}
	};
	const to = (next) => {
		if (next === "moving") doc.addEventListener("keydown", heard, true);
		else doc.removeEventListener("keydown", heard, true);
		state = next;
	};
	return {
		get state() {
			return state;
		},
		to
	};
}
/** The custom property a `Declaration` node declares, or null for any other declaration. */
function tokenDeclaration(state, node) {
	const prop = node.firstChild;
	const colon = prop?.nextSibling;
	if (prop?.name !== "VariableName" || !colon) return null;
	const text = state.sliceDoc(colon.to, node.getChild("Important")?.from ?? node.to);
	const from = colon.to + (text.length - text.trimStart().length);
	return {
		name: state.sliceDoc(prop.from, prop.to),
		colon: colon.to,
		from,
		to: from + text.trim().length
	};
}
/**
* Every custom property this document declares. The first declaration is the
* one shown: a theme states its base values first and overrides them later
* (a dark scheme, a breakpoint), and which override applies depends on the
* page, which a source view cannot know. The count says there are others.
*/
function definitions(state) {
	const defs = /* @__PURE__ */ new Map();
	syntaxTree(state).iterate({ enter(node) {
		if (node.name !== "Declaration") return;
		const token = tokenDeclaration(state, node.node);
		const seen = token && defs.get(token.name);
		if (seen) seen.count++;
		else if (token) defs.set(token.name, {
			value: state.sliceDoc(token.from, token.to),
			at: token.colon,
			count: 1
		});
		return false;
	} });
	return defs;
}
/** The token declaration on the caret's line (the one holding the caret, when there are several). */
function tokenLineAt(state, pos = state.selection.main.head) {
	const line = state.doc.lineAt(pos);
	const found = [];
	syntaxTree(state).iterate({
		from: line.from,
		to: line.to,
		enter(node) {
			if (node.name !== "Declaration") return;
			const token = tokenDeclaration(state, node.node);
			if (token) found.push(token);
			return false;
		}
	});
	return found.find((t) => t.from <= pos && pos <= t.to) ?? found[0] ?? null;
}
var TokenWidget = class extends WidgetType {
	constructor(open, host, field) {
		super();
		this.open = open;
		this.host = host;
		this.field = field;
	}
	/** Everything the controls are built from; a widget of the same shape is synced in place, keeping focus. */
	get shape() {
		return JSON.stringify([this.open.line.name, this.open.kind]);
	}
	eq(other) {
		return other.shape === this.shape && other.open.value === this.open.value && other.open.swatch?.css === this.open.swatch?.css;
	}
	/** Write `insert` over the value of this token's line as it is now; false when there was nothing to write. */
	write(view, insert) {
		const line = view.state.field(this.field).open?.line;
		if (!line || line.name !== this.open.line.name || view.state.sliceDoc(line.from, line.to) === insert) return false;
		this.host.write(view, line.from, line.to, insert);
		return true;
	}
	toDOM(view) {
		const { line, kind } = this.open;
		const name = line.name ?? "";
		const { strings } = this.host;
		const row = document.createElement("div");
		row.className = "cm-moss-token-row";
		row.dataset.shape = this.shape;
		const box = document.createElement("div");
		box.className = "cm-moss-token";
		box.dataset.kind = kind.kind;
		row.append(box);
		row.addEventListener("keydown", (e) => {
			if (e.key === "Escape") {
				e.preventDefault();
				view.focus();
				return;
			}
			if (!(e.target instanceof HTMLInputElement && e.target.type === "text") && (e.metaKey || e.ctrlKey) && runScopeHandlers(view, e, "editor")) e.preventDefault();
		});
		const live = () => view.state.field(this.field).open;
		if (kind.kind === "colour") {
			const button = control("button", "cm-moss-token-swatch");
			button.append(Object.assign(document.createElement("span"), { className: "cm-moss-swatch-fill" }));
			button.addEventListener("click", () => {
				const open = live();
				if (open) this.host.pickColour(view, open.line.from, open.line.to);
			});
			box.append(button);
		} else if (kind.kind === "palette") {
			const group = control("div", "cm-moss-token-choices");
			group.setAttribute("role", "group");
			group.setAttribute("aria-label", strings.palette());
			for (const choice of kind.choices) {
				const chip = control("button", "cm-moss-token-chip");
				chip.title = choice.name;
				chip.setAttribute("aria-label", choice.name);
				chip.append(Object.assign(document.createElement("span"), { className: "cm-moss-swatch-fill" }));
				chip.querySelector(".cm-moss-swatch-fill").style.backgroundColor = choice.css;
				chip.addEventListener("click", () => this.write(view, choiceText(choice, true)));
				group.append(chip);
			}
			box.append(group);
		} else if (kind.kind === "font") {
			const group = control("div", "cm-moss-token-choices");
			group.setAttribute("role", "group");
			group.setAttribute("aria-label", strings.faces(name));
			for (const choice of kind.choices) {
				const button = control("button", "cm-moss-token-face");
				button.textContent = choice.label;
				button.title = choice.name;
				button.style.fontFamily = choice.value;
				button.addEventListener("click", () => this.write(view, choiceText(choice, kind.byVar)));
				group.append(button);
			}
			box.append(group);
		} else if (kind.kind === "steps") {
			const range = control("input", "cm-moss-token-steps");
			Object.assign(range, {
				type: "range",
				min: "0",
				max: String(kind.choices.length - 1),
				step: "1"
			});
			range.setAttribute("aria-label", strings.steps(name));
			const text = () => choiceText(kind.choices[Number(range.value)], kind.byVar);
			const gesture = escapable(range.ownerDocument, () => putBack("dropped"), () => !range.isConnected);
			const putBack = (then) => {
				const open = live();
				if (open) showStep(range, kind, open.value);
				if (open && gesture.state === "moving") this.host.scrub(view, {
					at: open.line.from,
					value: null
				});
				gesture.to(then);
			};
			for (const start of ["pointerdown", "focus"]) range.addEventListener(start, () => {
				if (gesture.state === "dropped") gesture.to("idle");
			});
			range.addEventListener("input", () => {
				const open = live();
				if (gesture.state === "dropped" || !open) {
					putBack(gesture.state);
					return;
				}
				valueText(range, kind);
				gesture.to("moving");
				this.host.scrub(view, {
					at: open.line.from,
					value: text()
				});
			});
			range.addEventListener("change", () => {
				if (gesture.state === "dropped" || !this.write(view, text())) putBack("idle");
				else gesture.to("idle");
			});
			const ticks = control("div", "cm-moss-token-ticks");
			ticks.setAttribute("aria-hidden", "true");
			for (const choice of kind.choices) ticks.append(Object.assign(document.createElement("span"), {
				textContent: choice.label,
				title: choice.value
			}));
			box.append(range, ticks);
		} else {
			const field = control("input", "cm-moss-token-value");
			Object.assign(field, {
				type: "text",
				spellcheck: false,
				autocomplete: "off"
			});
			field.setAttribute("aria-label", strings.value(name));
			field.addEventListener("keydown", (e) => {
				if (e.key === "Enter") {
					e.preventDefault();
					field.dispatchEvent(new Event("change"));
				}
				if (e.key === "Escape") field.value = live()?.value ?? field.value;
			});
			field.addEventListener("change", () => {
				const value = field.value.trim();
				if (value && !/[;{}]|\/\*/.test(value)) this.write(view, value);
				else field.value = live()?.value ?? "";
			});
			box.append(field);
		}
		this.sync(row);
		return row;
	}
	updateDOM(dom) {
		if (dom.dataset.shape !== this.shape) return false;
		this.sync(dom);
		return true;
	}
	/** Show the line's current value in controls built for this shape. */
	sync(box) {
		const { kind, value, swatch } = this.open;
		if (kind.kind === "colour") {
			const button = box.querySelector(".cm-moss-token-swatch");
			button.setAttribute("aria-label", swatch?.label ?? "");
			button.dataset.from = String(this.open.line.from);
			button.querySelector(".cm-moss-swatch-fill").style.backgroundColor = swatch?.css ?? "";
		} else if (kind.kind === "palette") {
			const at = chosenIndex(kind.choices, true, value);
			box.querySelectorAll(".cm-moss-token-chip").forEach((b, i) => b.setAttribute("aria-pressed", String(i === at)));
		} else if (kind.kind === "font") {
			const at = chosenIndex(kind.choices, kind.byVar, value);
			box.querySelectorAll(".cm-moss-token-face").forEach((b, i) => b.setAttribute("aria-pressed", String(i === at)));
		} else if (kind.kind === "steps") showStep(box.querySelector(".cm-moss-token-steps"), kind, value);
		else {
			const field = box.querySelector(".cm-moss-token-value");
			if (field.ownerDocument.activeElement !== field) field.value = value;
		}
	}
};
function control(tag, className) {
	const el = document.createElement(tag);
	el.className = className;
	if (el instanceof HTMLButtonElement) el.type = "button";
	return el;
}
/** Put the slider on the step `value` names. */
function showStep(range, kind, value) {
	range.value = String(Math.max(0, chosenIndex(kind.choices, kind.byVar, value)));
	valueText(range, kind);
}
function valueText(range, kind) {
	const choice = kind.choices[Number(range.value)];
	range.setAttribute("aria-valuetext", `${choice.label} · ${choice.value}`);
}
/** The widget under the caret's token line, for the style aid to include, and the file's custom properties it keeps for the aid's other readers. */
function tokenWidgets(host) {
	/** The palette is read from the table and the file's tokens once per parse, and only when a caret asks for it. */
	const paletteOf = (defs) => {
		let choices = null;
		return () => choices ??= colourPalette(defs, host.tokenTable);
	};
	const build$2 = (state, defs, kindOf = tokenKinds(defs, host.tokenTable), palette = paletteOf(defs)) => {
		const token = tokenLineAt(state);
		const colour = token ? null : host.ruleColour(state, state.selection.main.head, defs);
		const choices = colour ? palette() : [];
		const line = token ?? (choices.length ? colour : null);
		if (!line) return {
			defs,
			kindOf,
			palette,
			open: null,
			deco: Decoration.none
		};
		const open = {
			line,
			kind: colour ? {
				kind: "palette",
				choices
			} : kindOf(line.name),
			value: state.sliceDoc(line.from, line.to),
			swatch: host.swatch(state, line.from, line.to)
		};
		const widget = Decoration.widget({
			widget: new TokenWidget(open, host, field),
			block: true,
			side: 1
		});
		return {
			defs,
			kindOf,
			palette,
			open,
			deco: Decoration.set(widget.range(state.doc.lineAt(line.to).to))
		};
	};
	const field = StateField.define({
		create: (state) => build$2(state, definitions(state)),
		update(prev, tr) {
			const reparsed = tr.docChanged || syntaxTree(tr.state) !== syntaxTree(tr.startState);
			if (!reparsed && !tr.selection) return prev;
			return reparsed ? build$2(tr.state, definitions(tr.state)) : build$2(tr.state, prev.defs, prev.kindOf, prev.palette);
		},
		provide: (f) => EditorView.decorations.from(f, (s) => s.deco)
	});
	return {
		extension: [
			field,
			EditorState.transactionExtender.of((tr) => {
				if (!tr.selection || tr.docChanged) return null;
				const head = tr.newSelection.main.head;
				const line = tokenLineAt(tr.startState, head) ?? host.ruleColour(tr.startState, head, tr.startState.field(field).defs);
				if (!line || line.from === tr.startState.field(field).open?.line.from) return null;
				const doc = tr.startState.doc;
				const below = Math.min(doc.lineAt(line.to).to + 1, doc.length);
				const yMargin = below === doc.lineAt(line.to).to ? WIDGET_HEIGHT : void 0;
				return { effects: EditorView.scrollIntoView(EditorSelection.cursor(below, 1), {
					y: "nearest",
					yMargin
				}) };
			}),
			tokenWidgetTheme
		],
		definitionsOf: (state) => state.field(field).defs
	};
}
/** Move focus into the open widget's control (the chosen one, among several); false when there is none. */
function focusTokenWidget(view) {
	const box = view.contentDOM.querySelector(".cm-moss-token");
	const target = box?.querySelector("[aria-pressed=\"true\"]") ?? box?.querySelector("button, input");
	target?.focus();
	return !!target;
}
/** A checkerboard under a swatch's fill shows a translucent colour as translucent. */
const CHECKER = "repeating-conic-gradient(#c8c8c8 0% 25%, #fff 0% 50%) 50% / 8px 8px content-box";
const tokenWidgetTheme = EditorView.baseTheme({
	".cm-moss-token-row": { padding: "4px var(--moss-editor-line-inset, 0) 8px" },
	".cm-moss-token": {
		display: "flex",
		flexWrap: "wrap",
		alignItems: "center",
		gap: "6px",
		padding: "8px",
		maxWidth: "28rem",
		boxSizing: "border-box",
		fontFamily: "var(--moss-font-body, system-ui, sans-serif)",
		fontSize: "13px",
		lineHeight: "1.3",
		color: "var(--moss-color-text, inherit)",
		background: "var(--moss-color-surface, transparent)",
		border: "1px solid var(--moss-border-light, color-mix(in srgb, currentColor 18%, transparent))",
		borderRadius: "8px"
	},
	".cm-moss-token button, .cm-moss-token input": {
		font: "inherit",
		color: "inherit",
		margin: "0"
	},
	".cm-moss-token button": {
		minHeight: "28px",
		padding: "3px 10px",
		cursor: "pointer",
		background: "var(--moss-color-bg, Canvas)",
		border: "1px solid var(--moss-border-medium, color-mix(in srgb, currentColor 30%, transparent))",
		borderRadius: "6px"
	},
	".cm-moss-token button:hover": { background: "var(--moss-hover-overlay, color-mix(in srgb, currentColor 8%, transparent))" },
	".cm-moss-token button[aria-pressed=\"true\"]": {
		background: "var(--moss-color-text, CanvasText)",
		color: "var(--moss-color-bg, Canvas)",
		borderColor: "var(--moss-color-text, CanvasText)"
	},
	".cm-moss-token :focus-visible": {
		outline: "2px solid var(--moss-focus-ring, Highlight)",
		outlineOffset: "1px"
	},
	".cm-moss-token-choices": {
		display: "flex",
		flexWrap: "wrap",
		gap: "4px"
	},
	".cm-moss-token .cm-moss-token-chip": {
		width: "32px",
		padding: "3px",
		background: CHECKER
	},
	".cm-moss-token .cm-moss-token-chip[aria-pressed=\"true\"]": {
		background: CHECKER,
		borderColor: "var(--moss-color-text, CanvasText)",
		boxShadow: "0 0 0 1px var(--moss-color-text, CanvasText)"
	},
	".cm-moss-token-chip .cm-moss-swatch-fill": {
		display: "block",
		height: "20px",
		borderRadius: "3px"
	},
	".cm-moss-token .cm-moss-token-swatch": {
		width: "44px",
		padding: "3px",
		background: CHECKER
	},
	".cm-moss-token-swatch .cm-moss-swatch-fill": {
		display: "block",
		height: "20px",
		borderRadius: "3px"
	},
	".cm-moss-token-steps": {
		flex: "1 1 100%",
		accentColor: "var(--moss-color-accent, auto)"
	},
	".cm-moss-token-ticks": {
		flex: "1 1 100%",
		display: "flex",
		justifyContent: "space-between",
		fontFamily: "var(--moss-font-mono, ui-monospace, monospace)",
		fontSize: "11px",
		color: "var(--moss-color-text-secondary, inherit)"
	},
	".cm-moss-token .cm-moss-token-value": {
		flex: "1 1 auto",
		minWidth: "0",
		padding: "4px 8px",
		fontFamily: "var(--moss-font-mono, ui-monospace, monospace)",
		background: "var(--moss-color-bg, Canvas)",
		border: "1px solid var(--moss-border-medium, color-mix(in srgb, currentColor 30%, transparent))",
		borderRadius: "6px"
	}
});

//#endregion
//#region src/cm6/cm-colour.ts
/**
* The style aid for CSS in the editor: a swatch before every colour value, a
* picker that writes the chosen colour back in the value's own syntax, the
* colour a `var(--token)` resolves to, a quiet contrast mark on a rule whose
* text colour is too faint for its background, and under a custom property's
* line the control for its kind (`cm-token-widget`), of which the swatch and
* picker are the colour one.
*
* Everything reads the CSS syntax tree, so it works in a `.css` file, in an
* HTML file's `<style>`, and in any nested CSS the host's languages parse.
* The aid is a view of the text: the swatch is drawn from the literal, the
* picker's only output is an ordinary edit of that literal, and nothing is
* written until a colour is actually picked.
*
* The native `<input type="color">` is the picker: it is the platform's own
* (the system colour panel with its wheel on macOS), keyboard-reachable, and
* needs no code here. It speaks sRGB `#rrggbb` only, so alpha is kept from
* the literal and an oklch value outside sRGB is written back inside it.
*/
const DEFAULT_STRINGS = {
	pick: () => "Pick a colour",
	token: (name, value) => `${name} is ${value}`,
	tokenFirstOf: (name, value, count) => `${name} is ${value} where it is first defined, one of ${count} definitions in this file`,
	ratio: (value) => value.toFixed(1),
	contrast: (ratio) => `Text contrast ${ratio}:1 against this rule's background; body text needs 4.5:1`,
	faces: (name) => `Face for ${name}`,
	steps: (name) => `Step for ${name}`,
	value: (name) => `Value of ${name}`,
	palette: () => "Palette"
};
/** AA for body text (WCAG 2, 1.4.3). */
const MIN_CONTRAST = 4.5;
/** A pick is written once the picker has been still this long, so a drag is one edit, not hundreds. */
const PICK_SETTLE_MS = 400;
/** `colours` are the table's tokens: a `var()` to one the file does not define still resolves, to the build's default. */
function resolver(defs, colours = []) {
	const known = colours.length ? seeded(defs, colours) : defs;
	return (text) => {
		const target = followVar(text, known);
		const colour = target === null ? null : parseColour(target);
		const name = varName(text);
		if (!colour || !name) return colour && { colour };
		const def = defs.get(name);
		return {
			colour,
			token: {
				name,
				definedAt: def?.at ?? null,
				definitions: def?.count ?? 0
			}
		};
	};
}
/** Properties whose value can hold a colour; a colour name anywhere else (`font-family: Tan`) is just a word. */
const COLOUR_PROPERTY = /(?:^|-)colou?r$|^background|^border|^outline|shadow$|^fill$|^stroke$|^column-rule|^text-decoration|^text-emphasis/;
/** Functions whose arguments can be colours; a name inside any other (`paint(red)`, a worklet) is not one. */
const COLOUR_ARGUMENTS = /^(?:var|color-mix|light-dark|drop-shadow|(?:repeating-)?(?:linear|radial|conic)-gradient)$/;
/** A colour name counts where its declaration takes a colour, or as the whole value of a custom property. */
function nameIsColour(state, node, text) {
	if (!isNamedColour(text)) return false;
	let decl = node.parent;
	for (; decl && decl.name !== "Declaration"; decl = decl.parent) {
		const callee = decl.name === "CallExpression" ? decl.getChild("Callee") : null;
		if (callee && !COLOUR_ARGUMENTS.test(state.sliceDoc(callee.from, callee.to).toLowerCase())) return false;
	}
	const prop = decl?.firstChild;
	if (!decl || !prop) return false;
	if (prop.name === "VariableName") {
		const colon = prop.nextSibling;
		return !!colon && state.sliceDoc(colon.to, decl.to).trim() === text;
	}
	return prop.name === "PropertyName" && COLOUR_PROPERTY.test(state.sliceDoc(prop.from, prop.to).toLowerCase());
}
/** The colour a value node stands for, or null when it is not one. */
function colourAt(state, node, resolve) {
	const text = state.sliceDoc(node.from, node.to);
	if (node.name === "ValueName" && !nameIsColour(state, node, text)) return null;
	if (node.name === "CallExpression") {
		const callee = node.getChild("Callee");
		const fn = callee ? state.sliceDoc(callee.from, callee.to).toLowerCase() : "";
		if (fn !== "var" && !COLOUR_FUNCTIONS.has(fn)) return null;
	} else if (node.name !== "ColorLiteral" && node.name !== "ValueName") return null;
	const found = resolve(text);
	return found ? {
		from: node.from,
		to: node.to,
		...found
	} : null;
}
/** The colour values between `from` and `to`. */
function collectColourValues(state, from = 0, to = state.doc.length) {
	return collect(state, from, to, resolver(definitions(state)));
}
function collect(state, from, to, resolve) {
	const out = [];
	syntaxTree(state).iterate({
		from,
		to,
		enter(node) {
			if (node.name !== "ColorLiteral" && node.name !== "ValueName" && node.name !== "CallExpression") return;
			const value = colourAt(state, node.node, resolve);
			if (value) out.push(value);
			return node.name !== "CallExpression" || !value;
		}
	});
	return out;
}
/**
* Rules that set both `color` and an opaque single background colour whose
* contrast is under 4.5:1. The mark goes after the `color` value.
*/
function collectContrastMarks(state, from = 0, to = state.doc.length) {
	return contrastMarks(state, from, to, resolver(definitions(state)));
}
function contrastMarks(state, from, to, resolve) {
	const marks = [];
	syntaxTree(state).iterate({
		from,
		to,
		enter(node) {
			if (node.name !== "Block") return;
			let text = null;
			let background = [];
			for (let decl = node.node.firstChild; decl; decl = decl.nextSibling) {
				if (decl.name !== "Declaration") continue;
				const prop = decl.firstChild;
				if (prop?.name !== "PropertyName") continue;
				const name = state.sliceDoc(prop.from, prop.to).toLowerCase();
				if (name === "color") {
					const values = collect(state, decl.from, decl.to, resolve);
					text = values.length === 1 ? values[0] : null;
				} else if (name === "background-color" || name === "background") background = collect(state, decl.from, decl.to, resolve);
			}
			const bg = background.length === 1 ? background[0].colour : null;
			if (text && bg && bg.alpha === 1) {
				const ratio = contrastRatio(text.colour, bg.rgb);
				if (ratio < MIN_CONTRAST) marks.push({
					at: text.to,
					ratio
				});
			}
		}
	});
	return marks;
}
var SwatchWidget = class extends WidgetType {
	constructor(css, from, label, pickable) {
		super();
		this.css = css;
		this.from = from;
		this.label = label;
		this.pickable = pickable;
	}
	eq(other) {
		return other.css === this.css && other.from === this.from && other.label === this.label && other.pickable === this.pickable;
	}
	toDOM() {
		const swatch = document.createElement("span");
		swatch.className = this.pickable ? "cm-moss-swatch" : "cm-moss-swatch cm-moss-swatch-token";
		swatch.dataset.from = String(this.from);
		swatch.setAttribute("aria-label", this.label);
		swatch.dataset.tooltip = this.label;
		if (this.pickable) swatch.setAttribute("role", "button");
		const fill = document.createElement("span");
		fill.className = "cm-moss-swatch-fill";
		fill.style.backgroundColor = this.css;
		swatch.append(fill);
		return swatch;
	}
	ignoreEvent() {
		return false;
	}
};
var ContrastWidget = class extends WidgetType {
	constructor(ratio, label) {
		super();
		this.ratio = ratio;
		this.label = label;
	}
	eq(other) {
		return other.ratio === this.ratio && other.label === this.label;
	}
	toDOM() {
		const mark = document.createElement("span");
		mark.className = "cm-moss-contrast";
		mark.textContent = `${this.ratio}:1`;
		mark.setAttribute("aria-label", this.label);
		mark.dataset.tooltip = this.label;
		return mark;
	}
};
/** The swatch's own colour: the literal itself, so the browser draws exactly what the theme will. */
function swatchCss(state, v) {
	return v.token ? toCss(v.colour) : state.sliceDoc(v.from, v.to);
}
function toCss(c) {
	return c.alpha === 1 ? toHex(c.rgb) : `color-mix(in srgb, ${toHex(c.rgb)} ${Math.round(c.alpha * 100)}%, transparent)`;
}
function swatchLabel(strings, v) {
	const t = v.token;
	return !t ? strings.pick() : t.definitions > 1 ? strings.tokenFirstOf(t.name, toHex(v.colour.rgb), t.definitions) : strings.token(t.name, toHex(v.colour.rgb));
}
function decorate(view, strings, resolve) {
	const state = view.state;
	const values = [];
	const marks = [];
	for (const { from, to } of view.visibleRanges) {
		values.push(...collect(state, from, to, resolve));
		marks.push(...contrastMarks(state, from, to, resolve));
	}
	const ranges = [];
	for (const v of values) ranges.push({
		at: v.from,
		side: -1,
		deco: Decoration.widget({
			widget: new SwatchWidget(swatchCss(state, v), v.from, swatchLabel(strings, v), !v.token),
			side: -1
		})
	});
	for (const m of marks) {
		const ratio = strings.ratio(Math.floor(m.ratio * 10) / 10);
		ranges.push({
			at: m.at,
			side: 1,
			deco: Decoration.widget({
				widget: new ContrastWidget(ratio, strings.contrast(ratio)),
				side: 1
			})
		});
	}
	ranges.sort((a, b) => a.at - b.at || a.side - b.side);
	const builder = new RangeSetBuilder();
	for (const r of ranges) builder.add(r.at, r.at, r.deco);
	return {
		decorations: builder.finish(),
		values
	};
}
/** The colour value under (or touching) the caret, if any. */
function colourValueAtCaret(state, head = state.selection.main.head, colours = []) {
	return colourTouching(state, head, resolver(definitions(state), colours));
}
function colourTouching(state, head, resolve) {
	return collect(state, Math.max(0, head - 1), Math.min(state.doc.length, head + 1), resolve).find((v) => v.from <= head && head <= v.to) ?? null;
}
function styleAid(options = {}) {
	const strings = {
		...DEFAULT_STRINGS,
		...options.strings
	};
	const colours = tableColours(options.tokenTable ?? {});
	const resolverFor = (defs) => resolver(defs, colours);
	/** The colour value touching `pos` on a line that is not a custom property's own: the one the palette serves. */
	const ruleColourAt = (state, pos, defs = definitions(state)) => tokenLineAt(state, pos) ? null : colourTouching(state, pos, resolverFor(defs));
	const scrub = (view, s) => options.onScrub?.(view, s);
	const write = (view, from, to, insert) => {
		view.dispatch({
			changes: {
				from,
				to,
				insert
			},
			userEvent: "input.instrument",
			annotations: options.writeAnnotations?.()
		});
		const line = tokenLineAt(view.state, from);
		if (line?.from === from && line.to === from + insert.length) scrub(view, {
			at: from,
			value: insert,
			written: true
		});
	};
	const plugin = ViewPlugin.fromClass(class {
		constructor(view) {
			this.view = view;
			this.input = null;
			this.picking = null;
			this.settle = null;
			this.gesture = escapable(document, () => this.drop(), () => !this.picking);
			({decorations: this.decorations, values: this.values} = decorate(view, strings, resolverFor(widgets.definitionsOf(view.state))));
		}
		update(u) {
			const p = this.picking;
			if (p && u.docChanged) {
				this.picking = u.changes.touchesRange(p.from, p.to) ? null : {
					...p,
					from: u.changes.mapPos(p.from),
					to: u.changes.mapPos(p.to, -1)
				};
				if (!this.picking) this.gesture.to("idle");
			}
			if (u.docChanged || u.viewportChanged || syntaxTree(u.state) !== syntaxTree(u.startState)) ({decorations: this.decorations, values: this.values} = decorate(u.view, strings, resolverFor(widgets.definitionsOf(u.state))));
		}
		/** Open the picker on a value; a token's swatch moves the caret to its definition instead, and a rule line's value puts the caret in it, which opens the palette. */
		open(v) {
			const head = this.view.state.selection.main.head;
			if (v.token) {
				if (v.token.definedAt !== null) this.view.dispatch({
					selection: { anchor: v.token.definedAt },
					scrollIntoView: true
				});
				return;
			}
			if (ruleColourAt(this.view.state, v.from)) {
				if (head < v.from || head > v.to) this.view.dispatch({
					selection: { anchor: v.from },
					scrollIntoView: true
				});
				return;
			}
			const hex = toHex(v.colour.rgb);
			const line = tokenLineAt(this.view.state, v.from);
			const token = line?.from === v.from && line.to === v.to ? line.name : null;
			this.picking = {
				from: v.from,
				to: v.to,
				colour: v.colour,
				hex,
				token
			};
			this.gesture.to("idle");
			const input = this.pickerInput();
			input.value = hex;
			const at = this.view.coordsAtPos(v.from);
			if (at) Object.assign(input.style, {
				left: `${at.left}px`,
				top: `${at.bottom}px`
			});
			try {
				if (typeof input.showPicker === "function") input.showPicker();
				else input.click();
			} catch {
				input.click();
			}
		}
		pickerInput() {
			if (this.input) return this.input;
			const input = document.createElement("input");
			input.type = "color";
			input.className = "cm-moss-colour-input";
			input.tabIndex = -1;
			input.setAttribute("aria-hidden", "true");
			input.addEventListener("input", () => {
				const p = this.picking;
				if (!p || this.gesture.state === "dropped") return;
				this.preview(input.value);
				this.clearSettle();
				if (input.value.toLowerCase() !== p.hex) this.settle = setTimeout(() => this.commit(input.value), PICK_SETTLE_MS);
			});
			input.addEventListener("change", () => this.commit(input.value));
			this.view.dom.append(input);
			this.input = input;
			return input;
		}
		clearSettle() {
			if (this.settle) {
				clearTimeout(this.settle);
				this.settle = null;
			}
		}
		drop() {
			const p = this.picking;
			if (!p) return;
			this.clearSettle();
			this.paint(p.hex);
			if (this.input) this.input.value = p.hex;
			if (p.token) scrub(this.view, {
				at: p.from,
				value: null
			});
			this.gesture.to("dropped");
		}
		/** The inline swatch and the token widget's, which carry the value's start. */
		paint(hex) {
			if (!this.picking) return;
			this.view.contentDOM.querySelectorAll(`[data-from="${this.picking.from}"] .cm-moss-swatch-fill`).forEach((fill) => {
				fill.style.backgroundColor = hex;
			});
		}
		/** Recolour the open swatch while the picker moves, without touching the text. */
		preview(hex) {
			const p = this.picking;
			const picked = parseColour(hex);
			if (!p || !picked) return;
			this.paint(hex);
			this.gesture.to("moving");
			if (!p.token) return;
			scrub(this.view, {
				at: p.from,
				value: formatColour(p.colour, picked.rgb)
			});
		}
		commit(hex) {
			this.clearSettle();
			const p = this.picking;
			const picked = parseColour(hex);
			if (!p || !picked || this.gesture.state === "dropped") return;
			if (hex.toLowerCase() === p.hex) {
				if (this.gesture.state === "moving" && p.token) scrub(this.view, {
					at: p.from,
					value: null
				});
				this.gesture.to("idle");
				return;
			}
			this.gesture.to("idle");
			const insert = formatColour(p.colour, picked.rgb);
			write(this.view, p.from, p.to, insert);
			this.picking = {
				...p,
				to: p.from + insert.length,
				hex: hex.toLowerCase(),
				colour: parseColour(insert) ?? p.colour
			};
		}
		destroy() {
			this.clearSettle();
			this.gesture.to("idle");
			this.input?.remove();
		}
	}, {
		decorations: (v) => v.decorations,
		eventHandlers: { mousedown(e) {
			const swatch = e.target?.closest?.(".cm-moss-swatch");
			if (!(swatch instanceof HTMLElement) || e.button !== 0) return false;
			const from = Number(swatch.dataset.from);
			const value = this.values.find((v) => v.from === from);
			if (!value) return false;
			e.preventDefault();
			this.open(value);
			return true;
		} }
	});
	const valueAt = (state, from, to) => collect(state, from, to, resolverFor(definitions(state))).find((v) => v.from === from && v.to === to);
	const widgets = tokenWidgets({
		swatch: (state, from, to) => {
			const v = valueAt(state, from, to);
			return v ? {
				css: swatchCss(state, v),
				label: swatchLabel(strings, v)
			} : null;
		},
		pickColour: (view, from, to) => {
			const v = valueAt(view.state, from, to);
			if (v) view.plugin(plugin)?.open(v);
		},
		write,
		scrub,
		ruleColour: ruleColourAt,
		strings,
		tokenTable: options.tokenTable
	});
	const openAtCaret = (view) => {
		const instance = view.plugin(plugin);
		const value = colourValueAtCaret(view.state, view.state.selection.main.head, colours);
		if (!instance || !value) return focusTokenWidget(view);
		const onRule = !value.token && ruleColourAt(view.state, value.from);
		instance.open(value);
		return !onRule || focusTokenWidget(view);
	};
	return [
		plugin,
		widgets.extension,
		colourAidTheme,
		styleAidCommand.of(openAtCaret)
	];
}
/** The "act at the caret" command, for the host to bind to a key and a menu. */
const styleAidCommand = Facet.define({ combine: (values) => values[0] ?? null });
/** Open the picker for the colour at the caret, or else move into the token widget under its line; false when there is neither (so a keymap falls through). */
function openStyleAid(view) {
	return view.state.facet(styleAidCommand)?.(view) ?? false;
}
const colourAidTheme = EditorView.baseTheme({
	".cm-moss-swatch": {
		display: "inline-block",
		width: "0.8em",
		height: "0.8em",
		marginInlineEnd: "0.3em",
		verticalAlign: "-0.05em",
		borderRadius: "2px",
		cursor: "pointer",
		overflow: "hidden",
		background: "repeating-conic-gradient(#c8c8c8 0% 25%, #fff 0% 50%) 50% / 0.4em 0.4em",
		boxShadow: "0 0 0 1px color-mix(in srgb, currentColor 35%, transparent)"
	},
	".cm-moss-swatch-token": {
		cursor: "default",
		borderRadius: "50%"
	},
	".cm-moss-swatch-fill": {
		display: "block",
		width: "100%",
		height: "100%"
	},
	".cm-moss-contrast": {
		marginInlineStart: "0.4em",
		padding: "0 0.3em",
		borderRadius: "3px",
		fontSize: "0.8em",
		fontVariantNumeric: "tabular-nums"
	},
	"&light .cm-moss-contrast": {
		color: "#8a4b00",
		backgroundColor: "#fff1dc"
	},
	"&dark .cm-moss-contrast": {
		color: "#ffd28a",
		backgroundColor: "#4a3311"
	},
	".cm-moss-colour-input": {
		position: "fixed",
		width: "1px",
		height: "1px",
		opacity: "0",
		border: "0",
		padding: "0",
		pointerEvents: "none"
	}
});

//#endregion
export { PICK_SETTLE_MS, blockLineStarts, buildLinkDecorations, childrenNamed, collectColourValues, collectContrastMarks, collectShortcodeBlocks, colourValueAtCaret, criticmarkupExtension, dividesCellsAt, embedNodeAt, embedParts, extractImageTargets, extractLinkTargets, flattenBlocks, folderParamsFromEmbed, footnoteDecorations, footnoteExtension, footnoteIndex, footnoteJumpTarget, footnoteTheme, footnoteViewPluginForTest, imageNodeAtWidget, inShortcodeBody, isCellDividerLine, isEmbedNode, isLegacyDividerLine, legacyDividesCellsAt, linkClickableExtension, linkUnitOfEmbed, linkedEmbedOf, mossHighlight, mossHighlightExtension, nodeTouchesSelection, openStyleAid, ownDividerLines, parseFolderParams, parseMarks, parsePixelSize, shortcodeBlockExtension, shortcodeBlockField, shortcodeBlocksIn, shortcodeBodyRanges, shortcodeCaretRail, shortcodeDividers, shortcodeFences, shortcodePick, styleAid, styleAidCommand, topLevelLegacyDividerCount, widthFromPipe, withoutPixelSize };