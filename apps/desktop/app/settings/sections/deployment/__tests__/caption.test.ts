import { describe, it, expect } from 'vitest';
import { computeDomainCaption, domainRowText, publishedStatus, relativeTime } from '../caption';

const now = new Date('2026-04-19T12:00:00Z');
const sixHoursAgo = new Date(now.getTime() - 6 * 60 * 60 * 1000).toISOString();

describe('publishedStatus', () => {
  const dep = (deployed_at: string | null) => ({ has_deployment: true, deployed_at });
  const ago = (ms: number) => new Date(now.getTime() - ms).toISOString();

  it('says nothing for a site never published', () => {
    expect(publishedStatus({ has_deployment: false, deployed_at: null }, 'idle', now)).toBeNull();
    expect(publishedStatus(null, 'idle', now)).toBeNull();
  });

  it('reads "Updated {ago}" from just now to days', () => {
    expect(publishedStatus(dep(ago(10_000)), 'idle', now)?.text).toBe('Updated just now');
    expect(publishedStatus(dep(ago(5 * 60_000)), 'idle', now)?.text).toBe('Updated 5 minutes ago');
    expect(publishedStatus(dep(sixHoursAgo), 'idle', now)?.text).toBe('Updated 6 hours ago');
    expect(publishedStatus(dep(ago(3 * 86_400_000)), 'idle', now)?.text).toBe('Updated 3 days ago');
  });

  it('gives a date from thirty days on, with the year once it differs', () => {
    expect(publishedStatus(dep('2026-02-10T12:00:00Z'), 'idle', now)?.text).toBe('Updated Feb 10');
    expect(publishedStatus(dep('2025-11-02T12:00:00Z'), 'idle', now)?.text).toBe('Updated Nov 2, 2025');
  });

  it('reads "Publishing…" while a publish runs, even before the first one lands', () => {
    expect(publishedStatus(dep(sixHoursAgo), 'running', now)).toEqual({ text: 'Publishing…' });
    expect(publishedStatus(null, 'running', now)).toEqual({ text: 'Publishing…' });
  });

  it('keeps the last good time beside a failed publish', () => {
    expect(publishedStatus(dep(sixHoursAgo), 'failed', now)).toEqual({ text: 'Updated 6 hours ago', warn: 'Publish failed' });
    expect(publishedStatus(null, 'failed', now)).toEqual({ text: '', warn: 'Publish failed' });
  });

  it('drops the time when none is on record', () => {
    expect(publishedStatus(dep(null), 'idle', now)).toBeNull();
    expect(publishedStatus(dep('not a date'), 'idle', now)).toBeNull();
  });
});

describe('relativeTime long style', () => {
  it('pluralizes: 1 minute / 5 minutes / 1 day / 3 days', () => {
    const at = (ms: number) => new Date(now.getTime() - ms);
    expect(relativeTime(at(60_000), now, 'long')).toBe('1 minute ago');
    expect(relativeTime(at(5 * 60_000), now, 'long')).toBe('5 minutes ago');
    expect(relativeTime(at(24 * 3600_000), now, 'long')).toBe('1 day ago');
    expect(relativeTime(at(3 * 24 * 3600_000), now, 'long')).toBe('3 days ago');
  });

  it('short style is unchanged', () => {
    expect(relativeTime(new Date(now.getTime() - 5 * 60_000), now)).toBe('5m ago');
  });
});

describe('computeDomainCaption', () => {
  it('hidden when no deployment', () => {
    expect(computeDomainCaption({ host: null }, null, null, now)).toEqual({ text: '' });
  });

  it('hidden with a custom domain but no deployment', () => {
    expect(computeDomainCaption({ host: 'example.com' }, null, null, now)).toEqual({ text: '' });
  });
});

describe('domainRowText', () => {
  const dep = { has_deployment: true, url: 'https://foo.mosspub.com/', deployed_at: sixHoursAgo };

  it('without a custom domain, the caption names the published address and its status', () => {
    const row = domainRowText({ host: null }, dep, null, publishedStatus(dep, 'idle', now));
    expect(row.status).toBeNull();
    expect(row.caption.text).toBe('foo.mosspub.com · Updated 6 hours ago');
    expect(row.caption.hostLink).toEqual({ href: 'https://foo.mosspub.com', label: 'foo.mosspub.com' });
  });

  it('without a custom domain, a failed publish is the warn tail', () => {
    const row = domainRowText({ host: null }, dep, null, publishedStatus(dep, 'failed', now));
    expect(row.caption).toMatchObject({ text: 'foo.mosspub.com · Updated 6 hours ago · Publish failed', warnTail: 'Publish failed' });
  });

  it('a first publish running shows only "Publishing…"', () => {
    const row = domainRowText({ host: null }, null, null, publishedStatus(null, 'running', now));
    expect(row.caption).toEqual({ text: 'Publishing…' });
  });

  it('with a custom domain the status follows the state word and stays out of the caption', () => {
    const published = publishedStatus(dep, 'idle', now);
    const row = domainRowText({ host: 'example.com' }, dep, { cert_ok: true, first_configured_at: null }, published);
    expect(row.status).toEqual(published);
    expect(row.caption.text).toBe('Also redirects from foo.mosspub.com');
  });
});

