import { describe, it, expect, vi } from 'vitest';
import { mountImportDoor, importAddress, importDropSource, type ImportDoorDeps } from '../import-door';

const flush = async () => { await new Promise((resolve) => setTimeout(resolve, 0)); };
function setup() {
  document.body.innerHTML = '<div id="import"></div>';
  let available = true;
  const deps: ImportDoorDeps = {
    available: () => available,
    exclusive: async (action) => action(),
    inspect: vi.fn(async () => ({ kind: 'ghost' as const, host: 'writer.example', title: null, admin: 'https://writer.example/ghost/', local: false })),
    pickTarget: vi.fn(async () => '/Sites/Writer'),
    pickFile: vi.fn(async () => '/Users/me/Downloads/blog.WordPress.2026-12-01.xml'),
    start: vi.fn(async () => {}),
  };
  const host = document.querySelector<HTMLElement>('#import')!;
  const door = mountImportDoor(host, deps);
  const submit = () => host.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
  const cancel = () => host.querySelector<HTMLButtonElement>('.launcher__actions button[type=button]')!.click();
  return { host, door, deps, submit, cancel, unavailable: () => { available = false; } };
}

describe('the launcher import door', () => {
  it('shows the host before consent and goes straight to the folder on Continue', async () => {
    const { host, door, deps, submit } = setup();
    door.offer('https://writer.example/');
    expect(host.querySelector('p')!.textContent).toBe('writer.example');
    expect(deps.inspect).not.toHaveBeenCalled();
    expect(deps.start).not.toHaveBeenCalled();
    submit(); await flush();
    expect(deps.inspect).toHaveBeenCalledExactlyOnceWith('https://writer.example/', true);
    expect(host.textContent).toContain('writer.example · Ghost');
    expect(deps.pickTarget).toHaveBeenCalledTimes(1);
    expect(deps.start).toHaveBeenCalledExactlyOnceWith('https://writer.example/', true, '/Sites/Writer',
      { kind: 'ghost', host: 'writer.example', title: null, admin: 'https://writer.example/ghost/', local: false }, expect.any(Function));
    expect(host.textContent).not.toContain('sign in at');
    expect(door.isOpen).toBe(false);
  });

  it('continues directly on a pasted local Ghost address including its port', async () => {
    const { door, deps, submit } = setup();
    const from = 'http://192.168.1.5:23929/';
    vi.mocked(deps.inspect).mockResolvedValue({ kind: 'ghost', host: '192.168.1.5', title: null, admin: from + 'ghost/', local: true });
    door.offer(from); submit(); await flush();
    expect(deps.start).toHaveBeenCalledOnce();
  });

  it.each(['http://writer.example/ghost/', 'https://writer.example:8443/ghost/', 'https://other.example/ghost/'])('pauses for a different sign-in origin %s', async admin => {
    const { host, door, deps, submit } = setup();
    vi.mocked(deps.inspect).mockResolvedValue({ kind: 'ghost', host: 'writer.example', title: null, admin, local: false });
    door.offer('https://writer.example/'); submit(); await flush();
    expect(deps.pickTarget).not.toHaveBeenCalled();
    expect(host.querySelector('p')!.textContent).toContain('sign in at ' + new URL(admin).origin);
    submit(); await flush();
    expect(deps.start).toHaveBeenCalledOnce();
  });

  it('still asks before opening the picker for an address supplied by another app', async () => {
    const { door, deps, submit } = setup();
    door.offer('https://writer.example/', false, true); submit(); await flush();
    expect(deps.pickTarget).not.toHaveBeenCalled();
  });

  it('rejects credentials and non-web schemes before recognition', async () => {
    const { door, deps, submit } = setup();
    for (const value of ['https://person:secret@writer.example', 'file:///tmp/export.zip', 'javascript:alert(1)']) {
      door.offer(value); submit(); await flush();
    }
    expect(deps.inspect).not.toHaveBeenCalled();
    expect(deps.pickTarget).not.toHaveBeenCalled();
    expect(() => importAddress('https://person@writer.example')).toThrow();
  });

  it('drops a recognition result after cancel or editing the source', async () => {
    const { host, door, deps, submit, cancel } = setup();
    let resolve!: (value: Awaited<ReturnType<ImportDoorDeps['inspect']>>) => void;
    vi.mocked(deps.inspect).mockReturnValue(new Promise((done) => { resolve = done; }));
    door.offer('https://writer.example'); submit(); cancel();
    resolve({ kind: 'ghost', host: 'stale.example', title: null, admin: null, local: false }); await flush();
    expect(door.isOpen).toBe(false);
    door.offer('https://second.example'); submit();
    const input = host.querySelector('input')!;
    input.value = 'https://third.example'; input.dispatchEvent(new Event('input'));
    resolve({ kind: 'ghost', host: 'stale.example', title: null, admin: null, local: false }); await flush();
    expect(host.textContent).not.toContain('Bring it in');
    expect(deps.start).not.toHaveBeenCalled();
  });

  it('keeps the folder picker and imports behind exclusion and honours picker cancellation', async () => {
    const { door, deps, submit, unavailable } = setup();
    door.offer('https://writer.example');
    vi.mocked(deps.pickTarget).mockResolvedValue(null);
    submit(); await flush();
    expect(deps.start).not.toHaveBeenCalled();
    unavailable(); submit(); await flush();
    expect(deps.pickTarget).toHaveBeenCalledTimes(1);
  });

  it('takes a pasted host but not a pasted word', () => {
    expect(importAddress('writer.example').href).toBe('https://writer.example/');
    expect(() => importAddress('hello')).toThrow();
  });

  it('names the host Ghost signs in at when it is not the site', async () => {
    const { host, door, deps, submit } = setup();
    vi.mocked(deps.inspect).mockResolvedValue({ kind: 'ghost', host: 'writer.example', title: null, admin: 'https://writer.ghost.io/ghost/', local: false });
    door.offer('https://writer.example/'); submit(); await flush();
    expect(host.querySelector('p')!.textContent).toBe('writer.example · Ghost · sign in at https://writer.ghost.io');
  });

  it('shows both origins when only the homepage redirects', async () => {
    const { host, door, deps, submit } = setup();
    vi.mocked(deps.inspect).mockResolvedValue({ kind: 'ghost', host: 'blog.example', title: null, admin: 'https://writer.example/ghost/', local: false });
    door.offer('https://writer.example/'); submit(); await flush();
    expect(deps.pickTarget).not.toHaveBeenCalled();
    expect(host.querySelector('p')!.textContent).toBe('blog.example · Ghost · sign in at https://writer.example');
  });

  it("says when the site is on the person's own network", async () => {
    const { host, door, deps, submit } = setup();
    vi.mocked(deps.inspect).mockResolvedValue({ kind: 'site', host: '192.168.1.5', title: null, admin: null, local: true });
    door.offer('http://192.168.1.5/'); submit(); await flush();
    expect(host.querySelector('p')!.textContent).toBe('192.168.1.5 · Website · on your network');
  });

  it("treats a link's address as the person's own only once they edit it", async () => {
    const { host, door, deps, submit } = setup();
    door.offer('http://192.168.1.5/', false, true); submit(); await flush();
    expect(deps.inspect).toHaveBeenLastCalledWith('http://192.168.1.5/', false);
    submit(); await flush();
    expect(deps.start).toHaveBeenLastCalledWith('http://192.168.1.5/', false, '/Sites/Writer', expect.anything(), expect.any(Function));
    door.offer('http://192.168.1.5/', false, true);
    const input = host.querySelector('input')!;
    input.value = 'http://192.168.1.5/'; input.dispatchEvent(new Event('input'));
    submit(); await flush();
    expect(deps.inspect).toHaveBeenLastCalledWith('http://192.168.1.5/', true);
  });

  it('refuses an export it cannot import at Continue, before the save panel', async () => {
    const { host, door, deps, submit } = setup();
    vi.mocked(deps.inspect).mockRejectedValue('This version cannot import a local export yet. Import the public website instead.');
    door.offer('/tmp/site.zip', true); submit(); await flush();
    expect(host.querySelector('p')!.textContent).toContain('cannot import a local export');
    submit(); await flush();
    expect(deps.pickTarget).not.toHaveBeenCalled();
    expect(deps.start).not.toHaveBeenCalled();
  });

  it('asks about waiting readers and answers with Discard or Public site only', async () => {
    for (const [press, choice] of [['submit', 'discard'], ['cancel', 'public']] as const) {
      const { host, door, deps, submit, cancel } = setup();
      let answered: unknown;
      vi.mocked(deps.start).mockImplementation(async (_source, _typed, _path, _found, waiting) => { answered = await waiting(12); });
      door.offer('https://writer.example/'); submit(); await flush();
      expect(host.querySelector('p')!.textContent).toBe('12 readers from your last import are waiting');
      const [primary, secondary] = host.querySelectorAll('.launcher__actions button');
      expect(host.querySelector<HTMLButtonElement>('.launcher__choose-file')!.hidden).toBe(true);
      expect([primary.textContent, secondary.textContent]).toEqual(['Discard', 'Public site only']);
      if (press === 'submit') submit(); else cancel();
      await flush();
      expect(answered).toBe(choice);
      expect(door.isOpen).toBe(false);
    }
  });

  it('takes a WordPress export dropped on the window, not only a zip', () => {
    expect(importDropSource(['/Users/me/Downloads/blog.WordPress.2026-12-01.xml'])).toBe('/Users/me/Downloads/blog.WordPress.2026-12-01.xml');
  });

  it('Choose file… picks an export and shows it in the field, so dropping is not the only way', async () => {
    const { host, door, deps, submit } = setup();
    door.offer();
    const choose = host.querySelector<HTMLButtonElement>('.launcher__choose-file')!;
    expect(choose.textContent).toBe('Choose file…');
    choose.click(); await flush();
    expect(host.querySelector('input')!.value).toBe('/Users/me/Downloads/blog.WordPress.2026-12-01.xml');
    expect(host.querySelector('p')!.textContent).toBe('blog.WordPress.2026-12-01.xml');
    submit(); await flush();
    expect(deps.inspect).toHaveBeenCalledExactlyOnceWith('/Users/me/Downloads/blog.WordPress.2026-12-01.xml', true);
  });

  it('offers dropped exports without claiming their kind from the filename', async () => {
    expect(importDropSource(['/tmp/site.zip'])).toBe('/tmp/site.zip');
    expect(importDropSource(['/tmp/site.zip', '/tmp/other.zip'])).toBeNull();
    const { door, deps, submit, host } = setup();
    door.offer('/tmp/site.zip', true);
    expect(deps.inspect).not.toHaveBeenCalled();
    expect(host.textContent).not.toContain('Ghost');
    submit(); await flush();
    expect(deps.inspect).toHaveBeenCalledWith('/tmp/site.zip', true);
  });
});
