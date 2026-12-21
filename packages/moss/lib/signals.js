// The signals the `moss` command handles, and which of them it passes on to
// the binary.

'use strict';

const HANDLED = ['SIGINT', 'SIGTERM', 'SIGHUP'];

// On Unix a terminal's Ctrl+C reaches moss too, so moss sees SIGINT twice;
// once moss handles it the second only repeats the request, and passing it
// on is what reaches moss when the signal was sent to this process alone.
//
// Windows has no signals to deliver: `child.kill` ends the process at once,
// whatever name it is given. A console Ctrl+C already reaches moss there, so
// passing SIGINT on would cut its shutdown short; the command only waits.
function forwards(signal, platform = process.platform) {
  return !(platform === 'win32' && signal === 'SIGINT');
}

module.exports = { HANDLED, forwards };
