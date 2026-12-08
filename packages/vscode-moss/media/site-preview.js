(() => {
  const status = document.querySelector('#status');
  const frame = document.querySelector('#site');
  window.addEventListener('message', ({ data }) => {
    if (data?.type === 'site' && typeof data.url === 'string') {
      frame.src = data.url;
      frame.addEventListener('load', () => { status.hidden = true; }, { once: true });
    } else if (data?.type === 'error') {
      status.hidden = false;
      status.textContent = data.message || 'moss could not start the preview.';
      status.setAttribute('role', 'alert');
    }
  });
})();
