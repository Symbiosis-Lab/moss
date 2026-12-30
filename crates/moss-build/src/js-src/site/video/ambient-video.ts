/**
 * ambient-video.ts — Accessibility wiring for `![[clip.mp4|loop]]` embeds.
 *
 * moss emits `<video data-loop muted loop playsinline preload="none" ...>`
 * for the ambient branch of a clip in the text, which is its poster until
 * this script plays it while it is near the window and pauses it when it is
 * away. A hero's film also carries `autoplay` and is left running. Two
 * WCAG 2.2.2 obligations are handled here:
 *
 * 1. Reduced-motion guard (JS, always on).
 *    CSS `animation: none` alone cannot stop autoplay — the guard must run in
 *    JS. On DOMContentLoaded, for each `video[data-loop]`:
 *    if `prefers-reduced-motion: reduce` → removeAttribute("autoplay"), pause(),
 *    leave the poster visible, and mark the toggle as play-first (user opts in).
 *
 * 2. Chrome-free pause/play toggle (WCAG 2.2.2, all users).
 *    A minimal button wraps the video inside `.moss-ambient-video`. The toggle
 *    is keyboard-focusable, uses aria-label, and shows on hover/focus (CSS
 *    handles visibility; JS handles state).
 *
 * The wrapper `.moss-ambient-video` is injected by this module at init time so
 * the Rust synthesizer stays HTML-only and the JS owns the interactive layer.
 */

import { initHeroSequences } from "../hero/hero-sequence";

const PAUSE_LABEL = "Pause video";
const PLAY_LABEL = "Play video";
const PAUSE_ICON = "⏸";
const PLAY_ICON = "▶";

/** How far outside the window a clip counts as near enough to start. */
const NEAR_MARGIN = "200px";

/**
 * Play a clip written without `autoplay` while it is near the window and
 * pause it when it is away. A clip the person paused stays paused: only the
 * toggle sets that, and only the toggle clears it.
 */
function playWhenNear(video: HTMLVideoElement, isUserPaused: () => boolean): void {
  new IntersectionObserver(
    (entries) => {
      const near = entries[entries.length - 1].isIntersecting;
      if (near && !isUserPaused()) video.play().catch(() => {});
      else if (!near) video.pause();
    },
    { rootMargin: NEAR_MARGIN },
  ).observe(video);
}

function wrapAndInit(video: HTMLVideoElement): void {
  // Wrap the video in .moss-ambient-video (the CSS hook for the toggle).
  // Guard: skip if already wrapped (idempotent on re-init).
  if (video.parentElement?.classList.contains("moss-ambient-video")) return;

  // The hero's film carries `autoplay` and keeps it; a clip in the text does not.
  const lazy = !video.hasAttribute("autoplay");
  const wrapper = document.createElement("div");
  wrapper.className = "moss-ambient-video";
  video.parentNode?.insertBefore(wrapper, video);
  wrapper.appendChild(video);

  // Pause/play toggle button.
  const toggle = document.createElement("button");
  toggle.className = "moss-ambient-toggle";
  toggle.type = "button";
  toggle.setAttribute("aria-label", PAUSE_LABEL);
  toggle.textContent = PAUSE_ICON;
  wrapper.appendChild(toggle);

  // --- Reduced-motion guard ---
  const prefersReduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (prefersReduced) {
    // Remove autoplay before the browser acts on it (guard fires synchronously
    // during init, before the next paint). pause() is a no-op if the video
    // hasn't started yet — belt-and-suspenders.
    video.removeAttribute("autoplay");
    video.pause();
    // Switch toggle to play affordance so users can opt in.
    toggle.setAttribute("aria-label", PLAY_LABEL);
    toggle.textContent = PLAY_ICON;
    wrapper.setAttribute("data-paused", "");
  }

  let userPaused = false;
  if (lazy) {
    // Nothing plays until the clip is near: show the play affordance.
    toggle.setAttribute("aria-label", PLAY_LABEL);
    toggle.textContent = PLAY_ICON;
    wrapper.setAttribute("data-paused", "");
    if (!prefersReduced && "IntersectionObserver" in window) {
      playWhenNear(video, () => userPaused);
    }
  }

  // --- Toggle click ---
  toggle.addEventListener("click", () => {
    const wasPaused = video.paused;
    userPaused = !wasPaused;
    if (wasPaused) {
      video.play().catch(() => {});
      toggle.setAttribute("aria-label", PAUSE_LABEL);
      toggle.textContent = PAUSE_ICON;
      wrapper.removeAttribute("data-paused");
    } else {
      video.pause();
      toggle.setAttribute("aria-label", PLAY_LABEL);
      toggle.textContent = PLAY_ICON;
      wrapper.setAttribute("data-paused", "");
    }
  });

  // Keep toggle label in sync with external play/pause events (e.g. browser
  // autoplay policy blocks the play and the browser fires a pause event).
  video.addEventListener("play", () => {
    toggle.setAttribute("aria-label", PAUSE_LABEL);
    toggle.textContent = PAUSE_ICON;
    wrapper.removeAttribute("data-paused");
  });
  video.addEventListener("pause", () => {
    toggle.setAttribute("aria-label", PLAY_LABEL);
    toggle.textContent = PLAY_ICON;
    wrapper.setAttribute("data-paused", "");
  });
}

/**
 * Initialise all ambient-loop videos in the document.
 *
 * Called once from theme.ts after DOMContentLoaded. Safe to call multiple
 * times (idempotent wrapper guard).
 */
export function initAmbientVideos(): void {
  initHeroSequences();
  const videos = document.querySelectorAll<HTMLVideoElement>("video[data-loop]");
  if (!videos.length) return;

  videos.forEach(wrapAndInit);
}