describe('computeDomainCaption, custom domain', () => {
  it('custom domain + cert_ok renders "Also redirects from <subdomain>"', () => {
    const dep = { has_deployment: true, url: 'https://foo.mosspub.com/', deployed_at: sixHoursAgo };
    const result = computeDomainCaption(
      { host: 'mosspub.com' },
      dep,
      { cert_ok: true, first_configured_at: null },
      now,
    );
    expect(result.text).toBe('Also redirects from foo.mosspub.com');
    expect(result.hostLink?.href).toBe('https://foo.mosspub.com');
  });

  it('custom domain + cert_ok is empty when subdomain equals cfg.host (self-referential guard)', () => {
    // Regression: Rust get_deployment_status once overrode
    // DeploymentStatus.url with the custom domain URL when DNS was configured;
    // the caption must not render a self-referential redirect line.
    const dep = { has_deployment: true, url: 'https://blakesnotebook.example/', deployed_at: sixHoursAgo };
    const result = computeDomainCaption(
      { host: 'blakesnotebook.example' },
      dep,
      { cert_ok: true, first_configured_at: null },
      now,
    );
    expect(result.text).toBe('');
    expect(result.hostLink).toBeUndefined();
  });

  it('custom domain + cert_ok is empty when subdomain is missing', () => {
    const dep = { has_deployment: true, url: null, deployed_at: sixHoursAgo };
    const result = computeDomainCaption(
      { host: 'blakesnotebook.example' },
      dep,
      { cert_ok: true, first_configured_at: null },
      now,
    );
    expect(result.text).toBe('');
  });

  it('waiting for DNS (<24h) shows "Still serving at <subdomain> · Waiting for DNS"', () => {
    const dep = { has_deployment: true, url: 'https://foo.mosspub.com/', deployed_at: sixHoursAgo };
    const twelveHoursAgoSeconds = Math.floor((now.getTime() - 12 * 60 * 60 * 1000) / 1000);
    const result = computeDomainCaption(
      { host: 'mosspub.com' },
      dep,
      { cert_ok: false, first_configured_at: twelveHoursAgoSeconds },
      now,
    );
    expect(result.text).toBe('Still serving at foo.mosspub.com · Waiting for DNS');
    expect(result.warnTail).toBe('Waiting for DNS');
  });

  it('not reaching moss (>24h) shows "Serving at <subdomain> · Custom domain not reaching moss"', () => {
    const dep = { has_deployment: true, url: 'https://foo.mosspub.com/', deployed_at: sixHoursAgo };
    const twoDaysAgoSeconds = Math.floor((now.getTime() - 48 * 60 * 60 * 1000) / 1000);
    const result = computeDomainCaption(
      { host: 'mosspub.com' },
      dep,
      { cert_ok: false, first_configured_at: twoDaysAgoSeconds },
      now,
    );
    expect(result.text).toBe('Serving at foo.mosspub.com · Custom domain not reaching moss');
    expect(result.warnTail).toBe('Custom domain not reaching moss');
  });

  it('warn fragment renders alone when there is no distinct subdomain', () => {
    const dep = { has_deployment: true, url: null, deployed_at: sixHoursAgo };
    const twoDaysAgoSeconds = Math.floor((now.getTime() - 48 * 60 * 60 * 1000) / 1000);
    const result = computeDomainCaption(
      { host: 'blakesnotebook.example' },
      dep,
      { cert_ok: false, first_configured_at: twoDaysAgoSeconds },
      now,
    );
    expect(result.text).toBe('Custom domain not reaching moss');
    expect(result.warnTail).toBe('Custom domain not reaching moss');
  });

  // The apex points at the server and www CNAMEs to the CDN host; the server's
  // own check, which asks for an address, disagrees with the page answering.
  it('a domain the desktop saw reach the site is not "not reaching", whatever the server says', () => {
    const dep = { has_deployment: true, url: 'https://blake.mosspub.page/', deployed_at: sixHoursAgo };
    const twoDaysAgoSeconds = Math.floor((now.getTime() - 48 * 60 * 60 * 1000) / 1000);
    const held = computeDomainCaption(
      { host: 'blakesnotebook.example', reached: true }, dep,
      { cert_ok: false, first_configured_at: twoDaysAgoSeconds }, now,
    );
    expect(held.warnTail).toBeUndefined();
    expect(held.text).toBe('Also redirects from blake.mosspub.page');
    // Without the server's status there is no word on the redirect either.
    const unknown = computeDomainCaption({ host: 'blakesnotebook.example', reached: true }, dep, null, now);
    expect(unknown).toEqual({ text: '' });
  });

  it('no server status yet is no evidence the domain fails', () => {
    const dep = { has_deployment: true, url: 'https://blake.mosspub.page/', deployed_at: sixHoursAgo };
    const result = computeDomainCaption({ host: 'blakesnotebook.example' }, dep, null, now);
    expect(result.warnTail).toBeUndefined();
    expect(result.text).toBe('');
  });
});
