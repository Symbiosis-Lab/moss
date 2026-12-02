//! Where each line of a page's markdown was written.
//!
//! Between the author's file and the parser the text is rewritten by passes
//! that change its line count: a transcluded note is spliced in, a typed embed
//! becomes HTML, CriticMarkup and `%%` comments are removed. A [`LineMap`]
//! travels beside the text, one [`Origin`] per line, so a block can name the
//! file and the editor line it was written in. Every site build carries one, a
//! publish build included: its source attributes are stripped when the site
//! ships. `None` is for text nobody clicks through: `moss expand` and the
//! Obsidian bundle.

use crate::frontmatter;

/// The file and editor line a line of text was written in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Origin {
    /// Index into [`LineMap::files`]; 0 is the page itself.
    pub file: u32,
    /// The line the editor shows for it in its own file (0 for a frontmatter line, which the editor does not hold).
    pub line: u32,
    /// For a line written in another file: the page's line of the embed that brought it in.
    pub host: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineMap {
    /// Site-relative paths of the other files lines came from; index 0 is the page and is empty.
    files: Vec<String>,
    lines: Vec<Origin>,
}

/// Lines of `content` the editor's buffer does not hold: it loads the body of
/// [`frontmatter::parse`], which strips a `---` block and nothing else.
fn editor_stripped_lines(content: &str) -> usize {
    let normalized = content.replace("\r\n", "\n");
    normalized.lines().count().saturating_sub(frontmatter::parse(&normalized).body.lines().count())
}

impl LineMap {
    /// The map of a file read as written: line `n` of the file is the editor's
    /// line `n` less what the editor strips. `file` is `None` for the page itself.
    /// The one definition of "the editor's line" for a page and for a note
    /// spliced into it.
    pub fn seed(raw: &str, file: Option<&str>) -> Self {
        let strip = editor_stripped_lines(raw);
        let mut map = LineMap { files: vec![String::new()], lines: Vec::new() };
        let file = file.map_or(0, |name| map.intern(name));
        map.lines = (1..=raw.lines().count())
            .map(|n| Origin { file, line: n.saturating_sub(strip) as u32, host: 0 })
            .collect();
        map
    }

    /// `count` lines numbered from `first` in the page's own file.
    pub fn page_from(first: usize, count: usize) -> Self {
        let lines = (first..first + count).map(|n| Origin { file: 0, line: n as u32, host: 0 }).collect();
        LineMap { files: vec![String::new()], lines }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The origin of 0-based line `index`; past the end, that of the last line.
    pub fn get(&self, index: usize) -> Option<Origin> {
        self.lines.get(index).or(self.lines.last()).copied()
    }

    /// The file's site-relative path, or `None` for the page itself.
    pub fn file(&self, id: u32) -> Option<&str> {
        self.files.get(id as usize).map(String::as_str).filter(|name| !name.is_empty())
    }

    /// Paths of the other files, in id order, for a document to carry.
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// Keep only the first `n` lines.
    pub fn truncate(&mut self, n: usize) {
        self.lines.truncate(n);
    }

    /// Append every line of `other`, whose files are added to this map's.
    pub fn extend(&mut self, other: &LineMap) {
        for index in 0..other.lines.len() {
            let o = other.lines[index];
            let file = match other.file(o.file) {
                Some(name) => self.intern(name),
                None => 0,
            };
            self.lines.push(Origin { file, ..o });
        }
    }

    /// The same map without its first `n` lines.
    pub fn skip(mut self, n: usize) -> Self {
        self.lines.drain(..n.min(self.lines.len()));
        self
    }

    /// `count` lines carrying the origin of the first line, ahead of the rest.
    pub fn prepend(mut self, count: usize) -> Self {
        let first = self.lines.first().copied().unwrap_or_default();
        self.lines.splice(0..0, std::iter::repeat(first).take(count));
        self
    }

    /// The map of a rewritten text: output line `k` comes from this map's line `sources[k]`.
    pub fn through(&self, sources: &[usize]) -> Self {
        let last = self.lines.len().saturating_sub(1);
        LineMap {
            files: self.files.clone(),
            lines: sources.iter().map(|&i| self.lines.get(i.min(last)).copied().unwrap_or_default()).collect(),
        }
    }

    /// An empty map that knows this map's files.
    pub fn empty_like(&self) -> Self {
        LineMap { files: self.files.clone(), lines: Vec::new() }
    }

    pub fn push(&mut self, origin: Origin) {
        self.lines.push(origin);
    }

    /// The index of `name`, added when new.
    pub fn intern(&mut self, name: &str) -> u32 {
        match self.files.iter().position(|f| f == name) {
            Some(i) => i as u32,
            None => {
                self.files.push(name.to_string());
                (self.files.len() - 1) as u32
            }
        }
    }

    /// Append line `index` of `other`, a spliced note's map, as written in
    /// `other`'s file but brought in at page line `host`.
    pub fn push_spliced(&mut self, other: &LineMap, index: usize, host: u32) {
        let Some(o) = other.get(index) else { return };
        let file = match other.file(o.file) {
            Some(name) => self.intern(name),
            None => 0,
        };
        self.lines.push(Origin { file, line: o.line, host });
    }

    /// Lines `range` as the rendering of `file`, brought in at the page line of the embed each stood on.
    pub fn relabel(&mut self, range: std::ops::Range<usize>, file: &str) {
        let id = self.intern(file);
        for origin in self.lines.get_mut(range).unwrap_or_default() {
            *origin = Origin { file: id, line: 1, host: Self::host_of(*origin) };
        }
    }

    /// The page line an embed written at `marker` stands for: its own line on
    /// the page, else the page line of the embed it was itself brought in by.
    pub fn host_of(marker: Origin) -> u32 {
        if marker.file == 0 { marker.line } else { marker.host }
    }
}

/// A [`LineMap`] read from line `skip` on: the map of a fragment that starts
/// `skip` lines into the text the map describes.
#[derive(Debug, Clone, Copy)]
pub struct SourceLines<'a> {
    pub map: &'a LineMap,
    pub skip: usize,
}

