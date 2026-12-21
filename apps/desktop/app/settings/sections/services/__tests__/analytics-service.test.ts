import { describe, it, expect, vi } from 'vitest';
import { mountAnalyticsService, type AnalyticsServiceDeps } from '../analytics-service';

const CLOUDFLARE = { id: 'cloudflare', name: 'Cloudflare', needs: 'Account Analytics: Read' };
const settle = () => new Promise<void>((r) => setTimeout(r, 0));

function deps(over: Partial<AnalyticsServiceDeps> = {}): AnalyticsServiceDeps {
  return {
    plugins: async () => [CLOUDFLARE],
    connected: async () => null,
    connect: vi.fn(async () => ({ refused: null })),
    ...over,
  };
}

async function mounted(d: AnalyticsServiceDeps): Promise<HTMLElement> {
  const host = document.createElement('div');
  await mountAnalyticsService((row) => host.append(row), d);
  return host;
}

describe('the Analytics row plugin line', () => {
  it('draws nothing when no analytics plugin is installed', async () => {
    const row = await mounted(deps({ plugins: async () => [] }));
    expect(row.childElementCount).toBe(0);
  });

  it('names the plugin the site is connected to, with no key field', async () => {
    const row = await mounted(deps({ connected: async () => 'cloudflare' }));
    expect(row.textContent).toContain('Counted by Cloudflare');
    expect(row.querySelector('input')).toBeNull();
  });

  it('takes a new key on a connected site, as when the old one was revoked', async () => {
    const d = deps({ connected: async () => 'cloudflare' });
    const row = await mounted(d);
    row.querySelector('button')!.click();
    row.querySelector('input')!.value = 'cfut_new';
    row.querySelector<HTMLButtonElement>('button.moss-btn')!.click();
    await settle();
    expect(d.connect).toHaveBeenCalledWith('cloudflare', 'cfut_new');
    expect(row.textContent).toContain('Counted by Cloudflare');
  });

  it('connects with the pasted key, then names the plugin', async () => {
    const d = deps();
    const row = await mounted(d);
    row.querySelector('input')!.value = '  cfut_key  ';
    row.querySelector('button')!.click();
    await settle();
    expect(d.connect).toHaveBeenCalledWith('cloudflare', 'cfut_key');
    expect(row.textContent).toContain('Counted by Cloudflare');
  });

  it('says why a key was refused, with the shape a key has', async () => {
    const row = await mounted(deps({ connect: async () => ({ refused: { kind: 'wrong_key', shape: '40 characters' } }) }));
    row.querySelector('button')!.click();
    await settle();
    expect(row.querySelector('[role="status"]')!.textContent).toContain('40 characters');
    expect(row.textContent).not.toContain('Counted by');
  });
});
