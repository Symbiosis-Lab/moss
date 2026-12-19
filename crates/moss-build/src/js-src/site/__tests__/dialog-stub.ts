/** jsdom has no modal dialogs: `open`, focus return and the `close` event, which is all a caller sees. */
export function stubDialog(): void {
  const proto = HTMLDialogElement.prototype;
  const before = new WeakMap<HTMLDialogElement, HTMLElement | null>();
  proto.showModal = function () {
    before.set(this, document.activeElement as HTMLElement | null);
    this.open = true;
  };
  proto.close = function () {
    this.open = false;
    before.get(this)?.focus();
    queueMicrotask(() => this.dispatchEvent(new Event("close")));
  };
}