impl SourceLines<'_> {
    /// The origin of the fragment's 1-based line `line`.
    pub fn origin(&self, line: usize) -> Option<Origin> {
        self.map.get(self.skip + line.saturating_sub(1))
    }

    pub fn from_line(self, lines: usize) -> Self {
        SourceLines { skip: self.skip + lines, ..self }
    }
}

/// The line of each byte offset in a parsed text, by binary search over its
/// newlines.
pub(crate) struct LineLookup<'a> {
    /// Byte offset of every `\n`, ascending.
    newline_offsets: Vec<usize>,
    /// Where each authored line was written; `None` numbers them from 1.
    pub(crate) lines: Option<SourceLines<'a>>,
    /// Source lines (0-based, ascending) the extractor inserted; a line number
    /// counts only the lines up to it that the author wrote, so an inserted
    /// line (an accordion's end marker) takes the authored line before it.
    inserted_lines: Vec<usize>,
}

impl<'a> LineLookup<'a> {
    pub(crate) fn build(source: &str, lines: Option<SourceLines<'a>>, inserted_lines: Vec<usize>) -> Self {
        let newline_offsets = source.match_indices('\n').map(|(at, _)| at).collect();
        LineLookup { newline_offsets, lines, inserted_lines }
    }

    /// Where the line containing `byte_offset` was written. A newline belongs
    /// to the line it ends; an offset past the end is on the last line.
    pub(crate) fn origin_at(&self, byte_offset: usize) -> Origin {
        let body_line = self.newline_offsets.partition_point(|&at| at < byte_offset) + 1;
        let authored = body_line - self.inserted_lines.partition_point(|&line| line < body_line);
        self.lines
            .and_then(|lines| lines.origin(authored))
            .unwrap_or(Origin { line: authored as u32, ..Origin::default() })
    }

    pub(crate) fn line_at(&self, byte_offset: usize) -> usize {
        self.origin_at(byte_offset).line as usize
    }
}

/// Text under construction whose lines each remember the input line they
/// came from, when tracking.
pub struct Rebuilt {
    pub text: String,
    sources: Option<Vec<usize>>,
}

impl Rebuilt {
    pub fn new(capacity: usize, track: bool) -> Self {
        Rebuilt { text: String::with_capacity(capacity), sources: track.then(Vec::new) }
    }

    /// Copied text whose first character stood on input line `from`; each newline in it advances that line.
    pub fn push(&mut self, s: &str, from: usize) {
        self.push_capped(s, from, usize::MAX);
    }

    /// Text standing in for input that spanned `span_lines` lines from `from`.
    pub fn push_replacement(&mut self, s: &str, from: usize, span_lines: usize) {
        self.push_capped(s, from, span_lines.saturating_sub(1));
    }

    fn push_capped(&mut self, s: &str, from: usize, cap: usize) {
        if let Some(sources) = &mut self.sources {
            let mut at_start = self.text.is_empty() || self.text.ends_with('\n');
            for (k, piece) in s.split_inclusive('\n').enumerate() {
                if at_start {
                    sources.push(from + k.min(cap));
                }
                at_start = piece.ends_with('\n');
            }
        }
        self.text.push_str(s);
    }

    pub fn tracking(&self) -> bool {
        self.sources.is_some()
    }

    /// Lines begun so far (0 when not tracking).
    pub fn lines_written(&self) -> usize {
        self.sources.as_ref().map_or(0, Vec::len)
    }

    /// Whether `s`, pushed now, would begin on a line of its own.
    pub fn starts_line(&self, s: &str) -> bool {
        !s.is_empty() && (self.text.is_empty() || self.text.ends_with('\n'))
    }

    /// The text, and for each of its lines the input line it came from.
    pub fn finish(self) -> (String, Option<Vec<usize>>) {
        (self.text, self.sources)
    }
}

/// Lines of `s` that end in a newline, or 0 when `track` is off.
pub fn newlines(s: &str, track: bool) -> usize {
    if track { s.matches('\n').count() } else { 0 }
}

#[cfg(test)]
#[path = "line_map_tests.rs"]
mod tests;
