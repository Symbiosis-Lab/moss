/** The test display's X windows, driven as a person or the window manager would. */
import { execFileSync } from 'node:child_process';

export const xdotool = (...args: string[]) => execFileSync('xdotool', args, { encoding: 'utf8', timeout: 10_000 });

/** X windows on the test display that are mapped, by id. */
export function visibleWindows(): string[] {
  try {
    return xdotool('search', '--onlyvisible', '--name', '').split('\n').filter(Boolean);
  } catch { return []; }
}

/** A window's surface size, in X pixels. */
function geometry(id: string): { width: number; height: number } {
  const [, width, height] = xdotool('getwindowgeometry', id).match(/Geometry: (\d+)x(\d+)/)!.map(Number);
  return { width, height };
}

/** A window's content height, in X pixels: its surface less GTK's client-side shadow. */
export function contentHeight(id: string): number {
  const { height } = geometry(id);
  const extents = execFileSync('xprop', ['-id', id, '_GTK_FRAME_EXTENTS'], { encoding: 'utf8' }).match(/= (\d+), (\d+), (\d+), (\d+)/);
  return extents ? height - Number(extents[3]) - Number(extents[4]) : height;
}

/** A window's _NET_WM_STATE atoms, empty when it has none or no window manager runs. */
export function windowState(id: string): string {
  return execFileSync('xprop', ['-id', id, '_NET_WM_STATE'], { encoding: 'utf8' });
}

export interface WindowSnapshot { id: string; width: number; height: number; maximized: boolean; state: string }

/** A window's size and window-manager state, to put it back with {@link restore}. */
export function snapshot(id: string): WindowSnapshot {
  const state = windowState(id).trim();
  return { id, ...geometry(id), maximized: state.includes('MAXIMIZED'), state };
}

const hasWindowManager = (): boolean => {
  try {
    execFileSync('wmctrl', ['-m'], { stdio: 'ignore' });
    return true;
  } catch { return false; }
};

/**
 * Resizes a window as a person dragging its edge would, through the window manager. mutter maximizes a window that
 * opens at screen size, and a maximized window refuses a resize, so the request drops that state first. With no
 * window manager (plain `xvfb-run`) the X server applies the size itself.
 */
export function resizeThroughWindowManager(id: string, width: number, height: number): void {
  if (!hasWindowManager()) {
    xdotool('windowsize', id, String(width), String(height));
    return;
  }
  execFileSync('wmctrl', ['-i', '-r', id, '-b', 'remove,maximized_vert,maximized_horz,fullscreen']);
  execFileSync('wmctrl', ['-i', '-r', id, '-e', `0,-1,-1,${width},${height}`]);
}

/** Puts a window back as {@link snapshot} found it. */
export function restore(s: WindowSnapshot): void {
  resizeThroughWindowManager(s.id, s.width, s.height);
  if (s.maximized && hasWindowManager()) execFileSync('wmctrl', ['-i', '-r', s.id, '-b', 'add,maximized_vert,maximized_horz']);
}
