/**
 * The browser's host record (`@symbiosis-lab/moss-ui/ui/host`): a tab that moss-server or
 * `moss build --serve` serves, reaching the engine over the HTTP carrier. It
 * fills only what that carrier and the page itself provide; everything a
 * browser lacks (a file manager, native windows, paths on disk, the
 * desktop's panels) is left out, and the UI shows no control for it.
 *
 * `scripts/build-browser-editor.mjs` bundles it ahead of the editor.
 */
import { fillHost, inPageBus } from '@symbiosis-lab/moss-ui/ui/host';
import { invoke } from './invoke';
import { listen } from './listen';
import { openUrl } from './opener';
import { pickAndUpload } from './upload';

fillHost({
  engine: {
    // The carrier routes each command to the server's route for its tier.
    call: (cmd, args) => invoke(cmd, args),
    // The carrier's event stream.
    on: (name, handler) => listen<Parameters<typeof handler>[0]>(name, (e) => handler(e.payload)),
  },
  bus: inPageBus(),
  // The preview server mounts the folder's sources here.
  sourceAssetBase: '/__moss/source',
  openExternal: openUrl,
  pickFiles: pickAndUpload,
});
