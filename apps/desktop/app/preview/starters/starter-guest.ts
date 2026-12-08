import type { IframeRPC } from "@symbiosis-lab/moss-ui/ui/preview/iframe-rpc";

export interface Guest {
  index: number;
  wrapper: HTMLElement;
  iframe: HTMLIFrameElement;
  poster: HTMLImageElement | null;
  rpc: IframeRPC;
  /** Its page has reported in (first `moss-navigation`): there are real pixels to capture. */
  painted: boolean;
  /** The poster image, kept after the poster layer is gone: while the page is still the one the poster shows it remains an exact print. */
  posterImg: HTMLImageElement | null;
  /** `moss-navigation` messages so far: more than one means the guest has left the page its poster shows. */
  navigations: number;
  /** The scroll position the guest last reported. */
  scrollTop: number;
  /** Fades the poster once the guest has been quiet (re-armed by every guest message), and the cap on waiting for that. */
  revealTimer: ReturnType<typeof setTimeout> | null;
  revealCap: ReturnType<typeof setTimeout> | null;
  /** Its poster is mid-fade — still on top of the page until the timer removes it. */
  posterFading: boolean;
  /** `starter_preview` has been asked for this guest's URL (once its starter is `ready`). */
  liveRequested: boolean;
  /** The quiet download hairline over its poster, while its starter is downloading. */
  progress: HTMLElement | null;
  /** Its bridge said (in `moss-navigation`) that it answers `moss-capture-request`. */
  capture: boolean;
}
