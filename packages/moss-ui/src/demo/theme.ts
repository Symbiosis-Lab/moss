/**
 * The demo's stand-in for ../ui/shared/theme (scripts/build-demo.mjs swaps it in). The page around
 * the frame decides light or dark: the docs set it (site/home/ui/demo/surfaces/editor.js), and the
 * homepage's paper is always light. Following the device would put pale text on that paper.
 */
export * from '../ui/shared/theme';
export function followTheme(): void {}
