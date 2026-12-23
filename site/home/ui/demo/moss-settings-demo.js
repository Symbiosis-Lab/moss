// `<moss-settings-demo>`: the "settings" surface (surfaces/settings.js) built on DemoFrameElement.
import { DemoFrameElement } from './demo-frame.js';
import * as settingsSurface from './surfaces/settings.js';

class MossSettingsDemo extends DemoFrameElement {
  get surface() {
    return settingsSurface;
  }
}

customElements.define('moss-settings-demo', MossSettingsDemo);
