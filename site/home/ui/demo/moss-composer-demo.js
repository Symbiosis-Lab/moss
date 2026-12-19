// `<moss-composer-demo>`: the email composer (surfaces/composer.js) on DemoFrameElement.
import { DemoFrameElement } from './demo-frame.js';
import * as composerSurface from './surfaces/composer.js';

class MossComposerDemo extends DemoFrameElement {
  get surface() {
    return composerSurface;
  }
}

customElements.define('moss-composer-demo', MossComposerDemo);
