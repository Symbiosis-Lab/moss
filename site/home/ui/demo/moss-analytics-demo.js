// `<moss-analytics-demo>`: the "analytics" surface (surfaces/analytics.js) on DemoFrameElement.
import { DemoFrameElement } from './demo-frame.js?v=steps4';
import * as analyticsSurface from './surfaces/analytics.js';

class MossAnalyticsDemo extends DemoFrameElement {
  get surface() {
    return analyticsSurface;
  }
}

customElements.define('moss-analytics-demo', MossAnalyticsDemo);
