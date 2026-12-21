(() => {
  const status = document.querySelector('#status');
  const frame = document.querySelector('#site');
  // Only the extension host may drive the preview. VS Code delivers its
  // messages with this webview's own origin; a served page in a child frame
  // has another. The sender is not window.parent in a real webview.
  window.addEventListener('message', ({ origin, data }) => {
    if (origin !== window.origin) return;
    if (data?.type === 'site' && typeof data.url === 'string' && /^https?:\/\//i.test(data.url)) {
      frame.src = data.url;
      frame.addEventListener('load', () => { status.hidden = true; }, { once: true });
    } else if (data?.type === 'error') {
      status.hidden = false;
      status.textContent = data.message || 'moss could not start the preview.';
      status.setAttribute('role', 'alert');
    }
  });
})();
