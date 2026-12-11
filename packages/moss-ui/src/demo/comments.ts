/**
 * Comments on the sample site's home page, held in memory. Hide, Show and Spam act on them here
 * the way the app's moderation does before a publish: a hidden comment stays listed with Show,
 * and Spam blocks the hosts the comment links to, hiding every other comment that links there.
 */
import type { EngineResult, PageComment, PageComments, SpamOutcome } from '@symbiosis-lab/moss-ui';
import type { CommentModeration } from '../ui/host';

interface Canned {
  author: string;
  website: string | null;
  createdAt: string;
  text: string;
}

// Invented readers; the last of each list is the spam the docs' scene marks.
const EN: Canned[] = [
  { author: 'Ada Lindqvist', website: 'lindqvist.example.com', createdAt: '2026-11-28T08:12:00Z', text: 'Read "The Tyger" aloud to my class this morning. They asked for it twice.' },
  { author: 'June Okafor', website: null, createdAt: '2026-11-21T19:40:00Z', text: 'Thank you for keeping the plates beside the poems. The colours change how they read.' },
  { author: 'Best Watch Deals', website: 'watch-deals.example.net', createdAt: '2026-11-19T03:05:00Z', text: 'Great post!! Replica watches at 90% off, only at watch-deals.example.net' },
];
const ZH_HANT: Canned[] = [
  { author: '林曉雯', website: 'xiaowen.example.com', createdAt: '2026-11-28T08:12:00Z', text: '今天帶學生看了〈個山小像〉，他們問了好多關於題跋的事。' },
  { author: '周明', website: null, createdAt: '2026-11-21T19:40:00Z', text: '謝謝把每一則題跋都抄了下來，對照著看清楚多了。' },
  { author: '名錶特價', website: 'watch-deals.example.net', createdAt: '2026-11-19T03:05:00Z', text: '好文！！名錶一折起，請上 watch-deals.example.net' },
];
const ZH_HANS: Canned[] = [
  { author: '林晓雯', website: 'xiaowen.example.com', createdAt: '2026-11-28T08:12:00Z', text: '今天带学生看了〈个山小像〉，他们问了好多关于题跋的事。' },
  { author: '周明', website: null, createdAt: '2026-11-21T19:40:00Z', text: '谢谢把每一则题跋都抄了下来，对照着看清楚多了。' },
  { author: '名表特价', website: 'watch-deals.example.net', createdAt: '2026-11-19T03:05:00Z', text: '好文！！名表一折起，请上 watch-deals.example.net' },
];
const CANNED: Record<string, Canned[]> = { 'zh-hant': ZH_HANT, 'zh-hans': ZH_HANS };

const SOURCE = 'comments';
const ok = <T>(data: T): EngineResult<T> => ({ status: 'ok', data });

export interface DemoComments {
  /** The comments of the page at `path`, newest first. */
  on(path: string): PageComments;
  moderation: CommentModeration;
}

/** Comments for the page at `page`, in `lang`. */
export function demoComments(page: string, lang: string): DemoComments {
  const canned = CANNED[lang] ?? EN;
  const own = new Set<string>();
  const blocked = new Set<string>();
  const ids = canned.map((_, i) => String(i + 1));
  const hostsOf = (i: number): string[] => (canned[i].website ? [canned[i].website!] : []);
  const isHidden = (i: number): boolean => own.has(ids[i]) || hostsOf(i).some((h) => blocked.has(h));
  const index = (id: string): number => ids.indexOf(id);

  const comment = (c: Canned, i: number): PageComment => ({
    source: SOURCE, id: ids[i], author: c.author, website: c.website, createdAt: c.createdAt, text: c.text,
    hidden: isHidden(i), directlyHidden: isHidden(i),
  });

  return {
    on: (path) => ({ comments: path === page ? canned.map(comment) : [] }),
    moderation: {
      hide: async (_folder, _source, id) => (own.add(id), ok(null)),
      unhide: async (_folder, _source, id) => {
        own.delete(id);
        for (const h of hostsOf(index(id))) blocked.delete(h);
        return ok(null);
      },
      spam: async (_folder, _source, id) => {
        const before = canned.map((_, i) => isHidden(i));
        const hosts = hostsOf(index(id)).filter((h) => !blocked.has(h));
        own.add(id);
        for (const h of hosts) blocked.add(h);
        const hidden = canned.flatMap((_, i) => (!before[i] && isHidden(i) ? [[SOURCE, ids[i]] as [string, string]] : []));
        return ok<SpamOutcome>({ hidden, blocked: hosts, notBlocked: [], alsoHidden: hidden.length - 1 });
      },
      undoSpam: async (_folder, outcome) => {
        for (const [, id] of outcome.hidden) own.delete(id);
        for (const h of outcome.blocked) blocked.delete(h);
        return ok(null);
      },
    },
  };
}
