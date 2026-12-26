//! Localized strings for the NATIVE app shell — tray menu, app menu bar.
//!
//! Third audience, third table: `i18n/strings.rs` serves generated-site
//! output (keyed by `i18n::Language`), `@symbiosis-lab/moss-ui/ui/i18n/` serves webview
//! UI (TypeScript), and this module serves chrome that Rust renders
//! natively and a webview never touches. Keyed by `AppLanguage` (the
//! user's app-level language choice), not the site language.
//!
//! Chinese menu copy follows Apple's macOS conventions (Quit = 退出 /
//! 結束, Paste = 粘贴 / 貼上, View = 显示 / 顯示, …) so moss's menus read
//! like the rest of the user's system.

use super::app_config::AppLanguage;

/// Look up a native-chrome string by key and app language.
///
/// Returns the key itself for unknown keys (programmer error, loud in UI).
pub fn app_t(lang: AppLanguage, key: &str) -> &'static str {
    match key {
        "engine_publish_stop" => match lang {
            AppLanguage::En => "Stop moss in the terminal to publish.",
            AppLanguage::ZhHans => "请先停止终端中的青苔，再发布。",
            AppLanguage::ZhHant => "請先停止終端機中的青苔，再發佈。",
            AppLanguage::De => "Beende moss im Terminal, um zu veröffentlichen.",
        },
        "engine_plugins_stop" => match lang {
            AppLanguage::En => "Stop moss in the terminal to activate plugins.",
            AppLanguage::ZhHans => "请先停止终端中的青苔，再启用插件。",
            AppLanguage::ZhHant => "請先停止終端機中的青苔，再啟用外掛。",
            AppLanguage::De => "Beende moss im Terminal, um Plugins zu aktivieren.",
        },
        "engine_retry" => match lang {
            AppLanguage::En => "Try again",
            AppLanguage::ZhHans => "重试",
            AppLanguage::ZhHant => "重試",
            AppLanguage::De => "Erneut versuchen",
        },
        "engine_versions" => match lang {
            AppLanguage::En => "Interface {interface} · Folder engine {engine} · Installed engine {installed} (bundled) · Available update {available}",
            AppLanguage::ZhHans => "界面 {interface} · 文件夹引擎 {engine} · 已安装引擎 {installed}（内置）· 可用更新 {available}",
            AppLanguage::ZhHant => "介面 {interface} · 資料夾引擎 {engine} · 已安裝引擎 {installed}（內建）· 可用更新 {available}",
            AppLanguage::De => "Oberfläche {interface} · Ordner-Engine {engine} · Installierte Engine {installed} (mitgeliefert) · Verfügbares Update {available}",
        },
        // Tray menu
        // Names the action: pick a folder, and it opens (built and shown in a
        // live preview). Deliberately its own label, independent of the Finder
        // Services item below (see `finder_services_preview`).
        "tray_publish" => match lang {
            AppLanguage::En => "Open Folder…",
            AppLanguage::ZhHans => "打开文件夹…",
            AppLanguage::ZhHant => "打開資料夾…",
            AppLanguage::De => "Ordner öffnen…",
        },
        // Title of the folder picker the tray item sheets. rfd maps this onto
        // `NSSavePanel setMessage:`, so it is the most prominent text in the
        // sheet — it must promise the same outcome as the item that opened it,
        // in the same language.
        "picker_select_folder" => match lang {
            AppLanguage::En => "Select a folder to open",
            AppLanguage::ZhHans => "选择要打开的文件夹",
            AppLanguage::ZhHant => "選擇要打開的資料夾",
            AppLanguage::De => "Wähle einen Ordner zum Öffnen",
        },
        // Title of the folder picker behind the launcher's Locate…, on a site
        // whose folder moved. `{name}` is the site's folder name.
        "picker_locate_site" => match lang {
            AppLanguage::En => "Find where “{name}” moved",
            AppLanguage::ZhHans => "找到“{name}”移到的位置",
            AppLanguage::ZhHant => "找到「{name}」移到的位置",
            AppLanguage::De => "Wähle, wohin „{name}“ verschoben wurde",
        },
        // The save panel behind the launcher's From a starter folder: its message
        // line, and the name it suggests.
        "new_site_panel_message" => match lang {
            AppLanguage::En => "Name your new site. moss makes this folder and lets you choose a starter folder.",
            AppLanguage::ZhHans => "为新站点命名。青苔会创建这个文件夹，然后让你选择起始文件夹。",
            AppLanguage::ZhHant => "為新網站命名。青苔會建立這個資料夾，然後讓你選擇起始資料夾。",
            AppLanguage::De => "Gib deiner neuen Website einen Namen. moss legt diesen Ordner an und lässt dich einen Startordner wählen.",
        },
        // The same save panel behind From an existing site: no starter folder
        // is chosen there.
        "import_site_panel_message" => match lang {
            AppLanguage::En => "Name the folder for the imported site.",
            AppLanguage::ZhHans => "为导入的站点命名文件夹。",
            AppLanguage::ZhHant => "為匯入的網站命名資料夾。",
            AppLanguage::De => "Gib dem Ordner für die importierte Website einen Namen.",
        },
        // The toast after Remove from list in the launcher; `{name}` is the site.
        "site_removed" => match lang {
            AppLanguage::En => "Removed “{name}” from the list. The folder itself is untouched.",
            AppLanguage::ZhHans => "已从列表中移除“{name}”。文件夹本身没有改动。",
            AppLanguage::ZhHant => "已從列表中移除「{name}」。資料夾本身沒有改動。",
            AppLanguage::De => "„{name}“ wurde aus der Liste entfernt. Der Ordner selbst bleibt unverändert.",
        },
        "site_removed_undo" => match lang {
            AppLanguage::En => "Undo",
            AppLanguage::ZhHans => "撤销",
            AppLanguage::ZhHant => "還原",
            AppLanguage::De => "Rückgängig",
        },
        "new_site_default_name" => match lang {
            AppLanguage::En => "Untitled site",
            AppLanguage::ZhHans => "未命名站点",
            AppLanguage::ZhHant => "未命名網站",
            AppLanguage::De => "Neue Website",
        },
        // The Finder Services right-click item ("Preview Website"), independent
        // of the tray label above. Kept verbatim in sync with `Info.plist`'s
        // `NSMenuItem.default` and the three `ServicesMenu.strings` files —
        // `macos_localization_config_test` enforces that three-way match.
        // Finder builds the folder you right-clicked (`handler.rs` ->
        // `spawn_build_window`); this key exists only so the test has a
        // Rust-side source of truth to check the static files against.
        "finder_services_preview" => match lang {
            AppLanguage::En => "Preview Website",
            AppLanguage::ZhHans => "预览网站",
            AppLanguage::ZhHant => "預覽網站",
            AppLanguage::De => "Website-Vorschau",
        },
        // The preview window's native caption, which is the title bar itself
        // on Windows and Linux. A label and not a sentence: the folder path is
        // appended after it, and the two languages disagree about where a path
        // sits inside a sentence — English trails it ("preview of X"), Chinese
        // leads with it ("X 的网站预览"). `label — path` sidesteps the question,
        // and is what a window title looks like on every platform anyway.
        "preview_window_title" => match lang {
            AppLanguage::En => "Website preview",
            AppLanguage::ZhHans => "网站预览",
            AppLanguage::ZhHant => "網站預覽",
            AppLanguage::De => "Website-Vorschau",
        },
        "tray_show_window" => match lang {
            AppLanguage::En => "Show Window",
            AppLanguage::ZhHans => "显示窗口",
            AppLanguage::ZhHant => "顯示視窗",
            AppLanguage::De => "Fenster anzeigen",
        },
        "tray_settings" => match lang {
            AppLanguage::En => "Settings",
            AppLanguage::ZhHans => "设置",
            AppLanguage::ZhHant => "設定",
            AppLanguage::De => "Einstellungen…",
        },
        // English Windows says Exit in the notification area; the other
        // languages use one word on every platform.
        "tray_quit" => match lang {
            AppLanguage::En if cfg!(target_os = "windows") => "Exit",
            AppLanguage::En => "Quit",
            AppLanguage::ZhHans => "退出",
            AppLanguage::ZhHant => "結束",
            AppLanguage::De => "Beenden",
        },

        // App menu (moss submenu). The product name is the English brand "moss",
        // but Chinese surfaces use its calque 青苔 (matching the site colophon
        // 青苔发布). `menu_app_name` is the bold app-menu title + About-dialog name.
        "menu_app_name" => match lang {
            AppLanguage::En => "moss",
            AppLanguage::ZhHans => "青苔",
            AppLanguage::ZhHant => "青苔",
            AppLanguage::De => "moss",
        },
        "menu_about" => match lang {
            AppLanguage::En => "About moss",
            AppLanguage::ZhHans => "关于青苔",
            AppLanguage::ZhHant => "關於青苔",
            AppLanguage::De => "Über moss",
        },
        "menu_settings" => match lang {
            AppLanguage::En => "Settings",
            AppLanguage::ZhHans => "设置",
            AppLanguage::ZhHant => "設定",
            AppLanguage::De => "Einstellungen…",
        },
        "menu_check_updates" => match lang {
            AppLanguage::En => "Check for Updates...",
            AppLanguage::ZhHans => "检查更新…",
            AppLanguage::ZhHant => "檢查更新…",
            AppLanguage::De => "Nach Updates suchen…",
        },
        // App Settings' About section, off macOS: the app menu's items, and
        // these two for what the menu leaves to the system.
        "menu_keyboard_shortcuts" => match lang {
            AppLanguage::En => "Keyboard Shortcuts",
            AppLanguage::ZhHans => "键盘快捷键",
            AppLanguage::ZhHant => "鍵盤快速鍵",
            AppLanguage::De => "Tastaturkurzbefehle",
        },
        "about_version" => match lang {
            AppLanguage::En => "Version {v}",
            AppLanguage::ZhHans => "版本 {v}",
            AppLanguage::ZhHant => "版本 {v}",
            AppLanguage::De => "Version {v}",
        },
        "update_checking" => match lang {
            AppLanguage::En => "Checking for updates...",
            AppLanguage::ZhHans => "正在检查更新…",
            AppLanguage::ZhHant => "正在檢查更新…",
            AppLanguage::De => "Suche nach Updates\u{a0}…",
        },
        // A manual update check's outcome toasts (`updater::feedback`). `{v}`
        // is the running version; the failure sentences are keyed by the
        // transport-failure class, like the Send Logs ones below.
        "update_up_to_date" => match lang {
            AppLanguage::En => "You're up to date (v{v})",
            AppLanguage::ZhHans => "已是最新版本（v{v}）",
            AppLanguage::ZhHant => "已是最新版本（v{v}）",
            AppLanguage::De => "Du bist auf dem neuesten Stand (v{v})",
        },
        // A folder whose `min_moss_version` (or settings schema) is above this
        // moss (`updater::site_requirement`). `{v}` is the version it needs.
        "update_site_needs" => match lang {
            AppLanguage::En => "This folder needs moss {v}.",
            AppLanguage::ZhHans => "这个文件夹需要青苔 {v}。",
            AppLanguage::ZhHant => "這個資料夾需要青苔 {v}。",
            AppLanguage::De => "Dieser Ordner braucht moss {v}.",
        },
        "update_site_needs_newer" => match lang {
            AppLanguage::En => "This folder needs a newer moss.",
            AppLanguage::ZhHans => "这个文件夹需要更新版本的青苔。",
            AppLanguage::ZhHant => "這個資料夾需要更新版本的青苔。",
            AppLanguage::De => "Dieser Ordner braucht ein neueres moss.",
        },
        "update_site_needs_unreleased" => match lang {
            AppLanguage::En => "This folder needs moss {v}, which isn't out yet. You can preview it but not publish it.",
            AppLanguage::ZhHans => "这个文件夹需要青苔 {v}，该版本尚未发布。你可以预览，但还不能发布。",
            AppLanguage::ZhHant => "這個資料夾需要青苔 {v}，該版本尚未發佈。你可以預覽，但還不能發佈。",
            AppLanguage::De => "Dieser Ordner braucht moss {v}, das noch nicht erschienen ist. Du kannst ihn ansehen, aber noch nicht veröffentlichen.",
        },
        "update_site_needs_newer_unreleased" => match lang {
            AppLanguage::En => "This folder was saved by a newer moss than any released yet. You can preview it but not publish it.",
            AppLanguage::ZhHans => "这个文件夹是由比已发布版本更新的青苔保存的。你可以预览，但还不能发布。",
            AppLanguage::ZhHant => "這個資料夾是由比已發佈版本更新的青苔儲存的。你可以預覽，但還不能發佈。",
            AppLanguage::De => "Dieser Ordner wurde von einem neueren moss gespeichert, als bisher erschienen ist. Du kannst ihn ansehen, aber noch nicht veröffentlichen.",
        },
        "update_site_needs_check_failed" => match lang {
            AppLanguage::En => "This folder needs a newer moss, and moss couldn't check for one. You can preview it but not publish it.",
            AppLanguage::ZhHans => "这个文件夹需要更新版本的青苔，但青苔无法检查更新。你可以预览，但还不能发布。",
            AppLanguage::ZhHant => "這個資料夾需要更新版本的青苔，但青苔無法檢查更新。你可以預覽，但還不能發佈。",
            AppLanguage::De => "Dieser Ordner braucht ein neueres moss, und moss konnte nicht danach suchen. Du kannst ihn ansehen, aber noch nicht veröffentlichen.",
        },
        "update_retry" => match lang {
            AppLanguage::En => "Retry",
            AppLanguage::ZhHans => "重试",
            AppLanguage::ZhHant => "重試",
            AppLanguage::De => "Erneut versuchen",
        },
        "update_check_failed" => match lang {
            AppLanguage::En => "Couldn't check for updates.",
            AppLanguage::ZhHans => "无法检查更新。",
            AppLanguage::ZhHant => "無法檢查更新。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen.",
        },
        "update_check_failed_offline" => match lang {
            AppLanguage::En => "Couldn't check for updates — no internet connection.",
            AppLanguage::ZhHans => "无法检查更新——当前没有网络连接。",
            AppLanguage::ZhHant => "無法檢查更新——目前沒有網路連線。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – keine Internetverbindung.",
        },
        "update_check_failed_dns" => match lang {
            AppLanguage::En => "Couldn't check for updates — DNS lookup failed.",
            AppLanguage::ZhHans => "无法检查更新——DNS 解析失败。",
            AppLanguage::ZhHant => "無法檢查更新——DNS 解析失敗。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – DNS-Abfrage fehlgeschlagen.",
        },
        "update_check_failed_timeout" => match lang {
            AppLanguage::En => "Couldn't check for updates — the request timed out.",
            AppLanguage::ZhHans => "无法检查更新——请求超时。",
            AppLanguage::ZhHant => "無法檢查更新——要求逾時。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – Zeitüberschreitung bei der Anfrage.",
        },
        "update_check_failed_refused" => match lang {
            AppLanguage::En => "Couldn't check for updates — the connection was refused.",
            AppLanguage::ZhHans => "无法检查更新——连接被拒绝。",
            AppLanguage::ZhHant => "無法檢查更新——連線遭拒。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – die Verbindung wurde abgelehnt.",
        },
        "update_check_failed_tls" => match lang {
            AppLanguage::En => "Couldn't check for updates — secure connection failed.",
            AppLanguage::ZhHans => "无法检查更新——安全连接失败。",
            AppLanguage::ZhHant => "無法檢查更新——安全連線失敗。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – sichere Verbindung fehlgeschlagen.",
        },
        "update_check_failed_blocked" => match lang {
            AppLanguage::En => "Couldn't check for updates — GitHub may be blocked on this network.",
            AppLanguage::ZhHans => "无法检查更新——当前网络可能屏蔽了 GitHub。",
            AppLanguage::ZhHant => "無法檢查更新——目前網路可能封鎖了 GitHub。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – GitHub ist in diesem Netzwerk möglicherweise gesperrt.",
        },
        "update_check_failed_captive_portal" => match lang {
            AppLanguage::En => "Couldn't check for updates — sign in to this Wi-Fi network first.",
            AppLanguage::ZhHans => "无法检查更新——请先登录此 Wi-Fi 网络。",
            AppLanguage::ZhHant => "無法檢查更新——請先登入此 Wi-Fi 網路。",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen – melde dich zuerst in diesem WLAN an.",
        },
        // The update offer and its install (`updater::feedback`). `{line}` is
        // the quiet line's sentence; `{notes}` a one-line summary of the release.
        "update_available_notes" => match lang {
            AppLanguage::En => "{line}. {notes}.",
            AppLanguage::ZhHans => "{line}。{notes}。",
            AppLanguage::ZhHant => "{line}。{notes}。",
            AppLanguage::De => "{line}. {notes}.",
        },
        "update_see_release_notes" => match lang {
            AppLanguage::En => "Release notes",
            AppLanguage::ZhHans => "更新说明",
            AppLanguage::ZhHant => "更新說明",
            AppLanguage::De => "Versionshinweise",
        },
        "update_downloading" => match lang {
            AppLanguage::En => "Downloading update...",
            AppLanguage::ZhHans => "正在下载更新…",
            AppLanguage::ZhHant => "正在下載更新…",
            AppLanguage::De => "Update wird heruntergeladen\u{a0}…",
        },
        "update_installing" => match lang {
            AppLanguage::En => "Installing update... Restarting.",
            AppLanguage::ZhHans => "正在安装更新…即将重启。",
            AppLanguage::ZhHant => "正在安裝更新…即將重新啟動。",
            AppLanguage::De => "Update wird installiert\u{a0}… moss startet gleich neu.",
        },
        "update_restart_deferred" => match lang {
            AppLanguage::En => "The update is installed, but moss did not restart because the editor could not save. It starts the next time moss starts.",
            AppLanguage::ZhHans => "更新已安装，但编辑器无法保存，青苔没有重启。更新将在下次启动青苔时生效。",
            AppLanguage::ZhHant => "更新已安裝，但編輯器無法儲存，青苔沒有重新啟動。更新將在下次啟動青苔時生效。",
            AppLanguage::De => "Das Update ist installiert, aber moss wurde nicht neu gestartet, weil der Editor nicht speichern konnte. Es wird beim nächsten Start von moss wirksam.",
        },
        // moss runs where the updater cannot replace it (`updater::place`).
        "update_move_to_applications" => match lang {
            AppLanguage::En => "To update, quit moss, drag it to Applications in the Finder and open it again. If it is already there, drag it out and back in.",
            AppLanguage::ZhHans => "要更新，请先退出青苔，在访达中把它拖到“应用程序”文件夹，再重新打开。如果它已经在那里，请先拖出来，再拖回去。",
            AppLanguage::ZhHant => "要更新，請先結束青苔，在 Finder 中把它拖到「應用程式」資料夾，再重新打開。如果它已經在那裡，請先拖出來，再拖回去。",
            AppLanguage::De => "Zum Aktualisieren beende moss, ziehe es im Finder in den Ordner „Programme“ und öffne es erneut. Liegt es schon dort, ziehe es heraus und wieder hinein.",
        },
        "update_failed" => match lang {
            AppLanguage::En => "Update failed. Please try again later.",
            AppLanguage::ZhHans => "更新失败，请稍后重试。",
            AppLanguage::ZhHant => "更新失敗，請稍後重試。",
            AppLanguage::De => "Update fehlgeschlagen. Versuche es später erneut.",
        },
        // The quiet line in the launcher and its settings (`updater::feedback`),
        // followed by its one button. Home and the offer name no version;
        // settings starts with the running one (`{running}`), then, after " · ",
        // what waits (`{v}` is the new version).
        "update_line_ready" => match lang {
            AppLanguage::En => "moss update ready",
            AppLanguage::ZhHans => "青苔更新已就绪",
            AppLanguage::ZhHant => "青苔更新已就緒",
            AppLanguage::De => "moss-Update bereit",
        },
        "update_line_available" => match lang {
            AppLanguage::En => "moss update available",
            AppLanguage::ZhHans => "青苔有可用更新",
            AppLanguage::ZhHant => "青苔有可用更新",
            AppLanguage::De => "moss-Update verfügbar",
        },
        "update_line_version" => match lang {
            AppLanguage::En => "moss {running}",
            AppLanguage::ZhHans => "青苔 {running}",
            AppLanguage::ZhHant => "青苔 {running}",
            AppLanguage::De => "moss {running}",
        },
        "update_line_ready_status" => match lang {
            AppLanguage::En => "{v} ready",
            AppLanguage::ZhHans => "{v} 已就绪",
            AppLanguage::ZhHant => "{v} 已就緒",
            AppLanguage::De => "{v} bereit",
        },
        "update_line_available_status" => match lang {
            AppLanguage::En => "{v} available",
            AppLanguage::ZhHans => "{v} 可更新",
            AppLanguage::ZhHant => "{v} 可更新",
            AppLanguage::De => "{v} verfügbar",
        },
        "update_line_check_failing" => match lang {
            AppLanguage::En => "couldn't check for updates",
            AppLanguage::ZhHans => "无法检查更新",
            AppLanguage::ZhHant => "無法檢查更新",
            AppLanguage::De => "Suche nach Updates fehlgeschlagen",
        },
        "update_line_restart" => match lang {
            AppLanguage::En => "Restart",
            AppLanguage::ZhHans => "重启",
            AppLanguage::ZhHant => "重新啟動",
            AppLanguage::De => "Neu starten",
        },
        "update_line_update" => match lang {
            AppLanguage::En => "Update",
            AppLanguage::ZhHans => "更新",
            AppLanguage::ZhHant => "更新",
            AppLanguage::De => "Aktualisieren",
        },
        "send_logs_sending" => match lang {
            AppLanguage::En => "Sending logs...",
            AppLanguage::ZhHans => "正在发送日志…",
            AppLanguage::ZhHant => "正在傳送紀錄…",
            AppLanguage::De => "Protokolle werden gesendet\u{a0}…",
        },

        // Send Logs failure messages, keyed by the transport-failure class the
        // `updater::classify_network_failure` walk recovers. Each is a complete,
        // actionable sentence (the toast shows it verbatim, in place of the
        // "Sending logs…" spinner) — never the opaque reqwest string.
        "send_logs_net_offline" => match lang {
            AppLanguage::En => "Couldn't send logs: you appear to be offline. Check your internet connection and try again.",
            AppLanguage::ZhHans => "无法发送日志：你似乎已离线。请检查网络连接后重试。",
            AppLanguage::ZhHant => "無法傳送紀錄：你似乎已離線。請檢查網路連線後重試。",
            AppLanguage::De => "Protokolle konnten nicht gesendet werden: Du scheinst offline zu sein. Prüfe deine Internetverbindung und versuche es erneut.",
        },
        "send_logs_net_timeout" => match lang {
            AppLanguage::En => "Couldn't send logs: the connection timed out. Your network may be slow or unstable; please try again.",
            AppLanguage::ZhHans => "无法发送日志：连接超时。你的网络可能较慢或不稳定，请重试。",
            AppLanguage::ZhHant => "無法傳送紀錄：連線逾時。你的網路可能較慢或不穩定，請重試。",
            AppLanguage::De => "Protokolle konnten nicht gesendet werden: Die Verbindung hat das Zeitlimit überschritten. Dein Netzwerk ist möglicherweise langsam oder instabil; versuche es erneut.",
        },
        "send_logs_net_refused" => match lang {
            AppLanguage::En => "Couldn't reach the moss servers: check any VPN, proxy, or firewall and try again.",
            AppLanguage::ZhHans => "无法连接到青苔服务器：请检查 VPN、代理或防火墙后重试。",
            AppLanguage::ZhHant => "無法連線到青苔伺服器：請檢查 VPN、代理或防火牆後重試。",
            AppLanguage::De => "Die moss-Server sind nicht erreichbar: Prüfe VPN, Proxy und Firewall und versuche es erneut.",
        },
        "send_logs_net_tls" => match lang {
            AppLanguage::En => "Couldn't send logs: a secure-connection error blocked the upload. Check your network or proxy and try again.",
            AppLanguage::ZhHans => "无法发送日志：安全连接出错，上传被阻止。请检查网络或代理后重试。",
            AppLanguage::ZhHant => "無法傳送紀錄：安全連線發生錯誤，上傳被阻擋。請檢查網路或代理後重試。",
            AppLanguage::De => "Protokolle konnten nicht gesendet werden: Ein Fehler bei der sicheren Verbindung hat den Upload blockiert. Prüfe dein Netzwerk oder den Proxy und versuche es erneut.",
        },
        "send_logs_net_blocked" => match lang {
            AppLanguage::En => "Couldn't send logs: the network blocked the connection. Check your network (or Wi-Fi sign-in) and try again.",
            AppLanguage::ZhHans => "无法发送日志：网络阻止了连接。请检查网络（或需登录的 Wi-Fi）后重试。",
            AppLanguage::ZhHant => "無法傳送紀錄：網路阻擋了連線。請檢查網路（或需登入的 Wi-Fi）後重試。",
            AppLanguage::De => "Protokolle konnten nicht gesendet werden: Das Netzwerk hat die Verbindung blockiert. Prüfe dein Netzwerk (oder die WLAN-Anmeldung) und versuche es erneut.",
        },
        "send_logs_net_generic" => match lang {
            AppLanguage::En => "Couldn't send logs: a network problem interrupted the upload. Check your connection and try again.",
            AppLanguage::ZhHans => "无法发送日志：网络问题导致上传失败。请检查网络连接后重试。",
            AppLanguage::ZhHant => "無法傳送紀錄：網路問題導致上傳失敗。請檢查網路連線後重試。",
            AppLanguage::De => "Protokolle konnten nicht gesendet werden: Ein Netzwerkproblem hat den Upload unterbrochen. Prüfe deine Verbindung und versuche es erneut.",
        },
        "menu_send_logs" => match lang {
            AppLanguage::En => "Send Logs...",
            AppLanguage::ZhHans => "发送日志…",
            AppLanguage::ZhHant => "傳送紀錄…",
            AppLanguage::De => "Protokolle senden…",
        },
        "menu_hide" => match lang {
            AppLanguage::En => "Hide moss",
            AppLanguage::ZhHans => "隐藏青苔",
            AppLanguage::ZhHant => "隱藏青苔",
            AppLanguage::De => "moss ausblenden",
        },
        "menu_hide_others" => match lang {
            AppLanguage::En => "Hide Others",
            AppLanguage::ZhHans => "隐藏其他",
            AppLanguage::ZhHant => "隱藏其他",
            AppLanguage::De => "Andere ausblenden",
        },
        "menu_show_all" => match lang {
            AppLanguage::En => "Show All",
            AppLanguage::ZhHans => "全部显示",
            AppLanguage::ZhHant => "顯示全部",
            AppLanguage::De => "Alle einblenden",
        },
        "menu_quit" => match lang {
            AppLanguage::En => "Quit moss",
            AppLanguage::ZhHans => "退出青苔",
            AppLanguage::ZhHant => "結束青苔",
            AppLanguage::De => "moss beenden",
        },

        "menu_import_from_url" => match lang {
            AppLanguage::En => "Import from URL…",
            AppLanguage::ZhHans => "从 URL 导入…",
            AppLanguage::ZhHant => "從 URL 匯入…",
            AppLanguage::De => "Aus URL importieren …",
        },

        // Submenu titles
        "menu_file" => match lang {
            AppLanguage::En => "File",
            AppLanguage::ZhHans => "文件",
            AppLanguage::ZhHant => "檔案",
            AppLanguage::De => "Ablage",
        },
        "menu_edit" => match lang {
            AppLanguage::En => "Edit",
            AppLanguage::ZhHans => "编辑",
            AppLanguage::ZhHant => "編輯",
            AppLanguage::De => "Bearbeiten",
        },
        "menu_view" => match lang {
            AppLanguage::En => "View",
            AppLanguage::ZhHans => "显示",
            AppLanguage::ZhHant => "顯示",
            AppLanguage::De => "Darstellung",
        },
        "menu_window" => match lang {
            AppLanguage::En => "Window",
            AppLanguage::ZhHans => "窗口",
            AppLanguage::ZhHant => "視窗",
            AppLanguage::De => "Fenster",
        },

        // File submenu
        "menu_open_recent" => match lang {
            AppLanguage::En => "Open Recent",
            AppLanguage::ZhHans => "最近打开",
            AppLanguage::ZhHant => "最近開啟",
            AppLanguage::De => "Zuletzt geöffnet",
        },
        "menu_no_recent" => match lang {
            AppLanguage::En => "(No recent folders)",
            AppLanguage::ZhHans => "（无最近文件夹）",
            AppLanguage::ZhHant => "（無最近資料夾）",
            AppLanguage::De => "(Keine zuletzt geöffneten Ordner)",
        },
        "menu_clear_menu" => match lang {
            AppLanguage::En => "Clear Menu",
            AppLanguage::ZhHans => "清除菜单",
            AppLanguage::ZhHant => "清除選單",
            AppLanguage::De => "Menü löschen",
        },

        // Edit submenu
        "menu_undo" => match lang {
            AppLanguage::En => "Undo",
            AppLanguage::ZhHans => "撤销",
            AppLanguage::ZhHant => "還原",
            AppLanguage::De => "Widerrufen",
        },
        "menu_redo" => match lang {
            AppLanguage::En => "Redo",
            AppLanguage::ZhHans => "重做",
            AppLanguage::ZhHant => "重做",
            AppLanguage::De => "Wiederholen",
        },
        "menu_insert" => match lang {
            AppLanguage::En => "Insert",
            AppLanguage::ZhHans => "插入",
            AppLanguage::ZhHant => "插入",
            AppLanguage::De => "Einfügen",
        },
        "menu_show_embed" => match lang {
            AppLanguage::En => "Show Embed",
            AppLanguage::ZhHans => "显示嵌入内容",
            AppLanguage::ZhHant => "顯示嵌入內容",
            AppLanguage::De => "Einbettung anzeigen",
        },
        "menu_cut" => match lang {
            AppLanguage::En => "Cut",
            AppLanguage::ZhHans => "剪切",
            AppLanguage::ZhHant => "剪下",
            AppLanguage::De => "Ausschneiden",
        },
        "menu_copy" => match lang {
            AppLanguage::En => "Copy",
            AppLanguage::ZhHans => "复制",
            AppLanguage::ZhHant => "拷貝",
            AppLanguage::De => "Kopieren",
        },
        "menu_paste" => match lang {
            AppLanguage::En => "Paste",
            AppLanguage::ZhHans => "粘贴",
            AppLanguage::ZhHant => "貼上",
            AppLanguage::De => "Einsetzen",
        },
        "menu_select_all" => match lang {
            AppLanguage::En => "Select All",
            AppLanguage::ZhHans => "全选",
            AppLanguage::ZhHant => "全選",
            AppLanguage::De => "Alles auswählen",
        },

        // View submenu — the zoom items act on the PREVIEW (a viewing lens,
        // never the site). Chinese follows Apple's menu conventions
        // (放大 / 缩小 / 实际大小, as in Safari's View menu).
        "menu_reload" => match lang {
            AppLanguage::En => "Reload Preview",
            AppLanguage::ZhHans => "重新载入预览",
            AppLanguage::ZhHant => "重新載入預覽",
            AppLanguage::De => "Vorschau neu laden",
        },
        "menu_zoom_in" => match lang {
            AppLanguage::En => "Zoom In",
            AppLanguage::ZhHans => "放大",
            AppLanguage::ZhHant => "放大",
            AppLanguage::De => "Vergrößern",
        },
        "menu_zoom_out" => match lang {
            AppLanguage::En => "Zoom Out",
            AppLanguage::ZhHans => "缩小",
            AppLanguage::ZhHant => "縮小",
            AppLanguage::De => "Verkleinern",
        },
        "menu_zoom_actual" => match lang {
            AppLanguage::En => "Actual Size",
            AppLanguage::ZhHans => "实际大小",
            AppLanguage::ZhHant => "實際大小",
            AppLanguage::De => "Tatsächliche Größe",
        },
        "menu_fullscreen" => match lang {
            AppLanguage::En => "Enter Full Screen",
            AppLanguage::ZhHans => "进入全屏幕",
            AppLanguage::ZhHant => "進入全螢幕",
            AppLanguage::De => "Vollbildmodus aktivieren",
        },

        // Window submenu
        "menu_minimize" => match lang {
            AppLanguage::En => "Minimize",
            AppLanguage::ZhHans => "最小化",
            AppLanguage::ZhHant => "縮到最小",
            AppLanguage::De => "Im Dock ablegen",
        },
        "menu_zoom" => match lang {
            AppLanguage::En => "Zoom",
            AppLanguage::ZhHans => "缩放",
            AppLanguage::ZhHant => "縮放",
            AppLanguage::De => "Zoomen",
        },
        "menu_close" => match lang {
            AppLanguage::En => "Close",
            AppLanguage::ZhHans => "关闭",
            AppLanguage::ZhHant => "關閉",
            AppLanguage::De => "Schließen",
        },

        // Nested-site guard notices. `{name}` is a folder name.
        "guard_ok" => match lang {
            AppLanguage::En => "OK",
            AppLanguage::ZhHans => "好",
            AppLanguage::ZhHant => "好",
            AppLanguage::De => "OK",
        },
        "guard_scan_incomplete_title" => match lang {
            AppLanguage::En => "Couldn't read this folder",
            AppLanguage::ZhHans => "无法读取这个文件夹",
            AppLanguage::ZhHant => "無法讀取這個資料夾",
            AppLanguage::De => "Ordner nicht lesbar",
        },
        "guard_scan_incomplete" => match lang {
            AppLanguage::En => "moss couldn't read everything in this folder, so it can't tell whether a site is already in it. Open it again once it has finished syncing.",
            AppLanguage::ZhHans => "青苔无法读取这个文件夹里的全部内容，因此无法判断里面是否已有网站。请等它同步完成后再打开。",
            AppLanguage::ZhHant => "青苔無法讀取這個資料夾裡的全部內容，因此無法判斷裡面是否已有網站。請等它同步完成後再打開。",
            AppLanguage::De => "moss konnte nicht alles in diesem Ordner lesen und kann deshalb nicht erkennen, ob darin schon eine Website liegt. Öffne ihn erneut, sobald er fertig synchronisiert ist.",
        },
        "guard_setup_title" => match lang {
            AppLanguage::En => "Set up this folder as a site?",
            AppLanguage::ZhHans => "把这个文件夹设为网站？",
            AppLanguage::ZhHant => "把這個資料夾設為網站？",
            AppLanguage::De => "Diesen Ordner als Website einrichten?",
        },
        "guard_setup_unchecked" => match lang {
            AppLanguage::En => "moss couldn't check every folder inside this one for existing sites. Set it up as a site anyway?",
            AppLanguage::ZhHans => "青苔无法检查这个文件夹里的每个文件夹是否已有网站。仍然把它设为网站吗？",
            AppLanguage::ZhHant => "青苔無法檢查這個資料夾裡的每個資料夾是否已有網站。仍然把它設為網站嗎？",
            AppLanguage::De => "moss konnte nicht jeden Ordner darin auf vorhandene Websites prüfen. Trotzdem als Website einrichten?",
        },
        "guard_setup" => match lang {
            AppLanguage::En => "Set up this folder",
            AppLanguage::ZhHans => "设为网站",
            AppLanguage::ZhHant => "設為網站",
            AppLanguage::De => "Ordner einrichten",
        },
        // The toast after an open went straight into the one site inside the
        // folder the person opened; `{name}` is the site, `{folder}` the folder.
        "guard_opened_inside" => match lang {
            AppLanguage::En => "Opened “{name}”, inside “{folder}”",
            AppLanguage::ZhHans => "已打开“{folder}”里的“{name}”",
            AppLanguage::ZhHant => "已開啟「{folder}」裡的「{name}」",
            AppLanguage::De => "„{name}“ in „{folder}“ geöffnet",
        },
        // The toast after an open of a folder inside a site went to the whole
        // site; `{name}` is the site, `{folder}` the folder that was opened.
        "guard_opened_whole_site" => match lang {
            AppLanguage::En => "Opened the whole site “{name}”: “{folder}” is part of it, and publishing sends all of it",
            AppLanguage::ZhHans => "已打开整个网站“{name}”：“{folder}”属于它，发布会发送整个网站",
            AppLanguage::ZhHant => "已開啟整個網站「{name}」：「{folder}」屬於它，發佈會送出整個網站",
            AppLanguage::De => "Die ganze Website „{name}“ geöffnet: „{folder}“ gehört dazu, und Veröffentlichen sendet alles",
        },
        "guard_open_site" => match lang {
            AppLanguage::En => "Open “{name}”",
            AppLanguage::ZhHans => "打开“{name}”",
            AppLanguage::ZhHant => "開啟「{name}」",
            AppLanguage::De => "„{name}“ öffnen",
        },
        "guard_more_sites" => match lang {
            AppLanguage::En => "moss stopped looking early. There may be more sites.",
            AppLanguage::ZhHans => "青苔提前停止了查找，可能还有更多网站。",
            AppLanguage::ZhHant => "青苔提前停止了查找，可能還有更多網站。",
            AppLanguage::De => "moss hat die Suche vorzeitig beendet. Es gibt womöglich weitere Websites.",
        },
        "guard_choose_folder" => match lang {
            AppLanguage::En => "Choose a different folder",
            AppLanguage::ZhHans => "选择其他文件夹",
            AppLanguage::ZhHant => "選擇其他資料夾",
            AppLanguage::De => "Anderen Ordner wählen",
        },
        // After an import that brought readers from another platform.
        "ghost_readers_unavailable" => match lang {
            AppLanguage::En => "Some imported readers are unavailable. Open Subscribers on the computer that imported the site.",
            AppLanguage::ZhHans => "部分导入的读者不可用。请在导入网站的电脑上打开“订阅者”。",
            AppLanguage::ZhHant => "部分匯入的讀者無法使用。請在匯入網站的電腦上打開「訂閱者」。",
            AppLanguage::De => "Einige importierte Leser sind nicht verfügbar. Öffne die Abonnenten auf dem Computer, auf dem du die Website importiert hast.",
        },
        "ghost_readers_retry" => match lang {
            AppLanguage::En => "Your pages are saved. Reopen the folder to finish importing subscribers.",
            AppLanguage::ZhHans => "页面已保存。请重新打开文件夹以完成订阅者导入。",
            AppLanguage::ZhHant => "頁面已儲存。請重新打開資料夾以完成訂閱者匯入。",
            AppLanguage::De => "Die Seiten sind gespeichert. Öffne den Ordner erneut, um den Import der Abonnenten abzuschließen.",
        },
        // A folder that has files takes no second import, so the way back is a new one.
        "ghost_readers_left_out" => match lang {
            AppLanguage::En => "Readers were not imported. To bring them, import into a new folder and sign in to Ghost.",
            AppLanguage::ZhHans => "读者没有导入。要导入读者，请重新导入到新文件夹，并登录 Ghost。",
            AppLanguage::ZhHant => "讀者沒有匯入。要匯入讀者，請重新匯入到新資料夾，並登入 Ghost。",
            AppLanguage::De => "Leser wurden nicht importiert. Um sie mitzunehmen, importiere in einen neuen Ordner und melde dich bei Ghost an.",
        },
        "readers_waiting_one" => match lang {
            AppLanguage::En => "1 reader from your import is waiting to be added to Subscribers.",
            AppLanguage::ZhHans => "导入的 1 位读者正在等待加入订阅者。",
            AppLanguage::ZhHant => "匯入的 1 位讀者正在等待加入訂閱者。",
            AppLanguage::De => "1 Leser aus deinem Import wartet darauf, zu den Abonnierenden hinzugefügt zu werden.",
        },
        // `{count}` is two or more.
        "readers_waiting" => match lang {
            AppLanguage::En => "{count} readers from your import are waiting to be added to Subscribers.",
            AppLanguage::ZhHans => "导入的 {count} 位读者正在等待加入订阅者。",
            AppLanguage::ZhHant => "匯入的 {count} 位讀者正在等待加入訂閱者。",
            AppLanguage::De => "{count} Leser aus deinem Import warten darauf, zu den Abonnierenden hinzugefügt zu werden.",
        },
        "readers_open" => match lang {
            AppLanguage::En => "Open Subscribers",
            AppLanguage::ZhHans => "打开订阅者",
            AppLanguage::ZhHant => "開啟訂閱者",
            AppLanguage::De => "Abonnierende öffnen",
        },
        "guard_cancel" => match lang {
            AppLanguage::En => "Cancel",
            AppLanguage::ZhHans => "取消",
            AppLanguage::ZhHant => "取消",
            AppLanguage::De => "Abbrechen",
        },
        // `{copy}` is a folder name such as `.moss 2`.
        "guard_copy_title" => match lang {
            AppLanguage::En => "Use this folder's site data?",
            AppLanguage::ZhHans => "使用这个文件夹的网站数据？",
            AppLanguage::ZhHant => "使用這個資料夾的網站資料？",
            AppLanguage::De => "Website-Daten dieses Ordners verwenden?",
        },
        "guard_copy" => match lang {
            AppLanguage::En => "This folder's site data is in “{copy}”.",
            AppLanguage::ZhHans => "这个文件夹的网站数据在“{copy}”里。",
            AppLanguage::ZhHant => "這個資料夾的網站資料在「{copy}」裡。",
            AppLanguage::De => "Die Website-Daten dieses Ordners liegen in „{copy}“.",
        },
        "guard_copy_use" => match lang {
            AppLanguage::En => "Use it",
            AppLanguage::ZhHans => "使用它",
            AppLanguage::ZhHant => "使用它",
            AppLanguage::De => "Verwenden",
        },
        "guard_copy_failed_title" => match lang {
            AppLanguage::En => "Nothing was changed",
            AppLanguage::ZhHans => "没有做任何改动",
            AppLanguage::ZhHant => "沒有做任何改動",
            AppLanguage::De => "Nichts wurde geändert",
        },
        "guard_copy_failed" => match lang {
            AppLanguage::En => "moss couldn't put the copy back as “.moss”. Open the folder again to check it.",
            AppLanguage::ZhHans => "青苔无法把这份副本改回“.moss”。请重新打开文件夹查看。",
            AppLanguage::ZhHant => "青苔無法把這份副本改回「.moss」。請重新打開資料夾查看。",
            AppLanguage::De => "moss konnte die Kopie nicht als „.moss“ zurücklegen. Öffne den Ordner erneut, um nachzusehen.",
        },
        // `{copies}` lists folder names.
        "guard_copies_title" => match lang {
            AppLanguage::En => "Several copies of site data",
            AppLanguage::ZhHans => "有多份网站数据",
            AppLanguage::ZhHant => "有多份網站資料",
            AppLanguage::De => "Mehrere Kopien der Website-Daten",
        },
        "guard_copies" => match lang {
            AppLanguage::En => "This folder has no “.moss”, but several copies of it: {copies}. Rename the right one to “.moss”, then open the folder again.",
            AppLanguage::ZhHans => "这个文件夹没有“.moss”，但有多份副本：{copies}。请把正确的那份改名为“.moss”，然后重新打开文件夹。",
            AppLanguage::ZhHant => "這個資料夾沒有「.moss」，但有多份副本：{copies}。請把正確的那份改名為「.moss」，然後重新打開資料夾。",
            AppLanguage::De => "Dieser Ordner hat kein „.moss“, aber mehrere Kopien davon: {copies}. Benenne die richtige in „.moss“ um und öffne den Ordner erneut.",
        },
        // `{copy}` is a folder name such as `.moss 2`.
        "guard_arriving_title" => match lang {
            AppLanguage::En => "This folder is still arriving",
            AppLanguage::ZhHans => "这个文件夹还在同步",
            AppLanguage::ZhHant => "這個資料夾還在同步",
            AppLanguage::De => "Dieser Ordner kommt noch an",
        },
        "guard_arriving" => match lang {
            AppLanguage::En => "Its site data in “{copy}” is still downloading. Open the folder again in a moment.",
            AppLanguage::ZhHans => "它在“{copy}”里的网站数据还在下载。请稍后重新打开文件夹。",
            AppLanguage::ZhHant => "它在「{copy}」裡的網站資料還在下載。請稍後重新打開資料夾。",
            AppLanguage::De => "Seine Website-Daten in „{copy}“ werden noch geladen. Öffne den Ordner gleich noch einmal.",
        },
        "guard_folder_arriving" => match lang {
            AppLanguage::En => "Its files are still downloading. Open the folder again in a moment.",
            AppLanguage::ZhHans => "它的文件还在下载。请稍后重新打开文件夹。",
            AppLanguage::ZhHant => "它的檔案還在下載。請稍後重新打開資料夾。",
            AppLanguage::De => "Seine Dateien werden noch geladen. Öffne den Ordner gleich noch einmal.",
        },
        "guard_kept_published_title" => match lang {
            AppLanguage::En => "Published site kept",
            AppLanguage::ZhHans => "已保留发布的网站",
            AppLanguage::ZhHant => "已保留發佈的網站",
            AppLanguage::De => "Veröffentlichte Website bleibt",
        },
        "guard_kept_published" => match lang {
            AppLanguage::En => "“{name}” is published, so its site data stays as it is.",
            AppLanguage::ZhHans => "“{name}”已经发布，它的网站数据保持不变。",
            AppLanguage::ZhHant => "「{name}」已經發佈，它的網站資料保持不變。",
            AppLanguage::De => "„{name}“ ist veröffentlicht, seine Website-Daten bleiben, wie sie sind.",
        },

        // Unrecognized key — return the key itself (same convention as
        // i18n/strings.rs): loud in the UI, only reachable via programmer
        // error.
        other => Box::leak(other.to_string().into_boxed_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_languages_differ_where_expected() {
        assert_eq!(app_t(AppLanguage::En, "tray_quit"), if cfg!(target_os = "windows") { "Exit" } else { "Quit" });
        assert_eq!(app_t(AppLanguage::ZhHans, "tray_quit"), "退出");
        assert_eq!(app_t(AppLanguage::ZhHant, "tray_quit"), "結束");
    }

    #[test]
    fn import_panel_message_is_its_own_in_every_language() {
        for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
            let import = app_t(lang, "import_site_panel_message");
            assert_ne!(import, app_t(lang, "new_site_panel_message"), "{lang:?}");
            assert!(import != "import_site_panel_message", "{lang:?}: {import}");
        }
    }

    #[test]
    fn open_folder_takes_a_real_ellipsis_in_every_language() {
        for lang in [AppLanguage::En, AppLanguage::ZhHans, AppLanguage::ZhHant, AppLanguage::De] {
            let label = app_t(lang, "tray_publish");
            assert!(label.ends_with('…') && !label.contains("..."), "{lang:?}: {label}");
        }
    }

    #[test]
    fn german_follows_macos_conventions() {
        assert_eq!(app_t(AppLanguage::De, "tray_quit"), "Beenden");
        assert_eq!(app_t(AppLanguage::De, "menu_quit"), "moss beenden");
        assert_eq!(app_t(AppLanguage::De, "menu_file"), "Ablage");
        assert_eq!(app_t(AppLanguage::ZhHans, "menu_import_from_url"), "从 URL 导入…");
        assert_eq!(app_t(AppLanguage::De, "menu_app_name"), "moss");
        assert_eq!(
            app_t(AppLanguage::De, "update_up_to_date"),
            "Du bist auf dem neuesten Stand (v{v})"
        );
    }

    #[test]
    fn zh_hant_uses_traditional_script() {
        assert_eq!(app_t(AppLanguage::ZhHant, "menu_paste"), "貼上");
        assert_eq!(app_t(AppLanguage::ZhHant, "menu_file"), "檔案");
        assert_eq!(app_t(AppLanguage::ZhHant, "tray_show_window"), "顯示視窗");
    }

    #[test]
    fn unknown_key_returns_key() {
        assert_eq!(app_t(AppLanguage::En, "nope_not_a_key"), "nope_not_a_key");
    }

    #[test]
    fn app_name_is_brand_in_english_and_calque_in_chinese() {
        // English keeps the "moss" brand; Chinese surfaces use the 青苔 calque.
        assert_eq!(app_t(AppLanguage::En, "menu_app_name"), "moss");
        assert_eq!(app_t(AppLanguage::ZhHans, "menu_app_name"), "青苔");
        assert_eq!(app_t(AppLanguage::ZhHant, "menu_app_name"), "青苔");

        assert_eq!(app_t(AppLanguage::ZhHans, "menu_about"), "关于青苔");
        assert_eq!(app_t(AppLanguage::ZhHans, "menu_quit"), "退出青苔");
        // No Chinese app-shell brand string should still embed the latin "moss".
        for key in ["menu_app_name", "menu_about", "menu_hide", "menu_quit"] {
            assert!(
                !app_t(AppLanguage::ZhHans, key).contains("moss"),
                "zh-Hans {key} still contains latin 'moss'"
            );
            assert!(
                !app_t(AppLanguage::ZhHant, key).contains("moss"),
                "zh-Hant {key} still contains latin 'moss'"
            );
        }
    }

    /// Every Chinese arm in this file, not the five keys named above.
    ///
    /// This table is a `match` with no key list, so the loop above can only
    /// check keys someone remembered to add — which is how a brand drift goes
    /// unseen. Reading the source is what makes the check total.
    /// Twins: `chinese_values_call_the_product_qingtai` in
    /// `moss_build::infra::app_advisory`, and the `是 青苔 in Chinese` block in
    /// `@symbiosis-lab/moss-ui/ui/i18n/no-untranslated-leakage.test.ts`.
    #[test]
    fn no_chinese_arm_anywhere_in_this_file_says_moss() {
        let src = include_str!("app_strings.rs");
        let mut failures: Vec<&str> = Vec::new();
        for line in src.lines() {
            let Some(rest) = line
                .strip_prefix("            AppLanguage::ZhHans => ")
                .or_else(|| line.strip_prefix("            AppLanguage::ZhHant => "))
            else {
                continue;
            };
            // `mosspub.com`, `.moss/` and `moss-*` are identifiers, not the
            // brand — the same rule the two twin tests apply.
            let attached =
                |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '/' | '_');
            let says_moss = rest.to_ascii_lowercase().match_indices("moss").any(|(i, _)| {
                !rest[..i].chars().next_back().is_some_and(attached)
                    && !rest[i + 4..].chars().next().is_some_and(attached)
            });
            if says_moss {
                failures.push(line);
            }
        }
        assert!(
            failures.is_empty(),
            "Chinese app-shell strings must call the product 青苔:\n{}",
            failures.join("\n")
        );
    }
}
