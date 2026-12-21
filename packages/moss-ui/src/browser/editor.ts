/** The editor frame's entry: fills the host record, then starts the editor. */
import { fillBrowserHost } from './host';
import { portBus, receivePort } from './port-bus';
import type { ServeConfig } from './shell-host';

const [port, config] = await Promise.all([
  receivePort(),
  fetch('/__moss/config', { credentials: 'same-origin' }).then((r) => r.json() as Promise<ServeConfig>),
]);
fillBrowserHost(portBus(port), { previewUrl: () => config.preview_url });
// The UI's modules load only after the record is filled.
await import('../ui/editor/editor-main');
