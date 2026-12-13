(() => {
  const vscode = acquireVsCodeApi();
  const root = document.querySelector('#content');
  const status = document.querySelector('#status');
  const styles = document.querySelector('#rendered-css');
  // Only the extension host may drive the preview. VS Code delivers its
  // messages with this webview's own origin; a served page in a child frame
  // has another. The sender is not window.parent in a real webview.
  window.addEventListener('message', ({ origin, data }) => {
    if (origin !== window.origin) return;
    if (data?.type === 'render') {
      styles.textContent = typeof data.css === 'string' ? data.css : '';
      root.innerHTML = typeof data.html === 'string' ? data.html : '';
      status.textContent = 'Document preview · unsaved text is included';
    } else if (data?.type === 'error') {
      root.replaceChildren(Object.assign(document.createElement('p'), { textContent: data.message || 'Could not render this document.' }));
      status.textContent = 'Preview error';
    }
  });
  root.addEventListener('click', (event) => {
    const link = event.target instanceof Element ? event.target.closest('a[href]') : null;
    if (!link) return;
    const href = link.getAttribute('href') || '';
    if (href.startsWith('#')) {
      const target = root.querySelector(`#${CSS.escape(decodeURIComponent(href.slice(1)))}`);
      if (target) { event.preventDefault(); target.scrollIntoView({ block: 'start', behavior: 'smooth' }); }
      return;
    }
    event.preventDefault();
    vscode.postMessage({ type: 'openLink', href });
  });
})();
