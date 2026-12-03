// The keys the app shell binds, in kbd-label.ts's spec grammar, as App Settings'
// About lists them. app.ts matches each but `reload`, which isReloadKey matches
// more broadly (F5, either modifier).
export const APP_KEYS = {
  fullWidth: 'Mod-Shift-e',
  editor: 'Mod-e',
  newPage: 'Mod-n',
  newFolder: 'Mod-Shift-n',
  find: 'Mod-f',
  reload: 'Mod-r',
  settings: 'Mod-,',
} as const;
