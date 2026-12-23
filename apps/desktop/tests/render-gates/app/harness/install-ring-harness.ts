/**
 * Harness for the install-ring render gate.
 *
 * Two subjects, both the shipped module:
 *
 *   - a live `InstallRing` round a real 48px logo, for the paint questions (is
 *     the stroke actually inked, does the track really recede);
 *   - a second ring the spec can pose FRAME BY FRAME through the module's own
 *     `lerpPose`, so the whole tween can be measured instead of sampled by
 *     luck. Timing-driven sampling of a 430ms rAF tween is exactly the kind of
 *     flake that gets a gate deleted.
 *
 * Nothing here writes path data by hand: a harness that draws its own `d`
 * would assert the harness against itself.
 */

import { InstallRing, __testing } from '@symbiosis-lab/moss-ui/ui/components/install-ring';

const { pose, lerpPose, Marks } = __testing;

function tile(id: string): HTMLElement {
  const el = document.createElement('span');
  el.className = 'moss-plugin-catalog-icon';
  el.dataset.tile = id;
  // The catalog's own rules give the logo its 48px positioned box.
  el.style.cssText = 'display:block;margin:24px;';
  document.body.appendChild(el);
  return el;
}

const live = new InstallRing(tile('live'), 'plus');
/* The frame ring is the ring's own painter, driven directly. Setting `d` from
   the harness instead would skip everything `draw()` DERIVES from the pose —
   the track's fade above all — and quietly stop testing it. */
const frames = new Marks(tile('frames'));

type Named = 'plus' | 'minus' | 'ring0' | 'ring50' | 'ring100' | 'check' | 'fail';
const poses: Record<Named, ReturnType<typeof pose.plus>> = {
  plus: pose.plus(),
  minus: pose.minus(),
  ring0: pose.ring(4),
  ring50: pose.ring(50),
  ring100: pose.ring(100),
  check: pose.check(),
  fail: pose.fail(),
};

declare global {
  interface Window {
    setLive(at: 'plus' | 'minus'): void;
    /** Pose the frame ring at `t` along the from → to tween. */
    frameAt(from: Named, to: Named, t: number): void;
    /** Draw one named pose outright. */
    poseAs(name: Named): void;
  }
}

window.setLive = (at) => live.set(at);

const draw = (p: ReturnType<typeof pose.plus>) => frames.draw(p);

window.frameAt = (from, to, t) => draw(lerpPose(poses[from], poses[to], t));
window.poseAs = (name) => draw(poses[name]);
